//! Playing a slide's animations: the steps a slide show goes through (one per click) and every
//! animated shape's state at a moment of them, for [`render_slide_played`](crate::render_slide_played).
//!
//! The slide's animations are the Animation Pane's flat list. Step 0 holds the animations before
//! the first On Click one: they play as the slide comes up. Every On Click animation starts the
//! next step, and the With Previous and After Previous ones after it join that step: With Previous
//! starts with the animation before it, After Previous once everything before it in the step has
//! ended; each then waits its own delay. The animations a shape's click triggers (`trigger`) are
//! steps of their own after the slide's, one per click on that shape. A by-paragraph build plays
//! each non-empty paragraph in turn: by click when it starts on a click, else one after another.
//!
//! A shape whose first animation is an entrance is hidden until it plays; an exit leaves it hidden.
//! Emphasis effects that change the shape (Spin, Grow/Shrink, Transparency, the colour changes) keep
//! their change once played; Pulse, Teeter and Color Pulse only show while they play. A motion path
//! leaves the shape where the path ends.

use std::collections::HashMap;

use kition_slide_color::Rgba;
use kition_slide_model::anim::{AnimClass, AnimStart, Animation, TextBuild};
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::{ShapeId, SlideFile};
use kurbo::{CubicBez, ParamCurve, ParamCurveArclen, Point, Vec2};

use crate::{ParaState, ShapeState};

/// One step of a slide's animations.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The shape whose click plays this step (`None`: a step of the slide's own sequence).
    pub trigger: Option<ShapeId>,
    /// How long the step plays, in milliseconds, until its last animation ends.
    pub length_ms: f64,
}

/// One animation placed in time (one paragraph of a by-paragraph build).
#[derive(Clone, Debug)]
struct Placed {
    anim: Animation,
    paragraph: Option<usize>,
    step: usize,
    begin: f64,
    length: f64,
    /// The shape's box on the slide and the slide's size, in points.
    frame: (f64, f64, f64, f64),
    slide: (f64, f64),
    color: Option<Rgba>,
}

/// A slide's animations as a slide show plays them ([`Playback::new`]).
#[derive(Clone, Debug, Default)]
pub struct Playback {
    steps: Vec<Step>,
    placed: Vec<Placed>,
    /// The shapes whose click plays a step, with their box on the slide (x, y, width, height).
    triggers: Vec<(ShapeId, [f64; 4])>,
}

/// Where a show is in a slide's steps: the steps played to their end, and the one playing and how
/// far into it (ms).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment<'a> {
    pub done: &'a [usize],
    pub playing: Option<(usize, f64)>,
}

/// The longest an animation plays (ms), repeats included.
const MAX_LENGTH_MS: f64 = 600_000.0;

