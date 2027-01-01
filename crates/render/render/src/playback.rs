//! Playing a slide's animations: the steps a slide show goes through (one per click) and every
//! animated shape's state at a moment of them, for [`render_slide_played`](crate::render_slide_played).
//!
//! The slide's animations are the Animation Pane's flat list. Step 0 holds the animations before
//! the first On Click one: they play as the slide comes up. Every On Click animation starts the
//! next step, and the With Previous and After Previous ones after it join that step: With Previous
//! starts with the animation before it, After Previous once everything before it in the step has
//! ended; each then waits its own delay. The animations a shape's click triggers (`trigger`) are
//! steps of their own after the slide's, one per click on that shape. A by-paragraph build plays
//! each non-empty paragraph in turn: by click when it starts on a click, else one after another;
//! each word or letter of a build by word or letter starts a tenth of the effect's time after the one
//! before it.
//!
//! A shape whose first animation is an entrance is hidden until it plays; an exit leaves it hidden.
//! Emphasis effects that change the shape (Spin, Grow/Shrink, Transparency, the colour changes) keep
//! their change once played; Pulse, Teeter, Color Pulse, Bold Flash and Wave only show while they
//! play. A motion path leaves the shape where the path ends. An animation that rewinds leaves the shape
//! as it was before it, and one repeated until the next click goes on after its step is over.

use std::collections::HashMap;
use std::sync::Arc;

use kition_slide_color::{Rgba, SchemeSlot};
use kition_slide_model::anim::{AnimClass, AnimStart, Animation, TextBuild, entrance_of, text_units};
use kition_slide_model::resolve::{self, Ctx};
use kition_slide_model::style::Fill;
use kition_slide_model::{Color, MediaId, ShapeId, SlideFile};
use kurbo::{CubicBez, ParamCurve, ParamCurveArclen, Point, Vec2};

use crate::reveal::{Reveal, Side, Uncover};
use crate::state::{ParaState, Recolor, ShapeState, Units, Wash};

/// One step of a slide's animations.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The shape whose click plays this step (`None`: a step of the slide's own sequence).
    pub trigger: Option<ShapeId>,
    /// How long the step plays, in milliseconds, until its last animation ends (an animation
    /// repeated until the next click: once).
    pub length_ms: f64,
    /// An animation of it repeats until the next click: it goes on after the step's length.
    pub loops: bool,
}

/// When an animation of the slide's list plays ([`Playback::times`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Time {
    /// Its place in the slide's list.
    pub animation: usize,
    pub step: usize,
    /// When in the step it begins, and how long it plays, in milliseconds (repeated until the next
    /// click: once).
    pub begin_ms: f64,
    pub length_ms: f64,
    pub loops: bool,
}

/// What a step does besides moving shapes: a sound, or a clip that plays, pauses or stops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    pub step: usize,
    /// When in the step, in milliseconds.
    pub at_ms: f64,
    pub kind: CueKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueKind {
    Sound(MediaId),
    Play(ShapeId),
    Pause(ShapeId),
    Stop(ShapeId),
}

/// One animation placed in time (one paragraph of a by-paragraph build).
#[derive(Clone, Debug)]
struct Placed {
    /// Its place in the slide's list.
    index: usize,
    anim: Animation,
    paragraph: Option<usize>,
    step: usize,
    begin: f64,
    length: f64,
    /// The shape's box on the slide and the slide's size, in points.
    frame: (f64, f64, f64, f64),
    slide: (f64, f64),
    /// The colour a colour change goes to, and the one the shape has after its animation.
    color: Rgba,
    dim: Rgba,
    /// Whether the shape has a fill: a colour change is its fill's, else its text's.
    filled: bool,
    /// The words or letters a build by word or letter plays one after another.
    units: Option<Count>,
}

/// A text's words or letters: for each paragraph the one each of its characters is of, how many there
/// are, and how long after each the next one starts (ms).
#[derive(Clone, Debug)]
struct Count {
    of: Arc<Vec<Vec<u32>>>,
    count: usize,
    apart: f64,
}

