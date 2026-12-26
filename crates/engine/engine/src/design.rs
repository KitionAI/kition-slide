//! Design advice for an agent: what a designer would point out on a slide, each with the commands
//! that change it. Agent generation runs found judges faulting agent-made decks for empty
//! space, small text, flat slides and loose alignment, and that agents act on what an answer says
//! at the step, not on what they would have to look for. `slide.inspect` lists the advice for the
//! slide, and the KitDrawing text commands answer the advice on the object they made or changed.
//!
//! Advice is not a diagnostic: nothing here is wrong, only plainer than a designer would leave it.

use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::{Fill, LayoutType, Shape, ShapeId, ShapeKind, SlideFile};
use serde_json::{Value, json};

/// The largest text under this share of the slide height is a small title (32–44 pt on 540).
const TITLE_SHARE: f64 = 0.052;
/// Text under this share of the slide height is hard to read when presented (14 pt on 540).
pub(crate) const MIN_SHARE: f64 = 0.026;
/// The largest text should be at least this many times the next size.
const HIERARCHY: f64 = 1.4;
/// Empty space above or below the content worth pointing out, as a share of the slide height.
const EMPTY_SHARE: f64 = 0.35;
/// WCAG's contrast ratio for normal text, and for large text (24 pt and up).
const CONTRAST: f64 = 4.5;
const CONTRAST_LARGE: f64 = 3.0;
const LARGE: f64 = 24.0;
/// Content spanning less of the slide than this reads as sparse.
const COVERAGE: f64 = 0.45;
/// The least share of the slide a shape of its layout or master covers to count as content that
/// fills it: a picture or a panel, not a logo or a line.
const ART: f64 = 0.02;
/// The width a slide is drawn at to read what is behind its text, pixels.
const DRAWN: f64 = 480.0;
/// Text is hard to read when this share of what is behind its lines is too close to its colour.
const UNREAD: f64 = 1.0 / 3.0;
/// A title at or above this size should be at least SemiBold.
const TITLE_WEIGHT: f32 = 600.0;
/// Left edges this close (points) look like a missed alignment rather than a choice.
const NEAR: (f64, f64) = (1.0, 10.0);

fn advice(code: &str, message: String, shapes: &[ShapeId], try_: &[&str]) -> Value {
    json!({ "code": code, "message": message, "shapes": shapes.iter().map(|id| id.0).collect::<Vec<_>>(), "try": try_ })
}

/// One text object as laid out: its box, its largest and smallest text, and its text colour.
struct Text {
    id: ShapeId,
    name: String,
    left: f64,
    /// Laid-out lines in slide coordinates, for the occupied area of transparent text boxes.
    bounds: [f64; 4],
    largest: f64,
    smallest: f64,
    /// The weight its largest text is set in (700 for faux bold).
    weight: f32,
    color: Option<[u8; 3]>,
    /// Characters set at each size, for the slide's body size.
    chars: Vec<(f64, usize)>,
    /// The colour right behind the text: the topmost solid shape under its centre, if any.
    behind: Option<Behind>,
    /// Its lines on the slide, `[left, top, right, bottom]`, before the shape's rotation.
    lines: Vec<[f64; 4]>,
    /// The centre the shape turns about, and by how many degrees.
    turned: (f64, f64, f64),
}

/// What is behind a text, read without drawing it.
#[derive(Clone, Copy)]
struct Behind {
    color: [u8; 3],
    /// One colour all over; a picture, a gradient or a group has several, and `color` their average.
    plain: bool,
}

impl Text {
    /// The contrast its size needs.
    fn needed(&self) -> f64 {
        if self.largest >= LARGE { CONTRAST_LARGE } else { CONTRAST }
    }
}

