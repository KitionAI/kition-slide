//! Laid-out text and click areas of a slide, in slide coordinates, without drawing — for exports
//! that put real text over a raster (PDF text layer, links) and for text extraction.

use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::text::{Autofit, Bullet, Hyperlink, RunExt, TextBody};
use kition_slide_model::{Shape, ShapeKind, SlideFile, Xfrm};
use kition_slide_text::{Opts, TextLayout};
use kurbo::{Affine, Rect};

use crate::{SlideFields, table};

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
    place_slide(pres, index);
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

/// The notes of slide `index` as plain text `size` points high, wrapped in `width` points, from the
/// top left corner on: what a notes page shows below the slide.
pub fn lay_out_notes(pres: &SlideFile, index: usize, width: f64, size: f64) -> Option<PlacedText> {
    let slide = pres.slides.get(index)?;
    let rctx = Ctx::for_slide(pres, slide)?;
    let mut body = TextBody::plain(&slide.notes_text());
    if body.is_empty() {
        return None;
    }
    body.insets = [Some(0.0); 4];
    body.autofit = Some(Autofit::None);
    for paragraph in &mut body.paragraphs {
        paragraph.props.bullet = Some(Bullet::None);
        for run in &mut paragraph.runs {
            run.props.font_family = Some(kition_slide_fonts::DEFAULT_FAMILY.into());
            run.props.font_size = Some(size);
        }
    }
    let shape = Shape { xfrm: Some(Xfrm::new(0.0, 0.0, width, size)), text: Some(body.clone()), ..Default::default() };
    let fields = SlideFields::new(pres.slide_number(index), String::new(), &crate::RenderOpts::default());
    let mut out = Placed::default();
    place_text(&mut out, &rctx, &fields, &shape, &body, Rect::new(0.0, 0.0, width, size), Affine::IDENTITY);
    out.texts.pop()
}

/// Text and links of slide `index` (master and layout graphics first, as rendered).
pub fn place_slide(pres: &SlideFile, index: usize) -> Placed {
    let mut out = Placed::default();
    let Some(slide) = pres.slides.get(index) else { return out };
    let Some(rctx) = Ctx::for_slide(pres, slide) else { return out };
    let fields = SlideFields::new(pres.slide_number(index), pres.header_footer.footer_text.clone(), &crate::RenderOpts::default());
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
                let Some(cell) = t.cell(r, c).filter(|cell| !cell.text.is_empty()) else { continue };
                let body = table::cell_body(rctx, t, r, c, cell);
                let tmp = table::cell_shape(&body);
                place_text(out, rctx, fields, &tmp, &body, rect, m);
            }
        }
        ShapeKind::Chart(_) | ShapeKind::Ink { .. } => {}
        _ => {
            let Some(body) = s.text.as_ref().filter(|b| !b.is_empty()) else { return };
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
        let Some(link) = run_link(body, run.para, run.chars.0) else { continue };
        let Some(line) = layout.lines.iter().find(|l| l.para == run.para && l.start <= run.chars.0 && run.chars.0 <= l.end) else { continue };
        // The run's visual extent (right-to-left runs run from right to left).
        let first = run.glyphs.first().map(|g| g.1).unwrap_or(0.0);
        let (x0, x1) = line.span(run.chars.0, run.chars.1).unwrap_or((first, first));
        let r = Rect::new(x0, line.top, x1, line.bottom);
        out.links.push(PlacedLink { rect: m.transform_rect_bbox(r), link });
    }
    out.texts.push(PlacedText { layout, transform: m, body: body.clone() });
}

/// The hyperlink of the model run containing character `at` of paragraph `para`.
fn run_link(body: &TextBody, para: usize, at: usize) -> Option<Hyperlink> {
    let p = body.paragraphs.get(para)?;
    let mut pos = 0;
    for r in &p.runs {
        let n = r.char_len();
        if at < pos + n.max(1) {
            return r.props.link.clone();
        }
        pos += n;
    }
    None
}