impl Playback {
    /// The steps of slide `index` (none when there is no such slide). Step 0 is always there,
    /// empty when nothing plays as the slide comes up.
    pub fn new(pres: &SlideFile, index: usize) -> Playback {
        let Some(slide) = pres.slides.get(index) else { return Playback::default() };
        let Some(rctx) = Ctx::for_slide(pres, slide) else { return Playback::default() };
        let size = (pres.slide_size.width.max(1.0), pres.slide_size.height.max(1.0));
        // Each animation of the list once per paragraph it builds, with the start it plays with.
        let mut effects: Vec<(Animation, Option<usize>, AnimStart)> = Vec::new();
        for a in slide.animations.iter().take(10_000) {
            let Some(shape) = kition_slide_model::find_shape(&slide.shapes, a.shape) else { continue };
            let paragraphs: Vec<usize> = match (a.text_build, &shape.text) {
                (TextBuild::ByParagraph, Some(text)) => text.paragraphs.iter().enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, _)| i).collect(),
                _ => Vec::new(),
            };
            if paragraphs.is_empty() {
                effects.push((a.clone(), a.paragraph.map(|p| p as usize), a.start));
            } else {
                for (k, p) in paragraphs.into_iter().enumerate() {
                    let start = match (k, a.start) {
                        (0, start) => start,
                        (_, AnimStart::OnClick) => AnimStart::OnClick,
                        _ => AnimStart::AfterPrevious,
                    };
                    effects.push((a.clone(), Some(p), start));
                }
            }
        }
        let mut steps = vec![Step { trigger: None, length_ms: 0.0 }];
        let mut placed = Vec::new();
        // The slide's sequence, then each trigger's, in the order the triggers first appear.
        let mut triggers: Vec<ShapeId> = Vec::new();
        for (a, _, _) in &effects {
            if let Some(t) = a.trigger
                && !triggers.contains(&t)
            {
                triggers.push(t);
            }
        }
        let frames = triggers
            .iter()
            .filter_map(|&t| {
                let x = resolve::xfrm(&rctx, kition_slide_model::find_shape(&slide.shapes, t)?);
                Some((t, [x.x, x.y, x.width, x.height]))
            })
            .collect();
        for sequence in std::iter::once(None).chain(triggers.into_iter().map(Some)) {
            let mut step: Option<usize> = (sequence.is_none()).then_some(0);
            // Where the With Previous animations of the group being placed start, and where the
            // step's animations so far end.
            let (mut group, mut end) = (0.0_f64, 0.0_f64);
            for (a, paragraph, start) in effects.iter().filter(|(a, _, _)| a.trigger == sequence) {
                if *start == AnimStart::OnClick || step.is_none() {
                    steps.push(Step { trigger: sequence, length_ms: 0.0 });
                    step = Some(steps.len() - 1);
                    (group, end) = (0.0, 0.0);
                } else if *start == AnimStart::AfterPrevious {
                    group = end;
                }
                let at = step.unwrap_or(0);
                let begin = group + f64::from(a.delay_ms);
                let length = play_length(a);
                end = end.max(begin + length);
                if let Some(s) = steps.get_mut(at) {
                    s.length_ms = s.length_ms.max(end);
                }
                let shape = kition_slide_model::find_shape(&slide.shapes, a.shape);
                let x = shape.map(|s| resolve::xfrm(&rctx, s)).unwrap_or_default();
                placed.push(Placed {
                    anim: a.clone(),
                    paragraph: *paragraph,
                    step: at,
                    begin,
                    length,
                    frame: (x.x, x.y, x.width, x.height),
                    slide: size,
                    color: a.color.as_ref().map(|c| rctx.color(c, None)),
                });
            }
        }
        Playback { steps, placed, triggers: frames }
    }

    /// The steps: 0 as the slide comes up, then one per click on the slide, then the triggers'.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The shapes whose click plays a step, each with its box on the slide (x, y, width, height in
    /// points).
    pub fn triggers(&self) -> &[(ShapeId, [f64; 4])] {
        &self.triggers
    }

    /// Whether anything on the slide is animated.
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// The steps of the slide's own sequence played to their end (all of it built).
    pub fn built(&self) -> Vec<usize> {
        (0..self.steps.len()).filter(|&s| self.steps[s].trigger.is_none()).collect()
    }

    /// Every animated shape's state at `moment` (shapes not in the map are as the slide has them).
    pub fn states(&self, moment: &Moment) -> HashMap<ShapeId, ShapeState> {
        let mut out: HashMap<ShapeId, ShapeState> = HashMap::new();
        // A shape or paragraph that comes in with an entrance is hidden before it.
        let mut first: Vec<(ShapeId, Option<usize>)> = Vec::new();
        for p in &self.placed {
            let key = (p.anim.shape, p.paragraph);
            if first.contains(&key) || (p.paragraph.is_some() && first.contains(&(p.anim.shape, None))) {
                continue;
            }
            first.push(key);
            if p.anim.class == AnimClass::Entrance {
                let st = out.entry(p.anim.shape).or_default();
                match p.paragraph {
                    None => st.visible = false,
                    Some(i) => para(st, i).visible = false,
                }
            }
        }
        let latest_main = self
            .steps
            .iter()
            .enumerate()
            .filter(|(i, s)| s.trigger.is_none() && (moment.done.contains(i) || moment.playing.is_some_and(|(p, _)| p == *i)))
            .map(|(i, _)| i)
            .max();
        for p in &self.placed {
            let local = if moment.done.contains(&p.step) {
                f64::INFINITY
            } else {
                match moment.playing {
                    Some((step, t)) if step == p.step && t >= p.begin => t - p.begin,
                    _ => continue,
                }
            };
            let st = out.entry(p.anim.shape).or_default();
            apply(p, local, st);
            // Hidden on the next click: once a later step of the slide's sequence plays.
            if p.anim.after.as_deref() == Some("hideOnNextClick")
                && self.steps.get(p.step).is_some_and(|s| s.trigger.is_none())
                && latest_main.is_some_and(|l| l > p.step)
            {
                st.visible = false;
            }
        }
        out
    }
}

/// How long one animation plays (ms): its duration times its repeats, twice when it plays back.
fn play_length(a: &Animation) -> f64 {
    let once = f64::from(a.duration_ms) * if a.auto_reverse { 2.0 } else { 1.0 };
    let repeats = if a.repeat == u32::MAX { 1.0 } else { f64::from(a.repeat.max(1)) };
    (once * repeats).min(MAX_LENGTH_MS)
}

