//! Text bodies: the text of a shape, a table cell and the notes is kition-office-core's stored text
//! (`TextBody` with its frame members, `Paragraph`, `Run`, `RunProps`, list styles, hyperlinks), as
//! doc and sheet store it. What is Slide's own sits beside a body, on the shape that holds it: what
//! a saved shrink result is (`Shape::autofit_saved`, `Shape::autofit_input`). The DrawingML words
//! of these values are the `.pptx` reader's and writer's.
//!
//! The extension traits below are what Slide reads from the shared types; they keep no second copy
//! of a value.

pub use kition_office_core::math::Math;
pub use kition_office_core::stored::{
    ALIGN_LAST_WORDS, ALIGN_WORDS, Action, Align, AlignLast, Autofit, Bullet, Caps, Expand, FontAlign, Hyperlink, JUSTIFY_BY_WORDS, JustifyBy,
    LevelStyle, ListStyle, MarkValue, ParaProps, Paragraph, RUN_MARKS, Run, RunKind, RunMark, RunProps, Spacing, Strikethrough, TabAlign, TabStop,
    TextBody, TextDirection, Underline, VerticalAlign, Warp, run_mark,
};

use crate::style::{Glow, Reflection, Shadow};
use crate::{MediaId, SlideId};

/// What Slide reads from a run.
pub trait RunExt {
    /// The characters the run adds to its paragraph, counted (a break is one).
    fn char_len(&self) -> usize;
}

impl RunExt for Run {
    fn char_len(&self) -> usize {
        self.content().chars().count()
    }
}

/// What Slide reads from and does to a paragraph.
pub trait ParagraphExt {
    fn char_len(&self) -> usize;
    /// Joins adjacent text runs with the same properties and drops empty text runs.
    fn normalize(&mut self);
    /// Joins adjacent non-empty text runs with the same properties, as a stored paragraph holds
    /// them (one run); answers whether it joined any.
    fn join_equal_runs(&mut self) -> bool;
}

impl ParagraphExt for Paragraph {
    fn char_len(&self) -> usize {
        self.runs.iter().map(RunExt::char_len).sum()
    }
    fn normalize(&mut self) {
        let mut out: Vec<Run> = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            if r.kind == RunKind::Text && r.text.is_empty() {
                continue;
            }
            if let Some(last) = out.last_mut()
                && last.kind == RunKind::Text
                && r.kind == RunKind::Text
                && last.props == r.props
            {
                last.text.push_str(&r.text);
                continue;
            }
            out.push(r);
        }
        self.runs = out;
    }
    fn join_equal_runs(&mut self) -> bool {
        let joinable =
            |a: &Run, b: &Run| a.kind == RunKind::Text && b.kind == RunKind::Text && !a.text.is_empty() && !b.text.is_empty() && a.props == b.props;
        if !self.runs.windows(2).any(|pair| joinable(&pair[0], &pair[1])) {
            return false;
        }
        let mut out: Vec<Run> = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            if let Some(last) = out.last_mut()
                && joinable(last, &r)
            {
                last.text.push_str(&r.text);
                continue;
            }
            out.push(r);
        }
        self.runs = out;
        true
    }
}

/// What Slide reads from a text body.
pub trait TextBodyExt {
    /// Every character, with one separator between paragraphs.
    fn char_len(&self) -> usize;
    /// Whether it holds a field (a slide number, a date).
    fn has_field(&self) -> bool;
    /// Whether it shows any text. A field with no text saved in it still shows its value.
    fn shows_text(&self) -> bool;
}

impl TextBodyExt for TextBody {
    fn has_field(&self) -> bool {
        self.paragraphs.iter().any(|p| p.runs.iter().any(|r| matches!(r.kind, RunKind::Field { .. })))
    }
    fn shows_text(&self) -> bool {
        !self.is_empty() || self.has_field()
    }
    fn char_len(&self) -> usize {
        let n: usize = self.paragraphs.iter().map(ParagraphExt::char_len).sum();
        n + self.paragraphs.len().saturating_sub(1)
    }
}

/// What Slide reads from a run's properties: the effects it draws on glyphs (outer shadow, glow,
/// reflection) and whether the text is underlined.
pub trait RunPropsExt {
    fn shadow(&self) -> Option<&Shadow>;
    fn glow(&self) -> Option<&Glow>;
    fn reflection(&self) -> Option<&Reflection>;
    /// Underlined by any line (`underline` set and not `none`).
    fn underlined(&self) -> bool;
}

impl RunPropsExt for RunProps {
    fn shadow(&self) -> Option<&Shadow> {
        self.effects.as_ref().and_then(|e| e.shadow.as_ref())
    }
    fn glow(&self) -> Option<&Glow> {
        self.effects.as_ref().and_then(|e| e.glow.as_ref())
    }
    fn reflection(&self) -> Option<&Reflection> {
        self.effects.as_ref().and_then(|e| e.reflection.as_ref())
    }
    fn underlined(&self) -> bool {
        self.underline.is_some_and(|u| u != Underline::None)
    }
}

/// A hyperlink action going to slide `id`: the shared action names the slide by its id, as an
/// agent names it, `slide:<n>` (the slide's object id in the KDM file).
pub fn slide_action(id: SlideId) -> Action {
    Action::Slide { slide: format!("slide:{}", id.0) }
}

/// The slide a go-to-slide action names, in memory; `None` for another action or a slide string
/// that is not a slide number.
pub fn action_slide(action: &Action) -> Option<SlideId> {
    match action {
        Action::Slide { slide } => slide.trim().strip_prefix("slide:").and_then(|n| n.parse().ok()).map(SlideId),
        _ => None,
    }
}

/// A picture bullet of media item `id` (its media key).
pub fn picture_bullet(id: MediaId) -> Bullet {
    Bullet::Picture { media: id.key() }
}

/// An equation run as the `.pptx` reader keeps it: its linear form as text and its OMML.
pub fn math_run(text: &str, props: RunProps, omml: String) -> Run {
    Run { text: text.into(), kind: RunKind::Math(Box::new(Math { omml, ..Default::default() })), props }
}

/// The OMML an equation run keeps (`None` for another run).
pub fn run_omml(run: &Run) -> Option<&str> {
    match &run.kind {
        RunKind::Math(m) => Some(m.omml.as_str()),
        _ => None,
    }
}
