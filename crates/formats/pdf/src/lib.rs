//! PDF export.
//!
//! Each slide is drawn by the Kition Slide renderer at print resolution (so the PDF looks exactly like
//! the slide, effects included) and overlaid with an invisible layer of real text from the text
//! layout engine with embedded font subsets, so the text can be searched, selected and copied.
//! Hyperlinks and shape actions become link annotations, slide titles become bookmarks.
//!
//! Layouts: one slide per page, notes pages (slide above its speaker notes, on as many pages as they
//! take) and handouts (1, 2, 3, 4, 6 or 9 slides per page).

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use kition_slide_fonts::FontDb;
use kition_slide_model::SlideFile;
use kition_slide_model::text::Action as ClickAction;
use kition_slide_render::{PlacedText, RenderOpts};
use kition_slide_text::datetime::DateTime;
use kition_slide_text::{GlyphRun, ShownText, TextLayout};
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::destination::XyzDestination;
use krilla::geom::{Point, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, TextDirection};
use kurbo::{Affine, Rect};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("nothing to export (no slides in range)")]
    NoPages,
    #[error("PDF writer: {0}")]
    Write(String),
}

pub type Result<T> = std::result::Result<T, PdfError>;

/// What each page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PageLayout {
    /// One slide per page at the slide size.
    #[default]
    Slides,
    /// Portrait page: the slide above its notes, which go on on pages of their own.
    Notes,
    /// Portrait page with `per_page` slides (1, 2, 3, 4, 6 or 9).
    Handouts { per_page: u8 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PdfOptions {
    pub layout: PageLayout,
    /// Raster resolution of slide artwork (dots per inch).
    pub dpi: f64,
    /// Slide indices to export (0-based); `None` = all.
    pub slides: Option<Vec<usize>>,
    pub include_hidden: bool,
    /// Invisible real-text layer (search, select, copy).
    pub text_layer: bool,
    /// Thin frame around each slide (notes/handouts).
    pub frame_slides: bool,
    /// Document title (defaults to the slide title).
    pub title: Option<String>,
    /// Handout/notes page size in points (default US Letter portrait).
    pub paper: (f64, f64),
}

impl Default for PdfOptions {
    fn default() -> Self {
        PdfOptions {
            layout: PageLayout::Slides,
            dpi: 200.0,
            slides: None,
            include_hidden: false,
            text_layer: true,
            frame_slides: true,
            title: None,
            paper: (612.0, 792.0),
        }
    }
}

/// Export `pres` as PDF bytes.
pub fn export(pres: &SlideFile, opts: &PdfOptions) -> Result<Vec<u8>> {
    write(krilla::Document::new(), pres, opts)
}

/// Writes the pages of `pres` to `pdf`, a new file.
fn write(mut pdf: krilla::Document, pres: &SlideFile, opts: &PdfOptions) -> Result<Vec<u8>> {
    let slides: Vec<usize> = match &opts.slides {
        Some(v) => v.iter().copied().filter(|i| *i < pres.slides.len()).collect(),
        None => (0..pres.slides.len()).filter(|i| opts.include_hidden || !pres.slides[*i].hidden).collect(),
    };
    if slides.is_empty() {
        return Err(PdfError::NoPages);
    }
    let title = opts.title.clone().unwrap_or_else(|| pres.props.title.clone());
    let mut meta = Metadata::new().creator("Kition Slide".into()).producer("Kition Slide".into());
    if !title.trim().is_empty() {
        meta = meta.title(title);
    }
    if !pres.props.author.trim().is_empty() {
        meta = meta.authors(vec![pres.props.author.clone()]);
    }
    pdf.set_metadata(meta);

    let (sw, sh) = (pres.slide_size.width.max(1.0), pres.slide_size.height.max(1.0));
    // One time for the whole file: a clock field reads the same drawn, as text and in a bookmark.
    let drawn = RenderOpts { threads: 4, now: Some(DateTime::now_local()), ..Default::default() };
    let pages = plan(pres, opts, &slides, &drawn);
    let mut ex = Exporter { pres, opts, drawn: &drawn, fonts: HashMap::new() };
    // Bookmarks and slide → page lookup for internal links.
    let page_of: HashMap<usize, usize> = pages.iter().enumerate().flat_map(|(p, page)| page.slides.iter().map(move |(i, _)| (*i, p))).collect();
    let mut outline = Outline::new();
    for (p, page) in pages.iter().enumerate() {
        for (i, _) in &page.slides {
            let t = kition_slide_render::shown_title(pres, *i, &drawn);
            let t = t.lines().next().unwrap_or("").trim().to_string();
            let label = if t.is_empty() { format!("Slide {}", i + 1) } else { format!("{}. {t}", i + 1) };
            outline.push_child(OutlineNode::new(label, XyzDestination::new(p, Point::from_xy(0.0, 0.0))));
        }
    }
    pdf.set_outline(outline);

    for Page { slides: v, notes } in &pages {
        let (pw, ph) = match opts.layout {
            PageLayout::Slides => (sw, sh),
            _ => opts.paper,
        };
        let size = Size::from_wh(pw as f32, ph as f32).ok_or(PdfError::NoPages)?;
        let mut page = pdf.start_page_with(PageSettings::new(size));
        let mut annots = Vec::new();
        {
            let mut s = page.surface();
            for (i, b) in v {
                ex.slide(&mut s, *i, *b);
                annots.extend(ex.links(*i, *b, &page_of));
            }
            match opts.layout {
                PageLayout::Notes => {
                    if let Some(notes) = notes {
                        ex.notes(&mut s, notes);
                    }
                    let slide = v.first().map(|(i, _)| *i).or(notes.as_ref().map(|notes| notes.slide));
                    ex.footer(&mut s, pw, ph, slide.unwrap_or(0) + 1);
                }
                PageLayout::Handouts { per_page } => {
                    if per_page == 3 {
                        for (_, b) in v {
                            ex.note_lines(&mut s, Rect::new(b.x1 + 24.0, b.y0, pw - 54.0, b.y1));
                        }
                    }
                    ex.footer(&mut s, pw, ph, page_of.get(&v[0].0).map(|p| p + 1).unwrap_or(1));
                }
                PageLayout::Slides => {}
            }
            s.finish();
        }
        for a in annots {
            page.add_annotation(a);
        }
        page.finish();
    }
    pdf.finish().map_err(|e| PdfError::Write(format!("{e:?}")))
}

/// What a page shows.
struct Page {
    /// The slides on it with their boxes (page points).
    slides: Vec<(usize, Rect)>,
    notes: Option<NotesPart>,
}

/// The lines of a slide's notes that one page holds.
struct NotesPart {
    slide: usize,
    text: Rc<PlacedText>,
    lines: Range<usize>,
    /// The runs of the text that are on those lines.
    runs: Range<usize>,
    /// Where they stand (page points).
    area: Rect,
}

/// Height of the notes' text.
const NOTES_SIZE: f64 = 12.0;

/// The pages of `slides` in the layout asked for.
fn plan(pres: &SlideFile, opts: &PdfOptions, slides: &[usize], drawn: &RenderOpts) -> Vec<Page> {
    let (sw, sh) = (pres.slide_size.width.max(1.0), pres.slide_size.height.max(1.0));
    let (pw, ph) = opts.paper;
    match opts.layout {
        PageLayout::Slides => slides.iter().map(|&i| Page { slides: vec![(i, Rect::new(0.0, 0.0, sw, sh))], notes: None }).collect(),
        PageLayout::Handouts { per_page } => {
            let boxes = handout_boxes(per_page, opts.paper, sw / sh);
            slides.chunks(boxes.len()).map(|c| Page { slides: c.iter().zip(&boxes).map(|(i, b)| (*i, *b)).collect(), notes: None }).collect()
        }
        PageLayout::Notes => {
            let (left, top, right, bottom) = (72.0, 54.0, pw - 72.0, ph - 54.0);
            // The slide takes the width between the margins and at most half the page's height.
            let k = ((right - left) / sw).min(ph / 2.0 / sh);
            let x = (pw - sw * k) / 2.0;
            let slide_box = Rect::new(x, top, x + sw * k, top + sh * k);
            // A slide printed in several copies has its notes laid out once.
            let mut laid_out = HashMap::new();
            let mut pages = Vec::new();
            for &i in slides {
                let first = pages.len();
                pages.push(Page { slides: vec![(i, slide_box)], notes: None });
                let notes =
                    &*laid_out.entry(i).or_insert_with(|| kition_slide_render::lay_out_notes(pres, i, right - left, NOTES_SIZE, drawn).map(Rc::new));
                let Some(text) = notes else { continue };
                let lines = &text.layout.lines;
                let mut area = Rect::new(left, slide_box.y1 + 36.0, right, bottom);
                let (mut from, mut run) = (0, 0);
                while from < lines.len() {
                    // As many lines as the area holds; one, however tall it is.
                    let fits = lines[from..].iter().take_while(|line| line.bottom - lines[from].top <= area.height()).count().max(1);
                    // The runs come in the order of their lines: those up to the first one below.
                    let end = lines[from + fits - 1].bottom;
                    let below = |on: &GlyphRun| on.glyphs.first().is_some_and(|glyph| glyph.2 >= end);
                    let next = text.layout.runs[run..].iter().position(below).map_or(text.layout.runs.len(), |n| run + n);
                    let part = NotesPart { slide: i, text: Rc::clone(text), lines: from..from + fits, runs: run..next, area };
                    run = next;
                    match pages.get_mut(first).filter(|_| from == 0) {
                        Some(page) => page.notes = Some(part),
                        None => pages.push(Page { slides: vec![], notes: Some(part) }),
                    }
                    from += fits;
                    area = Rect::new(left, top, right, bottom);
                }
            }
            pages
        }
    }
}

/// Slide boxes for a handout page (portrait paper, half-inch-ish margins).
pub fn handout_boxes(per_page: u8, paper: (f64, f64), aspect: f64) -> Vec<Rect> {
    let (pw, ph) = paper;
    let (mx, top, bottom) = (54.0, 54.0, 54.0);
    let (cols, rows, notes) = match per_page {
        0 | 1 => (1, 1, false),
        2 => (1, 2, false),
        3 => (1, 3, true),
        4 => (2, 2, false),
        6 => (2, 3, false),
        _ => (3, 3, false),
    };
    let gap = 18.0;
    let aw = if notes { (pw - 2.0 * mx) * 0.5 } else { pw - 2.0 * mx };
    let ah = ph - top - bottom - 18.0;
    let cw = (aw - gap * (cols as f64 - 1.0)) / cols as f64;
    let ch = (ah - gap * (rows as f64 - 1.0)) / rows as f64;
    let (w, h) = if cw / ch > aspect { (ch * aspect, ch) } else { (cw, cw / aspect) };
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let cx = mx + c as f64 * (cw + gap) + (cw - w) / 2.0;
            let cy = top + r as f64 * (ch + gap) + (ch - h) / 2.0;
            let cx = if notes { mx } else { cx };
            out.push(Rect::new(cx, cy, cx + w, cy + h));
        }
    }
    out
}

