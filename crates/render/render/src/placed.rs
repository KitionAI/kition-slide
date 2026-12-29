//! Laid-out text and click areas of a slide, in slide coordinates, without drawing — for exports
//! that put real text over a raster (PDF text layer, links) and for text extraction.

use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::{Autofit, Bullet, Hyperlink, Paragraph, RunKind, RunProps, TextBody, TextBodyExt as _};
use kition_slide_model::{Shape, ShapeKind, SlideFile, Xfrm};
use kition_slide_text::{Fields as _, Opts, TextLayout};
use kurbo::{Affine, Rect};

use crate::{RenderOpts, Renderer, SlideFields, table};

/// One shape's text as drawn on the slide.
pub struct PlacedText {
    pub layout: TextLayout,
    /// Shape-local → slide points (text rotation included, flips not: see [`crate::text_transform`]).
    pub transform: Affine,
    pub body: TextBody,
}

/// A clickable area: a shape action or a text hyperlink.
pub struct PlacedLink {
    /// Slide-space bounding box.
    pub rect: Rect,
    pub link: Hyperlink,
}

#[derive(Default)]
pub struct Placed {
    pub texts: Vec<PlacedText>,
    pub links: Vec<PlacedLink>,
}

/// Lays out all the text slide `index` shows, a chart's too, as drawing it does, and draws nothing:
/// the fonts it is drawn with are asked for ([`kition_slide_fonts::package`]).
pub fn lay_out_text(pres: &SlideFile, index: usize) {
    place_slide(pres, index, &RenderOpts::default());
    let Some(slide) = pres.slides.get(index) else { return };
    let Some(rctx) = Ctx::for_slide(pres, slide) else { return };
    let (show_layout, show_master) = resolve::show_master_shapes(slide, rctx.layout);
    let master = show_master.then(|| (rctx.of_master(), rctx.master.shapes.as_slice()));
    let layout = rctx.layout.filter(|_| show_layout).map(|layout| (rctx.of_layout(), layout.shapes.as_slice()));
    for (ctx, shapes) in master.into_iter().chain(layout).chain([(rctx, slide.shapes.as_slice())]) {
        kition_slide_model::walk(shapes, &mut |shape, _| {
            if let ShapeKind::Chart(chart) = &shape.kind {
                let settings = vello_cpu::RenderSettings { num_threads: 0, ..Default::default() };
                let mut nowhere = vello_cpu::RenderContext::new_with(1, 1, settings);
                let size = resolve::xfrm(&ctx, shape);
                crate::chart::draw(&mut nowhere, &ctx, chart, Affine::IDENTITY, size.width, size.height);
            }
        });
    }
}

/// The text of `paragraph` of `shape` as slide `index` drawn with `opts` shows it: its fields with
/// their values, not the text saved in them (a break is `U+000B`). Capitals are how a text looks:
/// its letters are the ones typed.
pub fn shown_paragraph(pres: &SlideFile, index: usize, shape: &Shape, paragraph: &Paragraph, opts: &RenderOpts) -> String {
    let ctx = pres.slides.get(index).and_then(|slide| Ctx::for_slide(pres, slide));
    let fields = Renderer::fields(pres, index, opts);
    let shown = |run: &kition_slide_model::text::Run| {
        let value = match (&run.kind, &ctx) {
            (RunKind::Field { field, format }, Some(ctx)) => {
                fields.field_in(field, format.as_deref(), resolve::run(ctx, shape, paragraph, &run.props).lang.as_deref())
            }
            _ => None,
        };
        value.unwrap_or_else(|| run.content().to_string())
    };
    paragraph.runs.iter().map(shown).collect()
}

/// Slide `index`'s title ([`kition_slide_model::Slide::title`]) as [`shown_paragraph`] has its text.
pub fn shown_title(pres: &SlideFile, index: usize, opts: &RenderOpts) -> String {
    let title = pres.slides.get(index).and_then(|slide| slide.title_shape());
    let paragraphs = title.and_then(|shape| Some((shape, &shape.text.as_ref()?.paragraphs)));
    let shown = paragraphs.map(|(shape, all)| all.iter().map(|p| shown_paragraph(pres, index, shape, p, opts)).collect::<Vec<_>>().join("\n"));
    shown.unwrap_or_default().replace('\u{b}', " ")
}

/// The notes of slide `index` as plain text `size` points high, wrapped in `width` points, from the
/// top left corner on: what a notes page shows below the slide.
pub fn lay_out_notes(pres: &SlideFile, index: usize, width: f64, size: f64, opts: &RenderOpts) -> Option<PlacedText> {
    let slide = pres.slides.get(index)?;
    let rctx = Ctx::for_slide(pres, slide)?;
    if !slide.notes.shows_text() {
        return None;
    }
    let mut body = TextBody { insets: [Some(0.0); 4], autofit: Some(Autofit::None), ..Default::default() };
    body.paragraphs = slide
        .notes
        .paragraphs
        .iter()
        .map(|noted| {
            let mut paragraph = Paragraph::default();
            paragraph.props.bullet = Some(Bullet::None);
            paragraph.runs = noted.runs.clone();
            for run in &mut paragraph.runs {
                let props = RunProps { font_family: Some(kition_slide_fonts::DEFAULT_FAMILY.into()), font_size: Some(size), ..Default::default() };
                run.props = RunProps { lang: run.props.lang.take(), ..props };
                if matches!(run.kind, RunKind::Math(_)) {
                    run.kind = RunKind::Text;
                }
            }
            paragraph
        })
        .collect();
    let shape = Shape { xfrm: Some(Xfrm::new(0.0, 0.0, width, size)), text: Some(body.clone()), ..Default::default() };
    let fields = Renderer::fields(pres, index, opts);
    let mut out = Placed::default();
    place_text(&mut out, &rctx, &fields, &shape, &body, Rect::new(0.0, 0.0, width, size), Affine::IDENTITY);
    out.texts.pop()
}

