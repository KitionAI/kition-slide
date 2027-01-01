//! Morph: the shapes two slides share move, grow, turn and change into what they are on the new
//! slide; the others fade out and in.

use std::collections::{HashMap, HashSet, VecDeque};

use kition_slide_color::Rgba;
use kition_slide_geom::Xfrm;
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::{Color, Fill, Geom, Shape, ShapeId, ShapeKind, Slide, SlideFile, walk};

use super::geometry::ss;
use crate::{Image, PathMorph, RenderOpts, ShapeState, TextMorph, render_blend};

/// What the shapes of one round of [`morph_pairs`] have in common.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Name(String),
    Identity(String),
    Kind(&'static str, String),
}

/// The shapes of `a` and `b` that are the same thing, so Morph moves one into the other: first the
/// ones a person paired by a name that begins with `!!`, then a shape and its copy, then those of one
/// kind with one name, then with one text, then without text and of one form. Every shape is in
/// one pair at most; a group counts as one shape.
pub fn morph_pairs(a: &Slide, b: &Slide) -> Vec<(ShapeId, ShapeId)> {
    let text = |s: &Shape| s.text.as_ref().map(|t| t.text()).unwrap_or_default();
    let (texts_a, texts_b): (Vec<_>, Vec<_>) = (a.shapes.iter().map(text).collect(), b.shapes.iter().map(text).collect());
    let some = |s: &str| (!s.trim().is_empty()).then(|| s.to_owned());
    let rounds: [&dyn Fn(&Shape, &str) -> Option<Key>; 5] = [
        &|s, _| s.name.starts_with("!!").then(|| Key::Name(s.name.clone())),
        &|s, _| some(&s.identity).map(Key::Identity),
        &|s, _| some(&s.name).map(|name| Key::Kind(s.kind_word(), name)),
        &|s, text| some(text).map(|text| Key::Kind(s.kind_word(), text)),
        &|s, text| s.geom.preset_name().filter(|_| text.trim().is_empty()).map(|form| Key::Kind(s.kind_word(), form.to_owned())),
    ];
    let (mut left_a, mut left_b) = (vec![true; a.shapes.len()], vec![true; b.shapes.len()]);
    let mut pairs = Vec::new();
    for key in rounds {
        // The shapes of `b` still alone, by key, in the slide's order.
        let mut waiting: HashMap<Key, VecDeque<usize>> = HashMap::new();
        for (j, (shape, text)) in b.shapes.iter().zip(&texts_b).enumerate().filter(|(j, _)| left_b[*j]) {
            if let Some(k) = key(shape, text) {
                waiting.entry(k).or_default().push_back(j);
            }
        }
        for (i, (shape, text)) in a.shapes.iter().zip(&texts_a).enumerate() {
            if left_a[i]
                && let Some(j) = key(shape, text).and_then(|k| waiting.get_mut(&k)).and_then(VecDeque::pop_front)
            {
                (left_a[i], left_b[j]) = (false, false);
                pairs.push((shape.id, b.shapes[j].id));
            }
        }
    }
    pairs
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// The box `t` of the way from `a` to `b`: turning the shorter way round, flipped from halfway.
fn between(a: Xfrm, b: Xfrm, t: f64) -> Xfrm {
    if t >= 1.0 {
        return b;
    }
    let turn = (b.rotation - a.rotation + 180.0).rem_euclid(360.0) - 180.0;
    let flips = if t >= 0.5 { b } else { a };
    Xfrm {
        x: lerp(a.x, b.x, t),
        y: lerp(a.y, b.y, t),
        width: lerp(a.width, b.width, t),
        height: lerp(a.height, b.height, t),
        rotation: (a.rotation + turn * t).rem_euclid(360.0),
        ..flips
    }
}

/// The crop of a picture whose box is `x`, `t` of the way from box `xa` cropped by `ca` to `xb`
/// cropped by `cb`: the whole image moves and grows evenly, and the crop is what `x` shows of it.
fn crop_between((ca, xa): ([f64; 4], Xfrm), (cb, xb): ([f64; 4], Xfrm), x: Xfrm, t: f64) -> [f64; 4] {
    // Along one axis: the box's start and size with the crops before and after it.
    let axis = |a: [f64; 4], b: [f64; 4], start: f64, size: f64| {
        let image = |[start, size, before, after]: [f64; 4]| {
            let whole = size / (1.0 - before - after).max(1e-6);
            (start - before * whole, whole)
        };
        let ((sa, wa), (sb, wb)) = (image(a), image(b));
        let (from, whole) = (lerp(sa, sb, t), lerp(wa, wb, t).max(1e-6));
        let before = (start - from) / whole;
        (before, 1.0 - before - size / whole)
    };
    let (l, r) = axis([xa.x, xa.width, ca[0], ca[2]], [xb.x, xb.width, cb[0], cb[2]], x.x, x.width);
    let (top, bottom) = axis([xa.y, xa.height, ca[1], ca[3]], [xb.y, xb.height, cb[1], cb[3]], x.y, x.height);
    let crop = [l, top, r, bottom];
    if crop.iter().all(|v| v.is_finite()) { crop } else { cb }
}

/// A shape without what Morph changes smoothly: who it is, its box and its fill.
fn rest(s: &Shape) -> Shape {
    Shape { id: ShapeId(0), identity: String::new(), name: String::new(), alt_text: String::new(), xfrm: None, fill: None, ..s.clone() }
}

fn crop_of(s: &Shape) -> Option<[f64; 4]> {
    match &s.kind {
        ShapeKind::Picture { fill } => Some(fill.crop),
        _ => None,
    }
}

fn with_crop(mut s: Shape, crop: [f64; 4]) -> Shape {
    if let ShapeKind::Picture { fill } = &mut s.kind {
        fill.crop = crop;
    }
    s
}

/// How one shape turns into another.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// They differ in box and colour at most, or in a picture's crop, or in their outline.
    Moves,
    Reshapes,
    /// One fades into the other on the moving box.
    Fades,
}