/// How a text plays: Wave runs through the letters whatever the build says.
fn build_of(a: &Animation) -> TextBuild {
    if a.effect == "wave" && a.text_build == TextBuild::AsOne { TextBuild::ByLetter } else { a.text_build }
}

/// A slide's animations as a slide show plays them ([`Playback::new`]).
#[derive(Clone, Debug, Default)]
pub struct Playback {
    steps: Vec<Step>,
    placed: Vec<Placed>,
    /// The shapes whose click plays a step, with their box on the slide (x, y, width, height).
    triggers: Vec<(ShapeId, [f64; 4])>,
    cues: Vec<Cue>,
}

/// Where a show is in a slide's steps: the steps played to their end, and the one playing and how
/// far into it (ms).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment<'a> {
    pub done: &'a [usize],
    pub playing: Option<(usize, f64)>,
}

impl Playback {
    /// The steps of slide `index` (none when there is no such slide). Step 0 is always there,
    /// empty when nothing plays as the slide comes up.
    pub fn new(pres: &SlideFile, index: usize) -> Playback {
        Playback::of(pres, index, |_, a| Some(a.clone()))
    }

    /// The animations `only` (places in the slide's list) as a preview plays them: all in step 0,
    /// one after another without a click, each until-next-click repeat once.
    pub fn preview(pres: &SlideFile, index: usize, only: &[usize]) -> Playback {
        let first = only.iter().min().copied();
        Playback::of(pres, index, |at, a| {
            let start = match a.start {
                _ if Some(at) == first => AnimStart::WithPrevious,
                AnimStart::OnClick => AnimStart::AfterPrevious,
                start => start,
            };
            let repeat = if a.repeat == u32::MAX { 1 } else { a.repeat };
            only.contains(&at).then(|| Animation { start, repeat, trigger: None, ..a.clone() })
        })
    }