/// The paragraph state `i` of `st`, added when missing.
fn para(st: &mut ShapeState, i: usize) -> &mut ParaState {
    let at = match st.paras.iter().position(|(p, _)| *p == i) {
        Some(at) => at,
        None => {
            st.paras.push((i, ParaState::default()));
            st.paras.len() - 1
        }
    };
    &mut st.paras[at].1
}

/// Progress (0..1) through the animation `local` ms after it began, with its smooth start and end;
/// and whether it has ended.
fn progress(a: &Animation, length: f64, local: f64) -> (f64, bool) {
    let ended = local >= length;
    let once = f64::from(a.duration_ms);
    let raw = if once <= 0.0 || ended {
        if a.auto_reverse { 0.0 } else { 1.0 }
    } else if a.auto_reverse {
        let f = (local / (once * 2.0)).fract();
        if f < 0.5 { f * 2.0 } else { 2.0 - f * 2.0 }
    } else {
        (local / once).fract()
    };

    (ease(raw, a.smooth_start, a.smooth_end), ended)
}

/// Time to distance with constant acceleration over the first `accel` and deceleration over the
/// last `decel` of the time (fractions; 0 and 0 is linear).
pub(crate) fn ease(t: f64, accel: f64, decel: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let (a, d) = (accel.clamp(0.0, 1.0), decel.clamp(0.0, 1.0));
    let (a, d) = if a + d > 1.0 { (a / (a + d), d / (a + d)) } else { (a, d) };
    if a + d <= 0.0 {
        return t;
    }
    let v = 2.0 / (2.0 - a - d);
    let p = if t < a {
        v * t * t / (2.0 * a)
    } else if t <= 1.0 - d {
        v * (t - a / 2.0)
    } else {
        1.0 - v * (1.0 - t) * (1.0 - t) / (2.0 * d)
    };
    p.clamp(0.0, 1.0)
}

/// The entrance an exit effect plays backwards.
fn entrance_of(effect: &str) -> &str {
    match effect {
        "disappear" => "appear",
        "fadeOut" => "fade",
        "flyOut" => "fly",
        "floatOut" => "float",
        "splitOut" => "split",
        "wipeOut" => "wipe",
        "shapeOut" => "shape",
        "wheelOut" => "wheel",
        "randomBarsOut" => "randomBars",
        "shrinkTurn" => "grow",
        "zoomOut" => "zoom",
        "swivelOut" => "swivel",
        "bounceOut" => "bounce",
        "dissolveOut" => "dissolve",
        other => other,
    }
}

/// `clip` narrowed to `[l, t, r, b]`.
fn clip(st: &mut ShapeState, [l, t, r, b]: [f64; 4]) {
    st.clip = Some(match st.clip {
        Some([l0, t0, r0, b0]) => [l.max(l0), t.max(t0), r.min(r0), b.min(b0)],
        None => [l, t, r, b],
    });
}

fn apply(p: &Placed, local: f64, st: &mut ShapeState) {
    let a = &p.anim;
    let (e, ended) = progress(a, p.length, local);
    match a.class {
        AnimClass::Entrance => {
            show(p, entrance_of(&a.effect), &a.option, e, st);
        }
        AnimClass::Exit => {
            if ended && !a.auto_reverse {
                match p.paragraph {
                    None => st.visible = false,
                    Some(i) => para(st, i).visible = false,
                }
            } else {
                show(p, entrance_of(&a.effect), &a.option, 1.0 - e, st);
            }
        }
        AnimClass::Emphasis => emphasis(p, e, ended, st),
        AnimClass::Path => {
            let path = a.path.clone().unwrap_or_else(|| kition_slide_model::anim::default_path(&a.effect, &a.option));
            let (from, at) = (path_point(&path, 0.0), path_point(&path, e));
            let d = Vec2::new((at.x - from.x) * p.slide.0, (at.y - from.y) * p.slide.1);
            match p.paragraph {
                None => st.offset += d,
                Some(i) => para(st, i).offset += d,
            }
        }
        AnimClass::Media => {}
    }
    if ended && a.after.as_deref() == Some("hide") {
        st.visible = false;
    }
}