fn luminance(c: [u8; 3]) -> f64 {
    let ch = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Whether a shape covers (nearly) the whole slide: a background panel, not content.
fn full_slide(x: &kition_slide_geom::Xfrm, w: f64, h: f64) -> bool {
    x.width >= w * 0.95 && x.height >= h * 0.95
}

/// The colour a shape's fill shows behind its text, as drawn: its own fill or the one it takes
/// from its style or placeholder; a gradient's stops averaged, a pattern's two colours mixed. A
/// picture, no fill or a mostly transparent fill shows what is behind it (`None`).
fn fill_color(ctx: &Ctx, shape: &Shape) -> Option<[u8; 3]> {
    let (fill, ph) = resolve::fill(ctx, shape);
    let mean = |colors: Vec<kition_slide_color::Rgba>| -> Option<[u8; 3]> {
        let opaque: Vec<_> = colors.into_iter().filter(|c| c.a >= 128).collect();
        if opaque.is_empty() {
            return None;
        }
        let n = opaque.len() as f64;
        let avg = |f: fn(&kition_slide_color::Rgba) -> u8| (opaque.iter().map(|c| f64::from(f(c))).sum::<f64>() / n).round() as u8;
        Some([avg(|c| c.r), avg(|c| c.g), avg(|c| c.b)])
    };
    match fill? {
        Fill::Solid(color) => mean(vec![ctx.color(&color, ph)]),
        Fill::Gradient(g) => mean(g.stops.iter().map(|stop| ctx.color(&stop.color, ph)).collect()),
        Fill::Pattern(pattern) => mean(vec![ctx.color(&pattern.fg, ph), ctx.color(&pattern.bg, ph)]),
        _ => None,
    }
}

/// The average colour of a picture's opaque pixels.
fn picture_color(pres: &SlideFile, media: kition_slide_model::MediaId) -> Option<[u8; 3]> {
    kition_slide_render::average_color(&pres.media(media)?.data)
}

/// The colour the slide shows behind its own shapes: its background (a picture's average colour,
/// a gradient's stops averaged), then whatever its layout and master draw over the whole slide (a
/// full-slide picture or panel), as the slide is drawn.
fn backdrop(ctx: &Ctx, slide: &kition_slide_model::Slide, w: f64, h: f64) -> Option<[u8; 3]> {
    let rgb = |c: kition_slide_color::Rgba| [c.r, c.g, c.b];
    let mut color = match resolve::background(ctx, Some(slide)) {
        (Fill::Solid(c), ph) => Some(rgb(ctx.color(&c, ph))),
        (Fill::Gradient(g), ph) => {
            let stops: Vec<[u8; 3]> = g.stops.iter().map(|stop| rgb(ctx.color(&stop.color, ph))).collect();
            let n = stops.len().max(1) as u32;
            (!stops.is_empty()).then(|| [0, 1, 2].map(|i| u8::try_from(stops.iter().map(|c| u32::from(c[i])).sum::<u32>() / n).unwrap_or(u8::MAX)))
        }
        (Fill::Picture(picture), _) => picture_color(ctx.pres, kition_slide_model::style::picture_media(&picture)),
        _ => None,
    };
    for shape in behind_slide(ctx, slide) {
        let Some(x) = shape.xfrm else { continue };
        if !full_slide(&x, w, h) {
            continue;
        }
        if let Some(shown) = shown_color(ctx, shape) {
            color = Some(shown);
        }
    }
    color
}

/// The master's and layout's own shapes the slide shows under its shapes (not placeholders),
/// bottom to top.
fn behind_slide<'a>(ctx: &Ctx<'a>, slide: &kition_slide_model::Slide) -> impl Iterator<Item = &'a Shape> {
    let shown = slide.show_master_shapes;
    let master = if shown && ctx.layout.is_none_or(|l| l.show_master_shapes) { ctx.master.shapes.as_slice() } else { &[] };
    let layout = if shown { ctx.layout.map_or(&[][..], |l| l.shapes.as_slice()) } else { &[] };
    master.iter().chain(layout).filter(|s| !s.hidden && s.ph.is_none())
}

/// Whether a shape shows a picture: one itself, or filled with one.
fn is_picture(ctx: &Ctx, shape: &Shape) -> bool {
    matches!(shape.kind, ShapeKind::Picture { .. }) || matches!(resolve::fill(ctx, shape).0, Some(Fill::Picture(_)))
}

/// What a shape shows behind the text drawn over it.
fn shown(ctx: &Ctx, shape: &Shape) -> Option<Behind> {
    let color = shown_color(ctx, shape)?;
    let plain = matches!(shape.kind, ShapeKind::Shape) && matches!(resolve::fill(ctx, shape).0, Some(Fill::Solid(_)));
    Some(Behind { color, plain })
}

/// The colour a shape shows: a picture's average colour, else its fill's ([`fill_color`]).
fn shown_color(ctx: &Ctx, shape: &Shape) -> Option<[u8; 3]> {
    match &shape.kind {
        ShapeKind::Picture { fill } => picture_color(ctx.pres, kition_slide_model::style::picture_media(fill)),
        _ => fill_color(ctx, shape),
    }
}

