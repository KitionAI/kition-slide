//! What a tool event changed of the canvas's pixels, so
//! the editor's canvas repaints only that ([`kition_kit::tools::KitTools::take_damage`]).
//!
//! The canvas shows one slide drawn from the slide file: an event that leaves the slide file, the
//! slide shown, the text being edited and the view as they were changed no pixel (a click that only
//! selects, a hover, a caret moved: the selection and the caret are overlays). Otherwise the slide's
//! own shapes are compared: when only some of them changed, the area is where those shapes drew
//! before and draw now. Where a shape draws (its *footprint*) is not worked out from its frame, its
//! line, its effects and its text: the renderer draws that shape alone, coarsely, and the footprint
//! is where that drawing put pixels, with a margin. A shape that only moved draws where it drew,
//! moved by as much, so a drag draws its shape alone once. Anything else (the background, the
//! layout, the theme, the slide size, the order of the shapes) repaints everything.

use std::collections::HashMap;
use std::sync::Arc;

use kition_slide_engine::Target;
use kition_slide_model::{Shape, ShapeId, Slide, SlideFile};
use kition_slide_render::RenderOpts;

/// Pixels per point of the drawing a footprint is read from.
const PROBE: f64 = 0.5;
/// Points around a footprint: two of its pixels, for what a finer drawing puts at its edges.
const PAD: f64 = 4.0;
/// Points around a shape's frame its footprint is first read in (a quarter of its size when that is more).
const NEAR: f64 = 24.0;

/// What the canvas shows: the slide file as it is drawn (with an input method's composition), the
/// slide, the shape whose text is edited on it (its empty paragraphs show their bullets), the view
/// (slides, a master, a layout) and whether the canvas holds only the current slide.
#[derive(Clone)]
pub(crate) struct Picture {
    pub doc: Arc<SlideFile>,
    pub slide: usize,
    pub editing: Option<ShapeId>,
    pub target: Target,
    pub single: bool,
    /// The canvas's margin around the slide, in points: footprints are read that far off its edges.
    pub margin: f64,
}

/// What an event changed of the pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Damage {
    /// No pixel.
    Nothing,
    /// Pixels in this area of the slide, in slide points `[x0, y0, x1, y1]`.
    Area([f64; 4]),
    /// Maybe any.
    All,
}

/// Where shapes drew, last time it was read: each shape as it was then and its footprint (`None`:
/// it drew nothing), for the slide file `base` (its slide's context: layout, masters, size, …).
#[derive(Default)]
pub(crate) struct Footprints {
    base: Option<(Arc<SlideFile>, usize)>,
    kept: HashMap<ShapeId, (Shape, Option<[f64; 4]>)>,
}

/// A rectangle covering both.
fn join(a: Option<[f64; 4]>, b: Option<[f64; 4]>) -> Option<[f64; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, None) => a,
        (None, b) => b,
    }
}

/// How far `now` is `was` moved, when that is all that changed of it.
fn moved(was: &Shape, now: &Shape) -> Option<(f64, f64)> {
    let (a, b) = (was.xfrm?, now.xfrm?);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    if !(dx.is_finite() && dy.is_finite()) {
        return None;
    }
    let mut back = now.clone();
    if let Some(x) = back.xfrm.as_mut() {
        x.x = a.x;
        x.y = a.y;
    }
    (back == *was).then_some((dx, dy))
}

/// Whether slide `index` of `a` and of `b` is drawn in the same context: everything a slide's
/// picture is drawn from besides its own shapes (its layout, masters and theme, background, number,
/// size, footers, the deck's text defaults, fonts and media).
fn same_context(a: &SlideFile, b: &SlideFile, index: usize) -> bool {
    let (Some(x), Some(y)) = (a.slides.get(index), b.slides.get(index)) else { return false };
    same_slide_context(x, y)
        && a.slides.len() == b.slides.len()
        && a.slide_size == b.slide_size
        && a.first_slide_number == b.first_slide_number
        && a.masters.len() == b.masters.len()
        && a.masters.iter().zip(&b.masters).all(|(m, n)| Arc::ptr_eq(m, n))
        && a.header_footer == b.header_footer
        && a.media.len() == b.media.len()
        && a.media.iter().zip(&b.media).all(|(m, n)| m.id == n.id && Arc::ptr_eq(&m.data, &n.data) && m.link == n.link)
        && a.font_faces == b.font_faces
        && a.embedded_fonts == b.embedded_fonts
        && a.default_text_style == b.default_text_style
}

/// The slide's own context: which slide, its layout, background and master graphics.
fn same_slide_context(x: &Slide, y: &Slide) -> bool {
    x.id == y.id && x.layout == y.layout && x.background == y.background && x.show_master_shapes == y.show_master_shapes
}

