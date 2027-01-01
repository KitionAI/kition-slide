//! What an animation makes of a shape, of a paragraph of its text or of one word or letter of it at a
//! moment ([`crate::Playback::states`]), and the colours it changes.

use std::sync::Arc;

use kition_slide_color::Rgba;
use kition_slide_model::resolve::Ctx;
use kition_slide_model::style::Fill;
use kurbo::Vec2;

use crate::reveal::Reveal;

/// Animation state of one shape during a slide show or preview.
#[derive(Clone, Debug)]
pub struct ShapeState {
    pub visible: bool,
    pub opacity: f64,
    /// Applied in slide space around the shape's centre: translation (pt), scale, rotation (deg).
    pub offset: Vec2,
    pub scale: (f64, f64),
    pub rotate: f64,
    /// Reveal clip in shape-local unit space (0..1): l, t, r, b.
    pub clip: Option<[f64; 4]>,
    /// What shows of the shape where that is no rectangle.
    pub reveal: Option<Reveal>,
    /// Colour changes of emphasis effects.
    pub fill: Option<Recolor>,
    pub line: Option<Recolor>,
    /// The washes over all that the shape draws, in the order they came, and how strong each is (0..1).
    pub washes: Vec<(Wash, f64)>,
    /// Opacity of the shape without its text, while the text comes or goes word by word or letter by
    /// letter.
    pub body: f64,
    /// All of its text.
    pub text: ParaState,
    /// Per-paragraph states of by-paragraph text builds (paragraph index, state).
    pub paras: Vec<(usize, ParaState)>,
    /// The words' or letters' own states of a build by word or letter.
    pub units: Option<Units>,
}

impl Default for ShapeState {
    fn default() -> Self {
        ShapeState {
            visible: true,
            opacity: 1.0,
            offset: Vec2::ZERO,
            scale: (1.0, 1.0),
            rotate: 0.0,
            clip: None,
            reveal: None,
            fill: None,
            line: None,
            washes: vec![],
            body: 1.0,
            text: ParaState::default(),
            paras: vec![],
            units: None,
        }
    }
}

/// Animation state of one paragraph (or word, or letter), relative to its shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParaState {
    pub visible: bool,
    pub opacity: f64,
    /// Translation in shape-local points.
    pub offset: Vec2,
    /// Around its own middle: scale, rotation (deg).
    pub scale: (f64, f64),
    pub rotate: f64,
    /// What shows of its box.
    pub reveal: Option<Reveal>,
    pub font: Option<Recolor>,
    pub bold: bool,
    /// How much of the text is underlined, from its start (0..1).
    pub underline: f64,
}

impl Default for ParaState {
    fn default() -> Self {
        ParaState {
            visible: true,
            opacity: 1.0,
            offset: Vec2::ZERO,
            scale: (1.0, 1.0),
            rotate: 0.0,
            reveal: None,
            font: None,
            bold: false,
            underline: 0.0,
        }
    }
}

impl ParaState {
    /// This and `inner`, a part of it (a word of the paragraph).
    pub(crate) fn and(self, inner: ParaState) -> ParaState {
        ParaState {
            visible: self.visible && inner.visible,
            opacity: self.opacity * inner.opacity,
            offset: self.offset + inner.offset,
            scale: (self.scale.0 * inner.scale.0, self.scale.1 * inner.scale.1),
            rotate: self.rotate + inner.rotate,
            reveal: inner.reveal.or(self.reveal),
            font: Recolor::after(self.font, inner.font),
            bold: self.bold || inner.bold,
            underline: self.underline.max(inner.underline),
        }
    }

    /// Whether it only hides, fades or moves: what the text painters do by themselves.
    pub(crate) fn is_simple(&self) -> bool {
        *self == ParaState { visible: self.visible, opacity: self.opacity, offset: self.offset, ..Default::default() }
    }
}

/// The states of a text's words or letters.
#[derive(Clone, Debug)]
pub struct Units {
    /// For each paragraph, the unit each of its characters is of.
    pub of: Arc<Vec<Vec<u32>>>,
    pub states: Vec<ParaState>,
}

impl Units {
    /// The unit of character `at` of paragraph `para` (the nearest one for what is no character of
    /// the text: a bullet, a field's longer value).
    pub(crate) fn unit(&self, para: usize, at: usize) -> usize {
        self.of.get(para).and_then(|chars| chars.get(at).or(chars.last())).map_or(0, |unit| *unit as usize)
    }

    pub(crate) fn state(&self, unit: usize) -> ParaState {
        self.states.get(unit).or(self.states.last()).copied().unwrap_or_default()
    }
}

/// A change of colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recolor {
    /// Towards a colour, so far (0..1).
    To(Rgba, f64),
    /// Its hue turned, in degrees.
    Turn(f64),
    /// Its hue turned, and then towards a colour, so far.
    TurnTo(f64, Rgba, f64),
}