/// Of `texts`, those that are hard to read on slide `index` as it is drawn: the slide is drawn
/// small without its words, and each text's colour compared with what is then behind its lines. A
/// text on a photograph, over several panels or in front of a group is read where it stands.
fn unread<'a>(pres: &SlideFile, index: usize, texts: Vec<&'a Text>) -> Vec<&'a Text> {
    if texts.is_empty() {
        return texts;
    }
    let mut bare = pres.clone();
    let Some(slide) = bare.slides.get_mut(index) else { return texts };
    without_words(&mut std::sync::Arc::make_mut(slide).shapes, 0);
    let scale = DRAWN / pres.slide_size.width.max(1.0);
    let drawn = kition_slide_render::render_slide(&bare, index, &kition_slide_render::RenderOpts { scale, ..Default::default() });
    let behind = |x: f64, y: f64| {
        let at = |v: f64, size: u32| (v * scale).clamp(0.0, f64::from(size.max(1) - 1)) as u32;
        let [r, g, b, _] = drawn.pixel(at(x, drawn.width), at(y, drawn.height));
        [r, g, b]
    };
    texts
        .into_iter()
        .filter(|text| {
            let Some(color) = text.color else { return false };
            let (cx, cy, degrees) = text.turned;
            let (sin, cos) = degrees.to_radians().sin_cos();
            let (mut points, mut close) = (0u32, 0u32);
            for [left, top, right, bottom] in &text.lines {
                for column in 0..24 {
                    for row in 0..4 {
                        let x = left + (right - left) * (f64::from(column) + 0.5) / 24.0 - cx;
                        let y = top + (bottom - top) * (f64::from(row) + 0.5) / 4.0 - cy;
                        points += 1;
                        close += u32::from(contrast(color, behind(cx + x * cos - y * sin, cy + x * sin + y * cos)) < text.needed());
                    }
                }
            }
            f64::from(close) > f64::from(points) * UNREAD
        })
        .collect()
}

/// Empties the words of `shapes` and of their members: what is left is what stands behind them.
fn without_words(shapes: &mut [Shape], depth: usize) {
    for shape in shapes {
        shape.text = None;
        if let ShapeKind::Group { children, .. } = &mut shape.kind
            && depth < 64
        {
            without_words(children, depth + 1);
        }
    }
}

/// What a designer would point out on slide `index`, most telling first.
pub fn slide_advice(pres: &SlideFile, index: usize) -> Vec<Value> {
    advise(pres, index, true)
}