/// An entrance `effect` `e` of the way in (0 not yet in, 1 in).
fn show(p: &Placed, effect: &str, option: &str, e: f64, st: &mut ShapeState) {
    let (x, y, w, h) = p.frame;
    let (sw, sh) = p.slide;
    let rest = 1.0 - e;
    // Off the slide on the side `option` names.
    let off = |option: &str| -> Vec2 {
        let mut v = Vec2::ZERO;
        if option.contains("ottom") || option.is_empty() {
            v.y = sh - y;
        }
        if option.starts_with("top") || option.contains("Top") || option == "top" {
            v.y = -(y + h);
        }
        if option.contains("eft") {
            v.x = -(x + w);
        }
        if option.contains("ight") {
            v.x = sw - x;
        }
        v
    };
    if let Some(i) = p.paragraph {
        // A paragraph moves and fades; the reveal and scale effects fade it in.
        let ps = para(st, i);
        ps.visible = true;
        match effect {
            "appear" => {}
            "fly" => ps.offset += off(option) * rest,
            "float" | "rise" => {
                ps.offset.y += if option == "down" { -1.0 } else { 1.0 } * 0.1 * sh * rest;
                ps.opacity *= e;
            }
            _ => ps.opacity *= e,
        }
        return;
    }
    st.visible = true;
    match effect {
        "appear" => {}
        "fade" | "dissolve" | "randomBars" | "wheel" => st.opacity *= e,
        "fly" => st.offset += off(option) * rest,
        "float" => {
            st.offset.y += if option == "down" { -1.0 } else { 1.0 } * 0.1 * sh * rest;
            st.opacity *= e;
        }
        "rise" => {
            st.offset.y += 0.2 * sh * rest;
            st.opacity *= e;
        }
        "bounce" => {
            // Falls in from above and bounces once on landing.
            let fall = if e < 0.7 { 1.0 - (e / 0.7).powi(2) } else { 0.15 * ((e - 0.7) / 0.3 * std::f64::consts::PI).sin() };
            st.offset.y -= (y + h) * fall.max(0.0);
            st.opacity *= (e * 3.0).min(1.0);
        }
        "wipe" | "peek" => {
            clip(
                st,
                match option {
                    "left" => [0.0, 0.0, e, 1.0],
                    "right" => [rest, 0.0, 1.0, 1.0],
                    "top" => [0.0, 0.0, 1.0, e],
                    _ => [0.0, rest, 1.0, 1.0],
                },
            );
            if effect == "peek" {
                let v = match option {
                    "left" => Vec2::new(-w, 0.0),
                    "right" => Vec2::new(w, 0.0),
                    "top" => Vec2::new(0.0, -h),
                    _ => Vec2::new(0.0, h),
                };
                st.offset += v * rest;
            }
        }
        "blinds" | "strips" | "checkerboard" => {
            clip(st, if option == "vertical" || option == "across" { [0.0, 0.0, e, 1.0] } else { [0.0, 0.0, 1.0, e] });
        }
        "split" => {
            let half = e / 2.0;
            clip(st, if option.starts_with("vertical") { [0.5 - half, 0.0, 0.5 + half, 1.0] } else { [0.0, 0.5 - half, 1.0, 0.5 + half] });
        }
        "shape" | "box" | "circle" | "diamond" => {
            let half = e / 2.0;
            clip(st, [0.5 - half, 0.5 - half, 0.5 + half, 0.5 + half]);
        }
        "zoom" => {
            let s = if option == "out" { 1.0 + rest } else { e };
            st.scale = (st.scale.0 * s, st.scale.1 * s);
            st.opacity *= e;
        }
        "grow" | "spinner" => {
            st.scale = (st.scale.0 * e, st.scale.1 * e);
            st.rotate -= rest * if effect == "grow" { 90.0 } else { 360.0 };
            st.opacity *= e;
        }
        "expand" => {
            st.scale.0 *= 0.7 + 0.3 * e;
            st.opacity *= e;
        }
        "swivel" => {
            // Turns two and a half times about its axis as it comes in.
            let s = if e >= 1.0 { 1.0 } else { (e * std::f64::consts::PI * 2.5).cos().abs().max(0.02) };
            if option == "vertical" {
                st.scale.1 *= s;
            } else {
                st.scale.0 *= s;
            }
            st.opacity *= e;
        }
        _ => st.opacity *= e,
    }
}