impl Recolor {
    pub fn of(self, color: Rgba) -> Rgba {
        let turned = |color: Rgba, by: f64| {
            let (h, s, l) = color.to_hsl();
            Rgba::from_hsl(h + by, s, l, color.a)
        };
        match self {
            Recolor::To(to, by) => color.lerp(Rgba { a: color.a, ..to }, by),
            Recolor::Turn(by) => turned(color, by),
            Recolor::TurnTo(turn, to, by) => Recolor::To(to, by).of(turned(color, turn)),
        }
    }

    /// The colour it goes to and how far, where it goes to one.
    fn to(self) -> Option<(Rgba, f64)> {
        match self {
            Recolor::To(to, by) | Recolor::TurnTo(_, to, by) => Some((to, by.clamp(0.0, 1.0))),
            Recolor::Turn(_) => None,
        }
    }

    /// `was` and then `now`, which begins from the colours `was` left.
    pub(crate) fn after(was: Option<Recolor>, now: Option<Recolor>) -> Option<Recolor> {
        let (Some(was), Some(now)) = (was, now) else { return now.or(was) };
        let turn = |change| match change {
            Recolor::To(..) => 0.0,
            Recolor::Turn(by) | Recolor::TurnTo(by, ..) => by,
        };
        // A turn after a change to a colour turns that colour too.
        let first = was.to().map(|(to, by)| if turn(now) == 0.0 { (to, by) } else { (Recolor::Turn(turn(now)).of(to), by) });
        let to = match (first, now.to()) {
            (Some((a, before)), Some((b, by))) => {
                let both = 1.0 - (1.0 - before) * (1.0 - by);
                Some((if both > 0.0 { a.lerp(b, by / both) } else { b }, both))
            }
            (first, second) => second.or(first),
        };
        Some(match (turn(was) + turn(now), to) {
            (turn, None) => Recolor::Turn(turn),
            (0.0, Some((to, by))) => Recolor::To(to, by),
            (turn, Some((to, by))) => Recolor::TurnTo(turn, to, by),
        })
    }

    /// `fill` in the new colour: a picture or a pattern gives way to a plain colour half way, and what has
    /// no fill gains one.
    pub(crate) fn fill(self, rctx: &Ctx, fill: Option<Fill>, ph: Option<Rgba>) -> Option<Fill> {
        let plain = |c: Rgba| Some(Fill::solid(c.into()));
        match (fill, self.to()) {
            (Some(Fill::Solid(c)), _) => plain(self.of(rctx.color(&c, ph))),
            (Some(Fill::Gradient(mut g)), _) => {
                for stop in &mut g.stops {
                    stop.color = self.of(rctx.color(&stop.color, ph)).into();
                }
                Some(Fill::Gradient(g))
            }
            (None | Some(Fill::None), Some((to, by))) => plain(Rgba { a: (f64::from(to.a) * by).round() as u8, ..to }),
            (Some(_), Some((to, by))) if by >= 0.5 => plain(to),
            (fill, _) => fill,
        }
    }
}

/// What is laid over a shape's own colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wash {
    /// Its colours turn grey.
    Grey,
    Black,
    White,
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAS: Rgba = Rgba::rgb(200, 30, 90);
    const RED: Rgba = Rgba::rgb(220, 20, 20);
    const BLUE: Rgba = Rgba::rgb(20, 40, 230);

    fn near(a: Rgba, b: Rgba, by: u8) -> bool {
        a.r.abs_diff(b.r) <= by && a.g.abs_diff(b.g) <= by && a.b.abs_diff(b.b) <= by && a.a == b.a
    }

    /// Two changes of a colour are the second one on what the first one made.
    #[test]
    fn a_change_of_colour_begins_from_the_one_before_it() {
        let parts = [0.0, 0.25, 0.5, 1.0];
        for (first, second) in parts.iter().flat_map(|a| parts.iter().map(move |b| (*a, *b))) {
            let changes = [
                (Recolor::To(RED, first), Recolor::To(BLUE, second)),
                (Recolor::Turn(180.0 * first), Recolor::To(BLUE, second)),
                (Recolor::Turn(180.0 * first), Recolor::Turn(90.0 * second)),
                // What a turn makes of a colour on its way is not a mix of two turned colours, but for the ends.
                (Recolor::To(RED, first.round()), Recolor::Turn(180.0 * second)),
            ];
            for (was, now) in changes {
                let both = Recolor::after(Some(was), Some(now)).expect("a change");
                assert!(near(both.of(WAS), now.of(was.of(WAS)), 4), "{was:?}, {now:?}: {:?}, not {:?}", both.of(WAS), now.of(was.of(WAS)));
            }
        }
        assert_eq!(Recolor::after(Some(Recolor::To(RED, 0.5)), None), Some(Recolor::To(RED, 0.5)));
        assert_eq!(Recolor::after(None, Some(Recolor::Turn(20.0))), Some(Recolor::Turn(20.0)));
    }
}