/// [`slide_advice`]; without `draw`, a text over more than one colour is left out of the contrast
/// advice, which only drawing the slide can tell of.
fn advise(pres: &SlideFile, index: usize, draw: bool) -> Vec<Value> {
    let Some(slide) = pres.slides.get(index) else { return vec![] };
    let Some(ctx) = Ctx::for_slide(pres, slide) else { return vec![] };
    let (w, h) = (pres.slide_size.width, pres.slide_size.height);
    let mut texts: Vec<Text> = vec![];
    let (mut top, mut bottom, mut left, mut right) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    let mut accents = 0usize;
    // Solid shapes and pictures drawn so far (bottom to top): what text drawn later sits on,
    // starting with what the master and layout draw under the slide's own shapes.
    let mut panels: Vec<(kition_slide_geom::Xfrm, Behind)> = vec![];
    // The background the slide shows under all of it.
    let ground = resolve::background(&ctx, Some(slide)).0;
    let ground = backdrop(&ctx, slide, w, h).map(|color| Behind { color, plain: matches!(ground, Fill::Solid(_)) });
    let under = |panels: &[(kition_slide_geom::Xfrm, Behind)], x: &kition_slide_geom::Xfrm| {
        let (cx, cy) = (x.x + x.width / 2.0, x.y + x.height / 2.0);
        panels.iter().rev().find(|(p, _)| cx >= p.x && cx <= p.x + p.width && cy >= p.y && cy <= p.y + p.height).map(|(_, behind)| *behind)
    };
    // The template's own pictures and panels fill the slide too.
    let mut art: Vec<kition_slide_geom::Xfrm> = vec![];
    for shape in behind_slide(&ctx, slide) {
        let Some(x) = shape.xfrm else { continue };
        if let Some(behind) = shown(&ctx, shape) {
            panels.push((x, behind));
        }
        if !full_slide(&x, w, h) && x.width * x.height >= w * h * ART {
            art.push(x);
        }
    }
    // The footer row (slide.headerFooter's footer, slide number and date) is small by design and
    // sits outside the content: it is neither text to enlarge nor content that fills the slide.
    let content = |s: &&Shape| !s.hidden && !s.ph_type().is_some_and(|k| k.is_footer_kind());
    for shape in slide.shapes.iter().filter(content) {
        let x = shape.xfrm.unwrap_or_else(|| resolve::xfrm(&ctx, shape));
        let solid = fill_color(&ctx, shape);
        if let (ShapeKind::Picture { .. }, Some(behind)) = (&shape.kind, shown(&ctx, shape)) {
            panels.push((x, behind));
        }
        // What a group's members draw is not one colour: the text over it is read as drawn.
        if let (ShapeKind::Group { .. }, Some(behind)) = (&shape.kind, under(&panels, &x).or(ground)) {
            panels.push((x, Behind { plain: false, ..behind }));
        }
        let panel = shown(&ctx, shape).filter(|_| solid.is_some());
        if x.width <= 0.0 || x.height <= 0.0 || full_slide(&x, w, h) {
            panels.extend(panel.map(|behind| (x, behind)));
            if full_slide(&x, w, h) && (solid.is_some() || !matches!(shape.fill, None | Some(Fill::None))) {
                accents += 1; // a full-slide panel or picture still gives the slide a look
            }
            continue;
        }
        let laid = laid_text(&ctx, shape, &x);
        let has_text = laid.is_some();
        let mut bounds = [x.x, x.y, x.x + x.width, x.y + x.height];
        if let Some(mut t) = laid {
            if solid.is_none() && x.rotation == 0.0 {
                bounds = t.bounds;
            }
            t.behind = panel.or_else(|| under(&panels, &x));
            texts.push(t);
        }
        panels.extend(panel.map(|behind| (x, behind)));
        if !has_text || !matches!(shape.fill, None | Some(Fill::None)) || !matches!(shape.kind, ShapeKind::Shape) {
            accents += 1;
        }
        top = top.min(bounds[1]);
        bottom = bottom.max(bounds[3]);
        left = left.min(bounds[0]);
        right = right.max(bounds[2]);
    }
    // The footer row is still read against what is behind it, for contrast only.
    let footers: Vec<Text> = slide
        .shapes
        .iter()
        .filter(|s| !s.hidden && s.ph_type().is_some_and(|k| k.is_footer_kind()))
        .filter_map(|shape| {
            let x = shape.xfrm.unwrap_or_else(|| resolve::xfrm(&ctx, shape));
            let mut t = laid_text(&ctx, shape, &x)?;
            t.behind = shown(&ctx, shape).or_else(|| under(&panels, &x));
            Some(t)
        })
        .collect();
    let mut out = vec![];
    if texts.is_empty() {
        return out;
    }
    let largest = texts.iter().map(|t| t.largest).fold(0.0, f64::max);
    // The body size: the size most characters on the slide are set in.
    let mut by_size: Vec<(f64, usize)> = vec![];
    for (size, n) in texts.iter().flat_map(|t| t.chars.iter().copied()) {
        match by_size.iter_mut().find(|(s, _)| (*s - size).abs() < 0.5) {
            Some((_, count)) => *count += n,
            None => by_size.push((size, n)),
        }
    }
    let body = by_size.iter().max_by_key(|(_, n)| *n).map_or(largest, |(s, _)| *s);
    let title = texts.iter().max_by(|a, b| a.largest.total_cmp(&b.largest)).map(|t| t.id);
    if largest < h * TITLE_SHARE {
        out.push(advice(
            "design.small-title",
            format!(
                "The largest text on this slide is {:.0} pt. Slide titles are usually {:.0}–{:.0} pt, in a bold weight; enlarge its box with it so the text still fits.",
                largest,
                h * 0.06,
                h * 0.082
            ),
            &title.into_iter().collect::<Vec<_>>(),
            &["drawing.text {ids, text} (a run's fontSize)", "drawing.text {ids, text} (a run's bold)", "drawing.transform {ids: [one id], frame}"],
        ));
    }
    if (largest - body).abs() >= 0.5 && largest < body * HIERARCHY {
        out.push(advice(
            "design.weak-hierarchy",
            format!("The largest text is {largest:.0} pt and the body text {body:.0} pt: too close to read as title and body. Make the title at least {HIERARCHY}× the body, or bolder."),
            &title.into_iter().collect::<Vec<_>>(),
            &["drawing.text {ids, text} (a run's fontSize)", "drawing.text {ids, text} (a run's bold)"],
        ));
    }
    if let Some(t) = texts.iter().max_by(|a, b| a.largest.total_cmp(&b.largest))
        && t.largest >= LARGE
        && t.weight < TITLE_WEIGHT
    {
        out.push(advice(
            "design.thin-type",
            format!("The title \"{}\" is set in a regular weight ({:.0}); titles look finished in SemiBold or Bold.", t.name, t.weight),
            &[t.id],
            &["drawing.text {ids, text} (a run's bold)"],
        ));
    }
    let small: Vec<&Text> = texts.iter().filter(|t| t.smallest < h * MIN_SHARE).collect();
    if !small.is_empty() {
        out.push(advice(
            "design.small-text",
            format!(
                "{} {} text under {:.0} pt, hard to read when presented. Keep body text at {:.0} pt or more.",
                small.iter().map(|t| format!("\"{}\"", t.name)).collect::<Vec<_>>().join(", "),
                if small.len() == 1 { "has" } else { "have" },
                (h * MIN_SHARE).ceil(),
                (h * 0.033).round()
            ),
            &small.iter().map(|t| t.id).collect::<Vec<_>>(),
            &["drawing.text {ids, text} (a run's fontSize)"],
        ));
    }
    // The template's own pictures and panels are part of what fills the slide; a picture over all of
    // it leaves nothing empty, and a cover or a divider is meant to be.
    for x in &art {
        top = top.min(x.y);
        bottom = bottom.max(x.y + x.height);
        left = left.min(x.x);
        right = right.max(x.x + x.width);
    }
    let pictured = |shape: &Shape| {
        let x = shape.xfrm.unwrap_or_else(|| resolve::xfrm(&ctx, shape));
        full_slide(&x, w, h) && is_picture(&ctx, shape)
    };
    let filled = matches!(resolve::background(&ctx, Some(slide)).0, Fill::Picture(_))
        || behind_slide(&ctx, slide).chain(slide.shapes.iter().filter(|shape| !shape.hidden)).any(pictured)
        || ctx.layout.is_some_and(|layout| matches!(layout.kind, LayoutType::Title | LayoutType::SectionHeader));
    let (above, below) = if filled { (0.0, 0.0) } else { (top.max(0.0), (h - bottom).max(0.0)) };
    // The share of the slide the content spans (its bounding box): judges called decks "empty"
    // and "sparse" more often for KHP (58 against 39 judgements).
    let spanned = ((right.min(w) - left.max(0.0)).max(0.0) * (bottom.min(h) - top.max(0.0)).max(0.0)) / (w * h).max(1.0);
    if !filled && above <= h * EMPTY_SHARE && below <= h * EMPTY_SHARE && spanned < COVERAGE {
        out.push(advice(
            "design.empty-space",
            format!(
                "The content spans only {:.0}% of the slide. Use the space: larger text and visuals, a wider layout, or a supporting image or chart.",
                spanned * 100.0
            ),
            &[],
            &["drawing.transform {ids: [one id], frame}", "drawing.text {ids, text} (a run's fontSize)", "drawing.insert {kind: shape|chart, frame}"],
        ));
    }
    if above > h * EMPTY_SHARE || below > h * EMPTY_SHARE {
        let (where_, share) = if below >= above { ("below", below / h) } else { ("above", above / h) };
        out.push(advice(
            "design.empty-space",
            format!(
                "{:.0}% of the slide's height {where_} the content is empty. Spread the content over the slide (larger text, bigger visuals) or add a supporting visual.",
                share * 100.0
            ),
            &[],
            &["drawing.transform {ids: [one id], frame}", "drawing.text {ids, text} (a run's fontSize)", "drawing.insert {kind: shape|chart, frame}"],
        ));
    }
    // A picture or panel the master or layout draws over the whole slide is not a plain background.
    let covered = behind_slide(&ctx, slide).any(|shape| shape.xfrm.is_some_and(|x| full_slide(&x, w, h)) && shown_color(&ctx, shape).is_some());
    let solid = matches!(resolve::background(&ctx, Some(slide)).0, Fill::Solid(_)) && !covered;
    if solid && accents == 0 {
        out.push(advice(
            "design.plain-slide",
            "The slide is text on a plain background, with no shape, picture or chart. An accent bar, a coloured panel, an icon or a gradient background gives it a designed look.".into(),
            &[],
            &["drawing.insert {kind: shape, geometry, frame, fill}", "slide.background {gradient}"],
        ));
    }
    {
        // Each text against what is right behind it: a panel under it, else the slide background
        // (light text on dark cards used to be measured against the light slide). One found too
        // faint is then read on the slide as drawn.
        let faint: Vec<&Text> = texts
            .iter()
            .chain(&footers)
            .filter(|t| {
                let behind = t.behind.or(ground).filter(|behind| draw || behind.plain);
                matches!((t.color, behind), (Some(color), Some(behind)) if contrast(color, behind.color) < t.needed())
            })
            .collect();
        let low = if draw { unread(pres, index, faint) } else { faint };
        if !low.is_empty() {
            out.push(advice(
                "design.low-contrast",
                format!(
                    "{} {} too little contrast with what is behind {} (under {CONTRAST}:1, or {CONTRAST_LARGE}:1 for text of {LARGE} pt and up). Darken or lighten the text, or put it on a panel.",
                    low.iter().map(|t| format!("\"{}\"", t.name)).collect::<Vec<_>>().join(", "),
                    if low.len() == 1 { "has" } else { "have" },
                    if low.len() == 1 { "it" } else { "them" }
                ),
                &low.iter().map(|t| t.id).collect::<Vec<_>>(),
                &["drawing.text {ids, text} (a run's color)"],
            ));
        }
    }
    let mut lefts: Vec<&Text> = texts.iter().collect();
    lefts.sort_by(|a, b| a.left.total_cmp(&b.left));
    let near: Vec<ShapeId> =
        lefts.windows(2).filter(|p| (NEAR.0..=NEAR.1).contains(&(p[1].left - p[0].left))).flat_map(|p| [p[0].id, p[1].id]).collect();
    if !near.is_empty() {
        out.push(advice(
            "design.near-alignment",
            "Some text starts a few points left or right of the text next to it: it reads as a misalignment. Line the left edges up.".into(),
            &near,
            &["arrange.align {horizontal: left, to: selection, ids}"],
        ));
    }
    out
}