impl Footprints {
    /// Where `shape` (of slide `picture.slide` of `doc`) draws, in slide points; `Some(None)` when it
    /// draws nothing, `None` when that cannot be known (the renderer failed).
    fn of(&mut self, doc: &Arc<SlideFile>, picture: &Picture, shape: &Shape) -> Option<Option<[f64; 4]>> {
        let current = self.base.as_ref().is_some_and(|(base, slide)| *slide == picture.slide && same_context(base, doc, picture.slide));
        if !current {
            self.kept.clear();
            self.base = Some((doc.clone(), picture.slide));
        }
        if let Some((was, print)) = self.kept.get(&shape.id) {
            if was == shape {
                return Some(*print);
            }
            if let Some((dx, dy)) = moved(was, shape) {
                let print = print.map(|r| [r[0] + dx, r[1] + dy, r[2] + dx, r[3] + dy]);
                self.kept.insert(shape.id, (shape.clone(), print));
                return Some(print);
            }
        }
        let near = shape.xfrm.filter(|x| x.is_finite()).map(|x| {
            let b = x.bounds();
            let reach = NEAR.max(0.25 * b.width().max(b.height()));
            [b.x0 - reach, b.y0 - reach, b.x1 + reach, b.y1 + reach]
        });
        // Near its frame first (most shapes draw there), the whole slide and margin when it drew
        // up to that area's edge.
        let print = match near.map(|area| probe(doc, picture, shape.id, area)) {
            Some(Some(Probe::Inside(print))) => print,
            Some(None) => return None,
            _ => {
                let margin = picture.margin.max(0.0);
                let whole = [-margin, -margin, doc.slide_size.width + margin, doc.slide_size.height + margin];
                match probe(doc, picture, shape.id, whole)? {
                    Probe::Inside(print) | Probe::Edge(print) => print,
                }
            }
        };
        self.kept.insert(shape.id, (shape.clone(), print));
        Some(print)
    }
}

/// What a coarse drawing of one shape found: where it put pixels (`None`: none), and whether
/// they reach the edge of the area drawn (it may draw past it).
enum Probe {
    Inside(Option<[f64; 4]>),
    Edge(Option<[f64; 4]>),
}

/// Draws shape `id` alone, coarsely, over `area` of the slide (slide points), and answers where it
/// put pixels (slide points, with [`PAD`] around). `None` when the renderer failed.
fn probe(doc: &SlideFile, picture: &Picture, id: ShapeId, area: [f64; 4]) -> Option<Probe> {
    let width = ((area[2] - area[0]) * PROBE).ceil();
    let height = ((area[3] - area[1]) * PROBE).ceil();
    if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0) {
        return None;
    }
    let (w, h) = (width.min(4096.0) as u32, height.min(4096.0) as u32);
    let opts = RenderOpts {
        scale: PROBE,
        edit: true,
        editing: picture.editing,
        offset: (-area[0] * PROBE, -area[1] * PROBE),
        size: Some((w, h)),
        ..RenderOpts::default()
    };
    let image = kition_slide_render::render_slide_shapes(doc, picture.slide, &[id], &opts)?;
    let (iw, ih) = (image.width as usize, image.height as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for (row, line) in image.pixels.chunks_exact(iw.max(1) * 4).enumerate().take(ih) {
        let mut first = None;
        let mut last = None;
        for (column, px) in line.as_chunks::<4>().0.iter().enumerate() {
            if px[3] != 0 {
                first.get_or_insert(column);
                last = Some(column);
            }
        }
        if let (Some(a), Some(b)) = (first, last) {
            x0 = x0.min(a);
            x1 = x1.max(b + 1);
            y0 = y0.min(row);
            y1 = row + 1;
        }
    }
    if x0 == usize::MAX {
        return Some(Probe::Inside(None));
    }
    let edge = x0 == 0 || y0 == 0 || x1 >= iw || y1 >= ih;
    let at = |pixels: usize, from: f64| pixels as f64 / PROBE + from;
    let print = Some([at(x0, area[0]) - PAD, at(y0, area[1]) - PAD, at(x1, area[0]) + PAD, at(y1, area[1]) + PAD]);
    Some(if edge { Probe::Edge(print) } else { Probe::Inside(print) })
}

/// What changed of the pixels between `before` and `after`.
pub(crate) fn between(before: &Picture, after: &Picture, prints: &mut Footprints) -> Damage {
    if before.slide != after.slide || before.target != after.target || before.single != after.single {
        return Damage::All;
    }
    let same_doc = Arc::ptr_eq(&before.doc, &after.doc);
    if same_doc && before.editing == after.editing {
        return Damage::Nothing;
    }
    // A master or a layout on the canvas, or every slide stacked: drawn whole.
    if !after.single || after.target != Target::Slides || before.editing != after.editing {
        return Damage::All;
    }
    let index = after.slide;
    let (Some(a), Some(b)) = (before.doc.slides.get(index), after.doc.slides.get(index)) else { return Damage::All };
    if !same_context(&before.doc, &after.doc, index) {
        return Damage::All;
    }
    if Arc::ptr_eq(a, b) {
        return Damage::Nothing;
    }
    // The shapes both have keep their order (one brought forward is drawn whole).
    let kept = |of: &Slide, other: &Slide| -> Vec<ShapeId> {
        of.shapes.iter().map(|s| s.id).filter(|id| other.shapes.iter().any(|t| t.id == *id)).collect()
    };
    if kept(a, b) != kept(b, a) {
        return Damage::All;
    }
    let mut area = None;
    for was in &a.shapes {
        let now = b.shapes.iter().find(|s| s.id == was.id);
        if now == Some(was) {
            continue;
        }
        let Some(print) = prints.of(&before.doc, before, was) else { return Damage::All };
        area = join(area, print);
        if let Some(now) = now {
            let Some(print) = prints.of(&after.doc, after, now) else { return Damage::All };
            area = join(area, print);
        }
    }
    for now in b.shapes.iter().filter(|s| !a.shapes.iter().any(|t| t.id == s.id)) {
        let Some(print) = prints.of(&after.doc, after, now) else { return Damage::All };
        area = join(area, print);
    }
    match area {
        Some(area) => Damage::Area(area),
        None => Damage::Nothing,
    }
}