/// Text and links of slide `index` (master and layout graphics first, as rendered with `opts`).
pub fn place_slide(pres: &SlideFile, index: usize, opts: &RenderOpts) -> Placed {
    let mut out = Placed::default();
    let Some(slide) = pres.slides.get(index) else { return out };
    let Some(rctx) = Ctx::for_slide(pres, slide) else { return out };
    let fields = Renderer::fields(pres, index, opts);
    let (show_layout, show_master) = resolve::show_master_shapes(slide, rctx.layout);
    if show_master {
        let mctx = rctx.of_master();
        for s in rctx.master.shapes.iter().filter(|s| s.ph.is_none()) {
            place(&mut out, &mctx, &fields, s, Affine::IDENTITY, 0);
        }
    }
    if show_layout && let Some(l) = rctx.layout {
        let lctx = rctx.of_layout();
        for s in l.shapes.iter().filter(|s| s.ph.is_none()) {
            place(&mut out, &lctx, &fields, s, Affine::IDENTITY, 0);
        }
    }
    for s in &slide.shapes {
        place(&mut out, &rctx, &fields, s, Affine::IDENTITY, 0);
    }
    out
}

fn place(out: &mut Placed, rctx: &Ctx, fields: &SlideFields, s: &Shape, parent: Affine, depth: usize) {
    if depth > 32 || s.hidden {
        return;
    }
    let x = resolve::xfrm(rctx, s);
    if !x.is_finite() {
        return;
    }
    let m = parent * x.affine();
    if let Some(link) = &s.click {
        out.links.push(PlacedLink { rect: m.transform_rect_bbox(Rect::new(0.0, 0.0, x.width, x.height)), link: link.clone() });
    }
    match &s.kind {
        ShapeKind::Group { children, child } => {
            for (c, gm) in crate::group_children(rctx, &x, child, children, s.fill.as_ref()) {
                place(out, rctx, fields, &c, parent * gm, depth + 1);
            }
        }
        ShapeKind::Table(t) => {
            // Cell text, laid out exactly as the table draws it.
            for (r, c, rect) in table::cell_rects(t, &table::row_heights(rctx, t, fields)) {
                let Some(cell) = t.cell(r, c).filter(|cell| cell.text.shows_text()) else { continue };
                let body = table::cell_body(rctx, t, r, c, cell);
                let tmp = table::cell_shape(&body);
                place_text(out, rctx, fields, &tmp, &body, rect, m);
            }
        }
        ShapeKind::Chart(_) | ShapeKind::Ink { .. } => {}
        _ => {
            let Some(body) = s.text.as_ref().filter(|body| body.shows_text()) else { return };
            let tr = crate::geom_geometry(resolve::geom(rctx, s), x.width, x.height).text_rect;
            place_text(out, rctx, fields, s, body, tr, m);
        }
    }
}

/// Lay out `body` in text rect `tr` of shape `s` (shape-local → slide `m`) and record it and its hyperlinks.
fn place_text(out: &mut Placed, rctx: &Ctx, fields: &SlideFields, s: &Shape, body: &TextBody, tr: Rect, m: Affine) {
    let layout = kition_slide_text::layout_with_transform(
        rctx,
        s,
        body,
        &Opts { rect: tr, fields, prompt_color: None, no_shrink: false, empty_bullets: false },
        m,
    );
    let m = crate::text_transform(m, tr, layout.rotation);
    // Text hyperlinks: one box per line segment of a linked run.
    for run in layout.runs.iter().filter(|r| r.link && !r.glyphs.is_empty()) {
        let Some(link) = run_link(rctx, s, body, &layout, run.para, run.chars.0) else { continue };
        // A line that wraps ends at the character the next one starts with.
        let Some(line) = layout.lines.iter().find(|l| l.para == run.para && (l.start..l.end).contains(&run.chars.0)) else { continue };
        // The run's visual extent (right-to-left runs run from right to left).
        let first = run.glyphs.first().map(|g| g.1).unwrap_or(0.0);
        let (x0, x1) = line.span(run.chars.0, run.chars.1).unwrap_or((first, first));
        let r = Rect::new(x0, line.top, x1, line.bottom);
        out.links.push(PlacedLink { rect: m.transform_rect_bbox(r), link });
    }
    out.texts.push(PlacedText { layout, transform: m, body: body.clone() });
}

/// The hyperlink of the run that character `at` of paragraph `para`, as laid out, is of: its own, or
/// its list style's.
fn run_link(rctx: &Ctx, shape: &Shape, body: &TextBody, layout: &TextLayout, para: usize, at: usize) -> Option<Hyperlink> {
    let run = layout.shown.get(para)?.run_at(at)?;
    let paragraph = body.paragraphs.get(para)?;
    resolve::run(rctx, shape, paragraph, &paragraph.runs.get(run)?.props).link
}