struct Exporter<'a> {
    pres: &'a SlideFile,
    opts: &'a PdfOptions,
    /// How the slides are drawn, but for the scale.
    drawn: &'a RenderOpts<'a>,
    fonts: HashMap<u32, Option<Font>>,
}

fn tf(a: Affine) -> Transform {
    let c = a.as_coeffs();
    Transform::from_row(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32, c[4] as f32, c[5] as f32)
}

fn grey(v: u8, opacity: f32) -> Fill {
    Fill {
        paint: krilla::color::rgb::Color::new(v, v, v).into(),
        opacity: NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        ..Default::default()
    }
}

/// A face that draws `c` and may be embedded, other than the face `not`. A font of the kit whose file
/// is still to come is asked for with it ([`kition_slide_fonts::FontFace::glyph_for`]).
fn embeddable_face(c: char, not: u32) -> Option<std::sync::Arc<kition_slide_fonts::FontFace>> {
    if c.is_whitespace() {
        return None;
    }
    FontDb::global().fallback_for(c, not).filter(|face| face.embeddable() && face.glyph_for(c) != 0)
}

/// Which part of `shown`, the text of its paragraph, each glyph of `run` draws. The glyphs of a
/// cluster (a ligature, a letter with its marks) all draw the whole of it, a mark of another style
/// too, which is a run without glyphs; right to left they are in the order they stand in, not the
/// characters'.
fn glyph_ranges(run: &GlyphRun, layout: &TextLayout, shown: &ShownText) -> Vec<Range<usize>> {
    let start = |of: usize| shown.between((0, of)).len();
    let line = layout.lines.partition_point(|line| (line.para, line.start) <= (run.para, run.chars.0)).checked_sub(1);
    let line = line.and_then(|at| layout.lines.get(at));
    let end = |head: usize| {
        let after = line.and_then(|line| line.cluster_heads.get((head + 1).checked_sub(line.start)?..)).unwrap_or_default();
        head + 1 + after.iter().take_while(|of| **of == head).count()
    };
    run.cells.iter().map(|(head, _)| start(*head)..start(end(*head))).collect()
}