fn change(a: &Shape, b: &Shape) -> Change {
    let uncropped = |s: &Shape| with_crop(rest(s), [0.0; 4]);
    let (ra, rb) = (uncropped(a), uncropped(b));
    if ra == rb {
        return Change::Moves;
    }
    let outlined = |s: &Shape| matches!(s.kind, ShapeKind::Shape | ShapeKind::Picture { .. } | ShapeKind::Connector { .. });
    let formless = |s: Shape| Shape { geom: Geom::default(), ..s };
    if outlined(a) && outlined(b) && formless(ra) == formless(rb) { Change::Reshapes } else { Change::Fades }
}

fn plain_color(ctx: &Ctx, s: &Shape) -> Option<Rgba> {
    match resolve::fill(ctx, s) {
        (Some(Fill::Solid(color)), ph) => Some(ctx.color(&color, ph)),
        _ => None,
    }
}

/// The shapes of a slide that `state` shows, a group without the members it hides: the frame's
/// shapes have ids of their own, so the states of a group's members are not looked up there.
fn shown(shapes: &[Shape], state: &dyn Fn(ShapeId) -> ShapeState) -> Vec<Shape> {
    let members = |s: &Shape| match &s.kind {
        ShapeKind::Group { children, child } => Shape { kind: ShapeKind::Group { children: shown(children, state), child: *child }, ..s.clone() },
        _ => s.clone(),
    };
    shapes.iter().filter(|s| !s.hidden && state(s.id).visible).map(members).collect()
}