    /// Places the slide's animations as `pick` has each of them (`None`: left out).
    fn of(pres: &SlideFile, index: usize, pick: impl Fn(usize, &Animation) -> Option<Animation>) -> Playback {
        let Some(slide) = pres.slides.get(index) else { return Playback::default() };
        let Some(rctx) = Ctx::for_slide(pres, slide) else { return Playback::default() };
        let size = (pres.slide_size.width.max(1.0), pres.slide_size.height.max(1.0));
        // Each animation of the list once per paragraph it builds, with the start it plays with.
        let mut effects: Vec<(usize, Animation, Option<usize>, AnimStart)> = Vec::new();
        for (at, a) in slide.animations.iter().take(10_000).enumerate().filter_map(|(at, a)| Some((at, pick(at, a)?))) {
            let Some(shape) = kition_slide_model::find_shape(&slide.shapes, a.shape) else { continue };
            let paragraphs: Vec<usize> = match (a.text_build, &shape.text) {
                (TextBuild::ByParagraph, Some(text)) => text.paragraphs.iter().enumerate().filter(|(_, p)| !p.is_empty()).map(|(i, _)| i).collect(),
                _ => Vec::new(),
            };
            if paragraphs.is_empty() {
                effects.push((at, a.clone(), a.paragraph.map(|p| p as usize), a.start));
            } else {
                for (k, p) in paragraphs.into_iter().enumerate() {
                    let start = match (k, a.start) {
                        (0, start) => start,
                        (_, AnimStart::OnClick) => AnimStart::OnClick,
                        _ => AnimStart::AfterPrevious,
                    };
                    effects.push((at, a.clone(), Some(p), start));
                }
            }
        }
        let mut steps = vec![Step { trigger: None, length_ms: 0.0, loops: false }];
        let mut placed = Vec::new();
        let mut cues = Vec::new();
        // The slide's sequence, then each trigger's, in the order the triggers first appear.
        let mut triggers: Vec<ShapeId> = Vec::new();
        for (_, a, _, _) in &effects {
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
            for (index, a, paragraph, start) in effects.iter().filter(|(_, a, _, _)| a.trigger == sequence) {
                if *start == AnimStart::OnClick || step.is_none() {
                    steps.push(Step { trigger: sequence, length_ms: 0.0, loops: false });
                    step = Some(steps.len() - 1);
                    (group, end) = (0.0, 0.0);
                } else if *start == AnimStart::AfterPrevious {
                    group = end;
                }
                let at = step.unwrap_or(0);
                let begin = group + f64::from(a.delay_ms);
                let shape = kition_slide_model::find_shape(&slide.shapes, a.shape);
                let build = build_of(a);
                let text =
                    shape.and_then(|s| s.text.as_ref()).filter(|_| paragraph.is_none() && matches!(build, TextBuild::ByWord | TextBuild::ByLetter));
                let units = text.map(|text| text_units(text, build)).filter(|(_, count)| *count > 1).map(|(of, count)| Count {
                    of: Arc::new(of),
                    count,
                    apart: a.apart_ms(),
                });
                let forever = a.repeat == u32::MAX && a.duration_ms > 0;
                let one = a.play_ms();
                let length = one + units.as_ref().map_or(0.0, |u| u.apart * (u.count - 1) as f64);
                end = end.max(begin + length);
                if let Some(s) = steps.get_mut(at) {
                    s.length_ms = s.length_ms.max(end);
                    s.loops |= forever;
                }
                let mut cue = |kind| cues.push(Cue { step: at, at_ms: begin, kind });
                if let Some(sound) = a.sound {
                    cue(CueKind::Sound(sound));
                }
                match a.effect.as_str() {
                    _ if a.class != AnimClass::Media => {}
                    "pause" => cue(CueKind::Pause(a.shape)),
                    "stop" => cue(CueKind::Stop(a.shape)),
                    _ => cue(CueKind::Play(a.shape)),
                }
                let x = shape.map(|s| resolve::xfrm(&rctx, s)).unwrap_or_default();
                placed.push(Placed {
                    index: *index,
                    anim: a.clone(),
                    paragraph: *paragraph,
                    step: at,
                    begin,
                    length: if forever { f64::INFINITY } else { length },
                    frame: (x.x, x.y, x.width, x.height),
                    slide: size,
                    color: rctx.color(a.color.as_ref().unwrap_or(&Color::theme(SchemeSlot::Accent2)), None),
                    dim: rctx.color(a.after_color.as_ref().unwrap_or(&Color::theme(SchemeSlot::Background2)), None),
                    filled: shape.is_some_and(|s| !matches!(resolve::fill(&rctx, s).0, None | Some(Fill::None))),
                    units,
                });
            }
        }
        Playback { steps, placed, triggers: frames, cues }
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

    /// The sounds and the clips the steps start, pause and stop.
    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    /// When each animation of the slide's list plays, in the order they are placed: one that plays
    /// a text by paragraph from its first paragraph to the last one of that step.
    pub fn times(&self) -> Vec<Time> {
        let mut out: Vec<Time> = Vec::new();
        for p in &self.placed {
            let loops = p.length.is_infinite();
            let length = if loops { p.anim.play_ms() } else { p.length };
            match out.iter_mut().find(|time| time.animation == p.index) {
                Some(time) if time.step == p.step => time.length_ms = time.length_ms.max(p.begin + length - time.begin_ms),
                Some(_) => {}
                None => out.push(Time { animation: p.index, step: p.step, begin_ms: p.begin, length_ms: length, loops }),
            }
        }
        out
    }

    /// Whether anything on the slide is animated.
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// The steps of the slide's own sequence played to their end (all of it built).
    pub fn built(&self) -> Vec<usize> {
        (0..self.steps.len()).filter(|&s| self.steps[s].trigger.is_none()).collect()
    }

    /// How long the slide's own steps play one after another, in milliseconds.
    pub fn length_ms(&self) -> f64 {
        self.steps.iter().filter(|step| step.trigger.is_none()).map(|step| step.length_ms).sum()
    }

    /// How long a slide that goes on by itself `after` ms after it came in waits before each step on a
    /// click, in a show and in a film of it alike, in milliseconds. What its own steps leave of that time
    /// is parted evenly: a part before each of them and one after the last. What starts before any click
    /// is such a step where there is something, and waits for nothing.
    pub fn gap_ms(&self, after: u32) -> f64 {
        let at_once = self.placed.iter().any(|p| p.step == 0);
        let own = self.steps.iter().skip(1).filter(|step| step.trigger.is_none()).count() + usize::from(at_once);
        (f64::from(after) - self.length_ms()).max(0.0) / (own + 1) as f64
    }

    /// When each of the slide's own steps ([`built`](Self::built)) starts without a click, `gap` ms
    /// after the one before it is over, and when the last is over: in milliseconds from when the slide
    /// is in.
    pub fn starts(&self, gap: f64) -> (Vec<f64>, f64) {
        let mut over = 0.0;
        let own = self.steps.iter().enumerate().filter(|(_, step)| step.trigger.is_none());
        let starts = own.map(|(index, step)| {
            let at = if index == 0 { 0.0 } else { over + gap };
            over = at + step.length_ms;
            at
        });
        (starts.collect(), over)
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
            // Played and rewound: as before it.
            if !(p.anim.rewind && local >= p.length) {
                apply(p, local, st);
            }
            // Hidden or dimmed on the next click: once a later step of the slide's sequence plays.
            if self.steps.get(p.step).is_some_and(|s| s.trigger.is_none()) && latest_main.is_some_and(|l| l > p.step) {
                match (p.anim.after.as_deref(), p.paragraph) {
                    (Some("hideOnNextClick"), None) => st.visible = false,
                    (Some("hideOnNextClick"), Some(i)) => para(st, i).visible = false,
                    (Some("dim"), None) if p.filled => st.fill = Some(Recolor::To(p.dim, 1.0)),
                    (Some("dim"), None) => st.text.font = Some(Recolor::To(p.dim, 1.0)),
                    (Some("dim"), Some(i)) => para(st, i).font = Some(Recolor::To(p.dim, 1.0)),
                    _ => {}
                }
            }
        }
        out
    }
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