impl Exporter<'_> {
    fn font(&mut self, face: &kition_slide_fonts::FontFace) -> Option<Font> {
        self.fonts.entry(face.id()).or_insert_with(|| Font::new(face.data().to_vec().into(), face.index())).clone()
    }

    /// Slide `i` drawn into `b` (page points).
    fn slide(&mut self, s: &mut Surface, i: usize, b: Rect) {
        let pres = self.pres;
        let (sw, sh) = (pres.slide_size.width.max(1.0), pres.slide_size.height.max(1.0));
        let k = b.width() / sw;
        // Raster at the requested dpi relative to the box size on paper.
        let scale = (b.width() / 72.0 * self.opts.dpi.clamp(36.0, 600.0)) / sw;
        let img = kition_slide_render::render_slide(pres, i, &RenderOpts { scale, ..self.drawn.clone() });
        if img.width > 0 && img.height > 0 {
            let mut rgba = img.pixels.clone();
            for px in rgba.as_chunks_mut::<4>().0 {
                // Composite onto white (slides are normally opaque).
                let a = px[3] as u32;
                for c in &mut px[..3] {
                    *c = (*c as u32 + (255 - a)).min(255) as u8;
                }
                px[3] = 255;
            }
            let image = Image::from_rgba8(rgba, img.width, img.height);
            if let Some(size) = Size::from_wh(b.width() as f32, b.height() as f32) {
                s.push_transform(&Transform::from_translate(b.x0 as f32, b.y0 as f32));
                s.draw_image(image, size);
                s.pop();
            }
        }
        if self.opts.frame_slides && self.opts.layout != PageLayout::Slides {
            let p = kurbo::Shape::to_path(&b, 0.1);
            if let Some(path) = to_path(&p) {
                s.set_fill(None);
                s.set_stroke(Some(krilla::paint::Stroke {
                    paint: krilla::color::rgb::Color::new(0x80, 0x80, 0x80).into(),
                    width: 0.5,
                    ..Default::default()
                }));
                s.draw_path(&path);
                s.set_stroke(None);
            }
        }
        if self.opts.text_layer {
            let view = Affine::translate((b.x0, b.y0)) * Affine::scale(k);
            for pt in kition_slide_render::place_slide(pres, i, self.drawn).texts {
                self.text_layer(s, &pt, view);
            }
            let _ = sh;
        }
    }

    /// Invisible glyphs exactly over the rasterised text.
    fn text_layer(&mut self, s: &mut Surface, pt: &PlacedText, view: Affine) {
        self.glyphs(s, pt, 0..pt.layout.runs.len(), view, &grey(0, 0.0), false);
    }

    /// The lines of a slide's notes on this page, as text.
    fn notes(&mut self, s: &mut Surface, part: &NotesPart) {
        let Some(first) = part.text.layout.lines.get(part.lines.start) else { return };
        let view = Affine::translate((part.area.x0, part.area.y0 - first.top));
        self.glyphs(s, &part.text, part.runs.clone(), view, &grey(0x20, 1.0), true);
    }

    /// The glyphs of the `runs` of `pt` painted with `fill`. Unless they are `seen`, one glyph stands
    /// for the whole text of a cluster, or of a formula: any more would have no text of their own, for
    /// which readers make characters up.
    fn glyphs(&mut self, s: &mut Surface, pt: &PlacedText, runs: Range<usize>, view: Affine, fill: &Fill, seen: bool) {
        // The formula last written: each of its parts is a run that names all of its characters.
        let mut formula = None;
        for run in &pt.layout.runs[runs] {
            if run.glyphs.is_empty() || run.size <= 0.0 {
                continue;
            }
            let Some(shown) = pt.layout.shown.get(run.para) else { continue };
            // A formula's glyphs name no characters of their own: they draw all of them together.
            let of_formula = run.cells.is_empty();
            let text = shown.between(if of_formula { run.chars } else { (0, usize::MAX) });
            let ranges = if of_formula { vec![0..text.len(); run.glyphs.len()] } else { glyph_ranges(run, &pt.layout, shown) };
            if ranges.iter().all(|range| text[range.clone()].trim().is_empty()) {
                continue;
            }
            // A font whose licence forbids embedding is not written into the file: another face
            // carries the invisible text, at the same places.
            let stand_in = if run.face.embeddable() {
                None
            } else {
                let mut letters = ranges.iter().flat_map(|range| text[range.clone()].chars());
                let Some(face) = letters.find_map(|c| embeddable_face(c, run.face.id())) else { continue };
                Some(face)
            };
            let Some(font) = self.font(stand_in.as_deref().unwrap_or(&run.face)) else { continue };
            if of_formula && formula.replace((run.para, run.chars)) == Some((run.para, run.chars)) && !seen {
                continue;
            }
            let mut drawn: Vec<_> = run.glyphs.iter().zip(ranges).collect();
            if !seen {
                drawn.dedup_by(|next, before| next.1 == before.1);
            }
            let glyph_id = |own: u32, range: &Range<usize>| match &stand_in {
                Some(face) => GlyphId::new(text[range.clone()].chars().next().map_or(0, |c| face.glyph_for(c))),
                None => GlyphId::new(own),
            };
            if run.upright {
                for (g, range) in drawn {
                    let advance = (run.face.advance(g.0) / run.face.upem.max(1.0)) as f32;
                    let glyph = KrillaGlyph::new(glyph_id(g.0, &range), advance, 0.0, 0.0, 0.0, range, None);
                    let origin = Affine::translate((g.1, g.2)) * Affine::rotate(-std::f64::consts::FRAC_PI_2);
                    s.push_transform(&tf(view * pt.transform * origin));
                    s.set_fill(Some(fill.clone()));
                    s.draw_glyphs(Point::from_xy(0.0, 0.0), &[glyph], font.clone(), text, run.size as f32, false);
                    s.set_fill(None);
                    s.pop();
                }
                continue;
            }
            let (x0, y0) = (run.glyphs[0].1, run.glyphs[0].2);
            let kg: Vec<KrillaGlyph> = drawn
                .iter()
                .enumerate()
                .map(|(at, (g, range))| {
                    let next = drawn.get(at + 1).map_or(g.1 + run.face.advance(g.0) * run.size / run.face.upem.max(1.0), |(next, _)| next.1);
                    KrillaGlyph::new(
                        glyph_id(g.0, range),
                        ((next - g.1) / run.size) as f32,
                        0.0,
                        ((g.2 - y0) / run.size) as f32,
                        0.0,
                        range.clone(),
                        None,
                    )
                })
                .collect();
            s.push_transform(&tf(view * pt.transform * Affine::translate((x0, y0))));
            s.set_fill(Some(fill.clone()));
            s.draw_glyphs(Point::from_xy(0.0, 0.0), &kg, font, text, run.size as f32, false);
            s.set_fill(None);
            s.pop();
        }
    }

    fn links(&self, i: usize, b: Rect, page_of: &HashMap<usize, usize>) -> Vec<Annotation> {
        let pres = self.pres;
        let k = b.width() / pres.slide_size.width.max(1.0);
        let view = Affine::translate((b.x0, b.y0)) * Affine::scale(k);
        let mut out = Vec::new();
        for l in kition_slide_render::place_slide(pres, i, self.drawn).links {
            let r = view.transform_rect_bbox(l.rect).intersect(b);
            let Some(rect) = krilla::geom::Rect::from_ltrb(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32) else { continue };
            let goto = |slide: Option<usize>| {
                slide.and_then(|s| page_of.get(&s)).map(|p| Target::Destination(XyzDestination::new(*p, Point::from_xy(0.0, 0.0)).into()))
            };
            let target = match &l.link.action {
                ClickAction::Url { url } => Some(Target::Action(Action::Link(LinkAction::new(url.clone())))),
                ClickAction::Slide { .. } => {
                    let slide = kition_slide_model::text::action_slide(&l.link.action);
                    goto(pres.slides.iter().position(|x| Some(x.id) == slide))
                }
                ClickAction::NextSlide => goto(Some(i + 1)),
                ClickAction::PreviousSlide => goto(i.checked_sub(1)),
                ClickAction::FirstSlide => goto(Some(0)),
                ClickAction::LastSlide => goto(pres.slides.len().checked_sub(1)),
                _ => None,
            };
            if let Some(t) = target {
                let alt = if l.link.tooltip.is_empty() { None } else { Some(l.link.tooltip.clone()) };
                out.push(Annotation::new_link(LinkAnnotation::new(rect, t), alt));
            }
        }
        out
    }

    /// Ruled lines for handwritten notes (3-per-page handouts).
    fn note_lines(&self, s: &mut Surface, r: Rect) {
        let mut y = r.y0 + 18.0;
        s.set_stroke(Some(krilla::paint::Stroke {
            paint: krilla::color::rgb::Color::new(0xB0, 0xB0, 0xB0).into(),
            width: 0.5,
            ..Default::default()
        }));
        while y <= r.y1 {
            let mut p = kurbo::BezPath::new();
            p.move_to((r.x0, y));
            p.line_to((r.x1, y));
            if let Some(path) = to_path(&p) {
                s.draw_path(&path);
            }
            y += 22.0;
        }
        s.set_stroke(None);
    }

    fn footer(&mut self, s: &mut Surface, pw: f64, ph: f64, n: usize) {
        let face = FontDb::global().face(kition_slide_fonts::DEFAULT_FAMILY, "Regular");
        let Some(font) = self.font(&face) else { return };
        s.set_fill(Some(grey(0x60, 1.0)));
        s.draw_text(Point::from_xy((pw - 72.0) as f32, (ph - 30.0) as f32), font, 9.0, &n.to_string(), false, TextDirection::Auto);
        s.set_fill(None);
    }
}

fn to_path(bp: &kurbo::BezPath) -> Option<krilla::geom::Path> {
    use kurbo::PathEl;
    let mut pb = krilla::geom::PathBuilder::new();
    for el in bp.elements() {
        match *el {
            PathEl::MoveTo(p) => pb.move_to(p.x as f32, p.y as f32),
            PathEl::LineTo(p) => pb.line_to(p.x as f32, p.y as f32),
            PathEl::QuadTo(a, p) => pb.quad_to(a.x as f32, a.y as f32, p.x as f32, p.y as f32),
            PathEl::CurveTo(a, b, p) => pb.cubic_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32, p.x as f32, p.y as f32),
            PathEl::ClosePath => pb.close(),
        }
    }
    pb.finish()
}

#[cfg(test)]
mod tests;