/// The frame `t` (0..1) of the way through Morph from slide `old` to slide `new`. The state each
/// slide's shapes are in counts: the old slide's as its animations left them, the new one's as they
/// are before its own begin (a shape that comes in with an entrance is not there yet).
pub fn render_morph(
    pres: &SlideFile,
    (old, was): (usize, &dyn Fn(ShapeId) -> ShapeState),
    (new, will): (usize, &dyn Fn(ShapeId) -> ShapeState),
    t: f64,
    opts: &RenderOpts,
) -> Image {
    let (Some(a), Some(b)) = (pres.slides.get(old), pres.slides.get(new)) else { return Image::default() };
    let (Some(ca), Some(cb)) = (Ctx::for_slide(pres, a), Ctx::for_slide(pres, b)) else { return Image::default() };
    let t = ss(if t.is_finite() { t } else { 1.0 });
    let by = b.transition.as_ref().map_or("", |tr| tr.option.as_str());
    let (on_a, on_b) = (shown(&a.shapes, was), shown(&b.shapes, will));
    let (from_a, from_b): (HashMap<ShapeId, &Shape>, HashMap<ShapeId, &Shape>) =
        (on_a.iter().map(|s| (s.id, s)).collect(), on_b.iter().map(|s| (s.id, s)).collect());
    let partner: HashMap<ShapeId, ShapeId> =
        morph_pairs(a, b).into_iter().filter(|(ia, ib)| from_a.contains_key(ia) && from_b.contains_key(ib)).map(|(ia, ib)| (ib, ia)).collect();
    let paired: HashSet<ShapeId> = partner.values().copied().collect();

    // The frame's shapes get ids of their own: the two slides' may clash.
    let mut next = 1u32;
    for slide in [a, b] {
        walk(&slide.shapes, &mut |s, _| next = next.max(s.id.0.saturating_add(1)));
    }
    let mut frame: Vec<(Shape, bool)> = Vec::new();
    let mut states: HashMap<ShapeId, ShapeState> = HashMap::new();
    let mut add = |s: Shape, old: bool, state: ShapeState| {
        let id = ShapeId(next);
        next = next.saturating_add(1);
        states.insert(id, state);
        frame.push((Shape { id, ..s }, old));
        id
    };
    let faded = |state: ShapeState, by: f64| ShapeState { opacity: state.opacity * by, ..state };
    for s in on_a.iter().filter(|s| !paired.contains(&s.id)) {
        add(s.clone(), true, faded(was(s.id), 1.0 - t));
    }
    let (mut texts, mut paths) = (Vec::new(), Vec::new());
    for sb in &on_b {
        let Some(sa) = partner.get(&sb.id).and_then(|id| from_a.get(id)) else {
            add(sb.clone(), false, faded(will(sb.id), t));
            continue;
        };
        // From where the old slide's animations left it.
        let mut from = resolve::xfrm(&ca, sa);
        let moved = was(sa.id).offset;
        (from.x, from.y) = (from.x + moved.x, from.y + moved.y);
        let to = resolve::xfrm(&cb, sb);
        let now = Some(between(from, to, t));
        let kind = change(sa, sb);
        if kind == Change::Fades {
            let id = add(Shape { xfrm: now, ..sb.clone() }, false, ShapeState { opacity: t, ..ShapeState::default() });
            let was = add(Shape { xfrm: now, ..(*sa).clone() }, true, ShapeState { opacity: 1.0 - t, ..ShapeState::default() });
            // Words both texts have travel; the same text in another look does so whatever the option.
            let words = |s: &Shape| s.text.as_ref().filter(|t| !t.is_empty() && matches!(s.kind, ShapeKind::Shape)).map(|t| t.text());
            if let (Some(ta), Some(tb)) = (words(sa), words(sb))
                && (matches!(by, "words" | "characters") || ta.trim() == tb.trim())
            {
                texts.push(TextMorph { old: was, new: id, from, to, chars: by == "characters", t });
            }
            continue;
        }
        let mut s = Shape { xfrm: now, ..sb.clone() };
        if let (Some(x), Some(from_crop), Some(to_crop)) = (now, crop_of(sa), crop_of(sb))
            && from_crop != to_crop
        {
            s = with_crop(s, crop_between((from_crop, from), (to_crop, to), x, t));
        }
        if let (Some(fa), Some(fb)) = (plain_color(&ca, sa), plain_color(&cb, sb))
            && fa != fb
        {
            s.fill = Some(Fill::solid(Color::from(fa.lerp(fb, t))));
        }
        let id = add(s, false, ShapeState::default());
        if kind == Change::Reshapes {
            paths.push(PathMorph { id, from: sa.geom.clone(), from_box: from, to_box: to, t });
        }
    }
    let state = |id: ShapeId| states.get(&id).cloned().unwrap_or_default();
    render_blend(pres, old, new, t, &frame, &texts, &paths, &RenderOpts { state: Some(&state), ..opts.clone() })
}