/// The advice that names `id`, for the answer of a command that made or changed it.
pub fn shape_advice(pres: &SlideFile, index: usize, id: ShapeId) -> Vec<Value> {
    advise(pres, index, false)
        .into_iter()
        .filter(|a| a["shapes"].as_array().is_some_and(|s| s.iter().any(|v| v.as_u64() == Some(u64::from(id.0)))))
        .collect()
}

fn laid_text(ctx: &Ctx, shape: &Shape, x: &kition_slide_geom::Xfrm) -> Option<Text> {
    let body = shape.text.as_ref()?;
    if body.text().trim().is_empty() || !matches!(shape.kind, ShapeKind::Shape) {
        return None;
    }
    let geo = kition_slide_render::shape_geometry(shape, x.width, x.height);
    let opts = kition_slide_text::Opts {
        rect: geo.text_rect,
        fields: &kition_slide_text::NoFields,
        prompt_color: None,
        no_shrink: false,
        empty_bullets: false,
    };
    let laid = kition_slide_text::layout(ctx, shape, body, &opts);
    let runs: Vec<&kition_slide_text::GlyphRun> = laid.runs.iter().filter(|r| r.cells.iter().any(|(_, c)| !c.is_whitespace())).collect();
    let largest = runs.iter().map(|r| r.size).fold(0.0, f64::max);
    let smallest = runs.iter().map(|r| r.size).fold(f64::MAX, f64::min);
    if largest <= 0.0 {
        return None;
    }
    let biggest = runs.iter().max_by(|a, b| a.size.total_cmp(&b.size));
    let color = biggest.map(|r| [r.color.r, r.color.g, r.color.b]);
    let weight = biggest.map_or(400.0, |r| if r.fake_bold { 700.0 } else { r.face.weight });
    // Line extents are shape-local, like the inner box.
    let left = x.x + laid.lines.iter().map(|l| l.extent.0).fold(laid.inner.x1, f64::min).max(laid.inner.x0.min(laid.inner.x1));
    let mut chars: Vec<(f64, usize)> = vec![];
    for r in &runs {
        let n = r.cells.iter().filter(|(_, c)| !c.is_whitespace()).count();
        match chars.iter_mut().find(|(s, _)| (*s - r.size).abs() < 0.5) {
            Some((_, count)) => *count += n,
            None => chars.push((r.size, n)),
        }
    }
    let bounds = [
        x.x + laid.lines.iter().map(|l| l.extent.0).fold(f64::INFINITY, f64::min),
        x.y + laid.lines.iter().map(|l| l.top).fold(f64::INFINITY, f64::min),
        x.x + laid.lines.iter().map(|l| l.extent.1).fold(f64::NEG_INFINITY, f64::max),
        x.y + laid.lines.iter().map(|l| l.bottom).fold(f64::NEG_INFINITY, f64::max),
    ];
    let lines = laid.lines.iter().filter(|l| l.extent.1 > l.extent.0).map(|l| [x.x + l.extent.0, x.y + l.top, x.x + l.extent.1, x.y + l.bottom]);
    let turned = (x.x + x.width / 2.0, x.y + x.height / 2.0, x.rotation);
    Some(Text {
        bounds,
        id: shape.id,
        name: shape.name.clone(),
        left,
        largest,
        smallest,
        weight,
        color,
        chars,
        behind: None,
        lines: lines.collect(),
        turned,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Session;

    fn codes(advice: &Value) -> Vec<String> {
        advice.as_array().into_iter().flatten().filter_map(|a| a["code"].as_str().map(str::to_owned)).collect()
    }

    fn text_box(s: &mut Session, frame: Value, size: f64, text: &str) -> Value {
        s.execute(
            "drawing.insert",
            &json!({ "kind": "textBox", "frame": frame, "text": {"paragraphs": [{ "runs": [{ "text": text, "fontSize": size, "color": {"rgb": "#222222"} }] }] }}),
        )
        .unwrap()
    }

    /// In agent generation runs, light text on a dark card on a light slide was reported as low
    /// contrast in 19 of 24 decks, measured against the slide. It is measured against the card;
    /// light text straight on the light slide still is.
    #[test]
    fn contrast_is_measured_against_the_panel_behind_the_text() {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
        s.execute("slide.background", &json!({ "color": {"rgb": "#F8FAFC"} })).unwrap();
        s.execute("drawing.insert", &json!({ "kind": "shape", "geometry": { "preset": "roundRect" }, "frame": { "x": 360, "y": 180, "width": 240, "height": 260 }, "fill": {"color": {"rgb": "#0F172A"}} }))
            .unwrap();
        let on_card = s
            .execute("drawing.insert", &json!({ "kind": "textBox", "frame": { "x": 376, "y": 250, "width": 208, "height": 60 }, "text": {"paragraphs": [{ "runs": [{ "text": "$12", "fontSize": 40, "color": {"rgb": "#E2E8F0"} }] }] }}))
            .unwrap()["id"]
            .clone();
        let off_card = s
            .execute("drawing.insert", &json!({ "kind": "textBox", "frame": { "x": 60, "y": 470, "width": 280, "height": 30 }, "text": {"paragraphs": [{ "runs": [{ "text": "Footnote", "fontSize": 18, "color": {"rgb": "#E2E8F0"} }] }] }}))
            .unwrap()["id"]
            .clone();
        let advice = s.execute("slide.inspect", &json!({})).unwrap()["design"].clone();
        let low = advice.as_array().unwrap().iter().find(|a| a["code"] == "design.low-contrast").expect("the text off the card");
        let st = s.doc().unwrap();
        let local = |v: &Value| crate::cmd::drawing::local_id(st, v.as_str().unwrap()).unwrap().0;
        let named: Vec<u64> = low["shapes"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
        assert!(named.contains(&u64::from(local(&off_card))) && !named.contains(&u64::from(local(&on_card))), "{low}");
    }

    /// A plain slide (small close sizes, empty lower half, nothing but text, edges a few
    /// points apart) gets advice, and the object a command made carries the advice on it; a
    /// designed slide gets none, and the suggested commands run as written.
    #[test]
    fn a_plain_slide_gets_advice_and_a_designed_one_none() {
        let mut s = Session::with_new();
        s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
        let title = text_box(&mut s, json!({ "x": 60, "y": 40, "width": 600, "height": 40 }), 24.0, "Quarterly review");
        assert!(codes(&title["design"]).contains(&"design.small-title".to_string()), "{title}");
        text_box(&mut s, json!({ "x": 64, "y": 90, "width": 600, "height": 40 }), 12.0, "Revenue grew in every region");
        let advice = &s.execute("slide.inspect", &json!({})).unwrap()["design"];
        for code in ["design.small-title", "design.small-text", "design.empty-space", "design.plain-slide", "design.near-alignment"] {
            assert!(codes(advice).contains(&code.to_string()), "{code}: {advice}");
        }

        let mut s = Session::with_new();
        s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
        s.execute("slide.background", &json!({ "gradient": { "stops": [{ "position": 0, "color": {"rgb": "#ffffff"} }, { "position": 1, "color": {"rgb": "#e8ecf4"} }], "angle": 90, "rotateWithShape": false } })).unwrap();
        s.execute(
            "drawing.insert",
            &json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 0, "y": 0, "width": 12, "height": 540 }, "fill": {"color": {"rgb": "#5645D4"}} }),
        )
        .unwrap();
        let title = s
            .execute(
                "drawing.insert",
                &json!({ "kind": "textBox", "frame": { "x": 60, "y": 60, "width": 840, "height": 70 }, "text": {"paragraphs": [{ "runs": [{ "text": "Quarterly review", "fontSize": 40, "bold": true, "color": {"rgb": "#222222"} }] }] }}),
            )
            .unwrap();
        assert!(codes(&title["design"]).is_empty(), "{title}");
        text_box(&mut s, json!({ "x": 60, "y": 170, "width": 840, "height": 300 }), 20.0, "Revenue grew in every region\nMargins held");
        s.execute("drawing.insert", &json!({ "kind": "chart", "frame": { "x": 500, "y": 200, "width": 400, "height": 300 } })).unwrap();
        let advice = &s.execute("slide.inspect", &json!({})).unwrap()["design"];
        assert!(codes(advice).is_empty(), "{advice}");
    }

    /// A footer and slide number on every slide is one slide.headerFooter: a slide made after it
    /// shows them too, and their small text is not advice to enlarge (nor content that fills the
    /// slide); text that is too small in the content still is.
    #[test]
    fn the_footer_row_is_on_every_slide_and_not_small_text() {
        let mut s = Session::with_new();
        s.execute("slide.layout", &json!({ "layout": "blank" })).unwrap();
        s.execute("slide.headerFooter", &json!({ "slideNumber": true, "footerText": "Quarterly review" })).unwrap();
        s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
        let footer_row = |s: &Session| -> Vec<kition_slide_model::PhType> {
            let st = s.doc().unwrap();
            st.doc.slides[st.selection.slide].shapes.iter().filter_map(|x| x.ph_type()).filter(|k| k.is_footer_kind()).collect()
        };
        let row = footer_row(&s);
        assert!(
            row.contains(&kition_slide_model::PhType::Footer) && row.contains(&kition_slide_model::PhType::SlideNum),
            "the slide made after slide.headerFooter: {row:?}"
        );
        s.execute(
            "drawing.insert",
            &json!({ "kind": "textBox", "frame": { "x": 60, "y": 60, "width": 840, "height": 70 }, "text": {"paragraphs": [{ "runs": [{ "text": "Quarterly review", "fontSize": 40, "bold": true, "color": {"rgb": "#222222"} }] }] }}),
        )
        .unwrap();
        s.execute(
            "drawing.insert",
            &json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 0, "y": 0, "width": 12, "height": 540 }, "fill": {"color": {"rgb": "#5645D4"}} }),
        )
        .unwrap();
        text_box(&mut s, json!({ "x": 60, "y": 150, "width": 840, "height": 330 }), 20.0, "Revenue grew in every region\nMargins held");
        let advice = &s.execute("slide.inspect", &json!({})).unwrap()["design"];
        assert!(!codes(advice).contains(&"design.small-text".to_string()), "{advice}");
        assert!(!codes(advice).contains(&"design.low-contrast".to_string()), "the footer row reads on a white slide: {advice}");
        text_box(&mut s, json!({ "x": 60, "y": 440, "width": 400, "height": 30 }), 10.0, "Source: finance");
        let advice = &s.execute("slide.inspect", &json!({})).unwrap()["design"];
        assert!(codes(advice).contains(&"design.small-text".to_string()), "{advice}");
    }
}