    (bounced(ease(raw, a.smooth_start, a.smooth_end), a.bounce_end), ended)
}

/// `t` arriving early and bouncing back from the end for the last `bounce` of the way (a fraction).
fn bounced(t: f64, bounce: f64) -> f64 {
    let bounce = bounce.clamp(0.0, 0.9);
    if bounce <= 0.0 {
        return t;
    }
    let u = (t - (1.0 - bounce)) / bounce;
    if u <= 0.0 { t / (1.0 - bounce) } else { 1.0 - 0.12 * (1.0 - u) * (u * std::f64::consts::TAU).sin().powi(2) }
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

/// What one animation makes, at a moment, of the shape, paragraph, word or letter it plays on.
#[derive(Clone, Copy, Debug)]
struct Made {
    visible: Option<bool>,
    fill: Option<Recolor>,
    line: Option<Recolor>,
    wash: Option<(Wash, f64)>,
    /// All else: what a part of a text can be, too.
    part: ParaState,
}

impl Made {
    /// Of a part of the text; its colours are its letters'.
    fn part(self) -> ParaState {
        ParaState { visible: self.visible.unwrap_or(true), ..self.part }
    }

    fn onto(self, st: &mut ShapeState) {
        st.visible = self.visible.unwrap_or(st.visible);
        let part = self.part;
        st.opacity *= part.opacity;
        st.offset += part.offset;
        st.scale = (st.scale.0 * part.scale.0, st.scale.1 * part.scale.1);
        st.rotate += part.rotate;
        match part.reveal.map(|reveal| (reveal, reveal.rect())) {
            Some((_, Some([l, t, r, b]))) => {
                st.clip = Some(match st.clip {
                    Some([l0, t0, r0, b0]) => [l.max(l0), t.max(t0), r.min(r0), b.min(b0)],
                    None => [l, t, r, b],
                });
            }
            Some((reveal, None)) => st.reveal = Some(reveal),
            None => {}
        }
        self.colours(st);
        st.text = st.text.and(ParaState { font: part.font, bold: part.bold, underline: part.underline, ..Default::default() });
    }

    /// The shape's own colours.
    fn colours(self, st: &mut ShapeState) {
        st.fill = Recolor::after(st.fill, self.fill);
        st.line = Recolor::after(st.line, self.line);
        st.washes.extend(self.wash);
    }
}

fn apply(p: &Placed, local: f64, st: &mut ShapeState) {
    let ended = local >= p.length;
    // Come in or gone, moved to its place, the text is one with its shape again; what an emphasis made
    // of each word or letter stays theirs.
    let apart = !ended || p.anim.class == AnimClass::Emphasis;
    match (&p.units, p.paragraph) {
        (Some(units), None) if apart => {
            // One unit's own time.
            let one = if p.length.is_finite() { p.length - units.apart * (units.count - 1) as f64 } else { p.length };
            let at = |k: usize| local - units.apart * k as f64;
            // The shape around the text comes with its first unit and goes with its last; it leads the
            // way along a path.
            let mut lead = Vec2::ZERO;
            match p.anim.class {
                AnimClass::Entrance => {
                    st.visible = true;
                    st.body *= progress(&p.anim, one, local).0.clamp(0.0, 1.0);
                }
                AnimClass::Exit => st.body *= 1.0 - progress(&p.anim, one, at(units.count - 1).max(0.0)).0.clamp(0.0, 1.0),
                AnimClass::Path => {
                    lead = made(p, one, local, false).part.offset;
                    st.offset += lead;
                }
                _ => made(p, one, local, false).colours(st),
            }
            let mut states: Vec<ParaState> = (0..units.count)
                .map(|k| match at(k) {
                    local if local >= 0.0 => made(p, one, local, true).part(),
                    _ => ParaState { visible: p.anim.class != AnimClass::Entrance, ..Default::default() },
                })
                .map(|state| ParaState { offset: state.offset - lead, ..state })
                .collect();
            if let Some(was) = st.units.take().filter(|was| was.states.len() == states.len()) {
                states = was.states.into_iter().zip(states).map(|(was, now)| was.and(now)).collect();
            }
            st.units = Some(Units { of: units.of.clone(), states });
        }
        (_, None) => made(p, p.length, local, false).onto(st),
        (_, Some(i)) => {
            let now = para(st, i);
            let made = made(p, p.length, local, true);
            *now = ParaState { visible: made.visible.unwrap_or(now.visible), ..now.and(ParaState { visible: true, ..made.part }) };
        }
    }
    if ended && p.anim.after.as_deref() == Some("hide") {
        match p.paragraph {
            None => st.visible = false,
            Some(i) => para(st, i).visible = false,
        }
    }
}

/// What animation `p`, `length` ms long, makes `local` ms after its start; `part`: of a part of the
/// text rather than the shape.
fn made(p: &Placed, length: f64, local: f64, part: bool) -> Made {
    let a = &p.anim;
    let (e, ended) = progress(a, length, local);
    let mut made = Made { visible: None, fill: None, line: None, wash: None, part: ParaState::default() };
    match a.class {
        AnimClass::Entrance => {
            made.visible = Some(true);
            show(p, &a.effect, e, false, part, &mut made.part);
        }
        AnimClass::Exit => {
            made.visible = Some(!ended || a.auto_reverse);
            if made.visible == Some(true) {
                show(p, entrance_of(&a.effect), 1.0 - e, true, part, &mut made.part);
            }
        }
        AnimClass::Emphasis => emphasis(p, e, ended, part, &mut made),
        AnimClass::Path => {
            let path = a.path.clone().unwrap_or_else(|| kition_slide_model::anim::default_path(&a.effect, &a.option));
            let (from, at) = (path_point(&path, 0.0), path_point(&path, e));
            made.part.offset = Vec2::new((at.x - from.x) * p.slide.0, (at.y - from.y) * p.slide.1);
        }
        AnimClass::Media => {}
    }
    made
}

/// An entrance `effect` `e` of the way in (0 not yet in, 1 in); `leaving`: an exit that plays it
/// backwards.
fn show(p: &Placed, effect: &str, e: f64, leaving: bool, part: bool, st: &mut ParaState) {
    let (x, y, w, h) = p.frame;
    let (sw, sh) = p.slide;
    let option = p.anim.option.as_str();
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
    // Nothing to uncover once it is in, and nothing yet to cover.
    let uncover = |how: Uncover| (rest > 0.0).then_some(Reveal { how, done: if leaving { rest } else { e }, leaving });
    if let Some(how) = Uncover::of(effect, option, p.anim.spokes) {
        st.reveal = uncover(how);
        return;
    }
    match effect {
        "appear" => {}
        "fly" => st.offset += off(option) * rest,
        // The option says where it goes, in or out: up into its place from below it, or up and away.
        "float" => {
            st.offset.y += if (option == "down") == leaving { 1.0 } else { -1.0 } * 0.1 * sh * rest;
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
        // A line of text slides in over the others: it is uncovered in its place.
        "peek" if part => st.reveal = uncover(Uncover::Wipe(Side::of(option))),
        "peek" => {
            // From behind the box's edge: what is still past it does not show.
            let (v, side) = match Side::of(option) {
                Side::Left => (Vec2::new(-w, 0.0), Side::Right),
                Side::Right => (Vec2::new(w, 0.0), Side::Left),
                Side::Top => (Vec2::new(0.0, -h), Side::Bottom),
                Side::Bottom => (Vec2::new(0.0, h), Side::Top),
            };
            st.offset += v * rest;
            st.reveal = (rest > 0.0).then_some(Reveal { how: Uncover::Wipe(side), done: e, leaving: false });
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
            let s = if e >= 1.0 { 1.0 } else { (e * std::f64::consts::PI * 2.5).sin().abs().max(0.02) };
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
fn emphasis(p: &Placed, e: f64, ended: bool, part: bool, made: &mut Made) {
    let a = &p.anim;
    let playing = !ended && e > 0.0;
    let wave = (e * std::f64::consts::PI).sin();
    // A colour change of the whole shape: its fill, or its letters where it has none.
    let object = |made: &mut Made, change: Recolor| {
        if p.filled && !part {
            (made.fill, made.line) = (Some(change), Some(change));
        } else if !p.filled {
            made.part.font = Some(change);
        }
    };
    let st = &mut made.part;
    match a.effect.as_str() {
        "pulse" if playing => {
            let s = 1.0 + 0.05 * wave;
            st.scale = (s, s);
        }
        "teeter" if playing => st.rotate += 5.0 * (e * std::f64::consts::PI * 4.0).sin(),
        "colorPulse" if playing => object(made, Recolor::To(p.color, wave)),
        "spin" => {
            let by = a.amount.unwrap_or(360.0);
            st.rotate += if a.option == "counterClockwise" { -by.abs() } else { by } * e;
        }
        "growShrink" => {
            let to = a.amount.unwrap_or(1.5);
            let s = 1.0 + (to - 1.0) * e;
            st.scale = match a.option.as_str() {
                "horizontal" => (s, 1.0),
                "vertical" => (1.0, s),
                _ => (s, s),
            };
        }
        "transparency" => {
            let by = a.amount.unwrap_or(0.5).clamp(0.0, 1.0);
            st.opacity *= 1.0 - by * e;
        }
        "objectColor" => object(made, Recolor::To(p.color, e)),
        "fillColor" if !part => made.fill = Some(Recolor::To(p.color, e)),
        "lineColor" if !part => made.line = Some(Recolor::To(p.color, e)),
        "fontColor" => st.font = Some(Recolor::To(p.color, e)),
        // A file can name the colour these go to.
        "complementaryColor" | "darken" | "lighten" | "desaturate" if a.color.is_some() => object(made, Recolor::To(p.color, e)),
        "complementaryColor" => object(made, Recolor::Turn(180.0 * e)),
        "desaturate" if !part => made.wash = Some((Wash::Grey, 0.7 * e)),
        "darken" if !part => made.wash = Some((Wash::Black, 0.35 * e)),
        "lighten" if !part => made.wash = Some((Wash::White, 0.35 * e)),
        "underline" => st.underline = e,
        "boldFlash" => st.bold = playing,
        "wave" if playing => {
            st.offset.y -= 0.05 * p.slide.1 * wave;
            st.rotate -= 10.0 * (e * std::f64::consts::TAU).sin();
        }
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