/// An emphasis effect `e` of the way through.
fn emphasis(p: &Placed, e: f64, ended: bool, st: &mut ShapeState) {
    let a = &p.anim;
    let playing = !ended && e > 0.0;
    let wave = (e * std::f64::consts::PI).sin();
    match a.effect.as_str() {
        "pulse" if playing => {
            let s = 1.0 + 0.05 * wave;
            st.scale = (st.scale.0 * s, st.scale.1 * s);
        }
        "teeter" if playing => st.rotate += 5.0 * (e * std::f64::consts::PI * 4.0).sin(),
        "colorPulse" if playing && wave > 0.5 => st.tint = p.color.or(st.tint),
        "spin" => {
            let by = a.amount.unwrap_or(if a.option == "counterClockwise" { -360.0 } else { 360.0 });
            st.rotate += by * e;
        }
        "growShrink" => {
            let to = a.amount.unwrap_or(1.5);
            let s = 1.0 + (to - 1.0) * e;
            match a.option.as_str() {
                "horizontal" => st.scale.0 *= s,
                "vertical" => st.scale.1 *= s,
                _ => st.scale = (st.scale.0 * s, st.scale.1 * s),
            }
        }
        "transparency" => {
            let by = a.amount.unwrap_or(0.5).clamp(0.0, 1.0);
            st.opacity *= 1.0 - by * e;
        }
        "objectColor" | "fillColor" | "complementaryColor" if e >= 0.5 => st.tint = p.color.or(st.tint),
        _ => {}
    }
}

/// The point `e` (0..1) of the way along a motion path (`M x y L x y C … Z E`, slide fractions),
/// by length.
fn path_point(path: &str, e: f64) -> Point {
    let segments = path_segments(path);
    let total: f64 = segments.iter().map(|c| c.arclen(1e-3)).sum();
    let Some(first) = segments.first() else { return Point::ZERO };
    if total <= 1e-12 {
        return first.p0;
    }
    let mut left = e.clamp(0.0, 1.0) * total;
    for c in &segments {
        let len = c.arclen(1e-3);
        if left <= len || std::ptr::eq(c, segments.last().unwrap_or(c)) {
            let t = if len <= 1e-12 { 1.0 } else { c.inv_arclen(left.min(len), 1e-3) };
            return c.eval(t);
        }
        left -= len;
    }
    first.p0
}

/// A motion path's segments as cubic curves (lines are straight cubics).
fn path_segments(path: &str) -> Vec<CubicBez> {
    let mut out = Vec::new();
    let mut tokens = path.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).peekable();
    let (mut at, mut start) = (Point::ZERO, Point::ZERO);
    let mut command = 'M';
    let number = |t: Option<&str>| t.and_then(|t| t.parse::<f64>().ok()).filter(|v| v.is_finite());
    while out.len() < 10_000 {
        let Some(&token) = tokens.peek() else { break };
        if let Some(c) = token.chars().next().filter(|c| c.is_ascii_alphabetic()) {
            command = c;
            tokens.next();
            if matches!(c, 'Z' | 'z') {
                if at != start {
                    out.push(CubicBez::new(at, at.lerp(start, 1.0 / 3.0), at.lerp(start, 2.0 / 3.0), start));
                }
                at = start;
                continue;
            }
            if matches!(c, 'E' | 'e') {
                break;
            }
            continue;
        }
        let relative = command.is_ascii_lowercase();
        let base = if relative { at.to_vec2() } else { Vec2::ZERO };
        let mut point = || -> Option<Point> { Some(Point::new(number(tokens.next())?, number(tokens.next())?) + base) };
        match command.to_ascii_uppercase() {
            'M' => {
                let Some(q) = point() else { break };
                (at, start) = (q, q);
                command = if relative { 'l' } else { 'L' };
            }
            'L' => {
                let Some(q) = point() else { break };
                out.push(CubicBez::new(at, at.lerp(q, 1.0 / 3.0), at.lerp(q, 2.0 / 3.0), q));
                at = q;
            }
            'C' => {
                let (Some(c1), Some(c2), Some(q)) = (point(), point(), point()) else { break };
                out.push(CubicBez::new(at, c1, c2, q));
                at = q;
            }
            _ => {
                tokens.next();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_is_linear_without_smoothing_and_reaches_both_ends() {
        assert_eq!(ease(0.3, 0.0, 0.0), 0.3);
        assert!(ease(0.0, 0.5, 0.5).abs() < 1e-9);
        assert!((ease(1.0, 0.5, 0.5) - 1.0).abs() < 1e-9);
        assert!(ease(0.1, 0.5, 0.0) < 0.1, "a smooth start begins slower");
    }

    #[test]
    fn a_path_is_walked_by_length() {
        let p = path_point("M 0 0 L 0.25 0 L 0.25 0.25 E", 0.5);
        assert!((p.x - 0.25).abs() < 1e-3 && p.y.abs() < 1e-3, "{p:?}");
        let end = path_point("M 0 0 L 0.25 0 L 0.25 0.25 E", 1.0);
        assert!((end.y - 0.25).abs() < 1e-3, "{end:?}");
        assert_eq!(path_point("", 0.5), Point::ZERO);
    }
}
