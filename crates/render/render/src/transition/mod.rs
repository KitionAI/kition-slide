//! Slide transitions: what is on the screen between two slides.
//!
//! A frame is drawn over black as [`Layer`]s: each maps part of a source (the old slide, the new
//! one, their backdrops or contents alone, or a plain colour) onto a quad in slide units (0..1, y
//! down), with an opacity per corner. Perspective comes from cards turned in 3-D, soft edges from
//! the corners' opacities, wedges are quads whose last corner repeats the third.
//!
//! One description serves every place that plays a transition: the slide show and the editor's
//! preview draw [`transition_mesh`] with the machine's graphics, the movie export and a browser
//! without them composite the same layers here ([`TransitionStills::frame`]). Morph moves the shapes
//! themselves ([`render_morph`]).

mod compose;
mod effects;
mod geometry;
mod mesh;
mod morph;
#[cfg(test)]
mod tests;

pub use compose::{SlideParts, TransitionStills};
pub use morph::{morph_pairs, render_morph};

/// What a layer shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Source {
    /// The slide going out, and the one coming in.
    Old = 0,
    New = 1,
    Black = 2,
    White = 3,
    /// The slides' backdrops alone: the background with the master's and layout's graphics.
    OldBack = 4,
    NewBack = 5,
    /// The slides' own shapes alone, on nothing.
    OldContent = 6,
    NewContent = 7,
}

type R = [f64; 4];
type P = [f64; 2];
type Q = [[f64; 2]; 4];
const FULL: R = [0.0, 0.0, 1.0, 1.0];

fn corners(r: R) -> Q {
    [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]]
}

/// One textured quad of a transition's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub source: Source,
    /// Where its corners are on the slide: top left, top right, bottom right, bottom left.
    pub quad: Q,
    /// The point of the source at each corner.
    pub uv: Q,
    pub alpha: f64,
    /// Opacity of each corner, on top of `alpha`, blended across the quad.
    pub fade: [f64; 4],
}

impl Layer {
    /// The whole source over the whole slide.
    fn full(source: Source, alpha: f64) -> Layer {
        Layer::rect(source, FULL, FULL, alpha)
    }
    /// The rectangle `src` of the source drawn into `dst`.
    fn rect(source: Source, src: R, dst: R, alpha: f64) -> Layer {
        Layer::quad(source, src, corners(dst), alpha)
    }
    /// The rectangle `src` of the source drawn onto a quad.
    fn quad(source: Source, src: R, quad: Q, alpha: f64) -> Layer {
        Layer { source, quad, uv: corners(src), alpha, fade: [1.0; 4] }
    }
    /// The part of the source at `at`, where it is.
    fn inplace(source: Source, at: R, alpha: f64) -> Layer {
        Layer::rect(source, at, at, alpha)
    }
    /// A triangle with its own source points and corner opacities.
    fn tri_uv(source: Source, p: [P; 3], uv: [P; 3], fade: [f64; 3], alpha: f64) -> Layer {
        Layer { source, quad: [p[0], p[1], p[2], p[2]], uv: [uv[0], uv[1], uv[2], uv[2]], alpha, fade: [fade[0], fade[1], fade[2], fade[2]] }
    }
    fn faded(self, fade: [f64; 4]) -> Layer {
        Layer { fade, ..self }
    }
    /// The layer's shape in black at `k` of its opacity: a card turned from the light.
    fn shade(&self, k: f64) -> Layer {
        Layer { source: Source::Black, alpha: self.alpha * k.clamp(0.0, 1.0), ..*self }
    }
    /// With every number finite and in range.
    fn settled(mut self) -> Layer {
        let f = |v: f64| if v.is_finite() { v } else { 0.0 };
        for c in &mut self.quad {
            *c = c.map(|v| f(v).clamp(-1.0e6, 1.0e6));
        }
        for c in &mut self.uv {
            *c = c.map(|v| f(v).clamp(0.0, 1.0));
        }
        self.fade = self.fade.map(|v| f(v).clamp(0.0, 1.0));
        self.alpha = f(self.alpha).clamp(0.0, 1.0);
        self
    }
}

/// The layers of transition `kind` (an id of `kition_slide_model::anim::TRANSITIONS`) with `option`
/// at `t` (0..1) of its duration on a slide `aspect` wide per unit of height, to draw in order over
/// black. The old slide alone at 0, the new one alone at 1. `morph` is a cross-fade here (see
/// [`render_morph`]) and so is a kind that is not known; `random` is one of the others already
/// ([`picked_transition`]).
pub fn transition_layers(kind: &str, option: &str, t: f64, aspect: f64) -> Vec<Layer> {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let aspect = if aspect.is_finite() && aspect > 0.01 { aspect.min(100.0) } else { 16.0 / 9.0 };
    if t >= 1.0 {
        return vec![Layer::full(Source::New, 1.0)];
    }
    if t <= 0.0 {
        return vec![Layer::full(Source::Old, 1.0)];
    }
    let layers = effects::layers(kind, option, t, aspect);
    layers.into_iter().map(Layer::settled).filter(|l| l.alpha > 0.0 && l.fade.iter().any(|a| *a > 0.0)).collect()
}

/// Whether the transition moves the slides' contents apart from their backdrops, so that a frame
/// needs [`SlideParts`].
pub fn transition_moves_parts(kind: &str, option: &str) -> bool {
    match kind {
        "pan" | "ferris" | "conveyor" | "rotate" | "window" | "orbit" | "flythrough" => true,
        "reveal" => !option.starts_with("black"),
        _ => false,
    }
}

/// The transition to play for `kind` and `option`: `random` is another one for every `seed`,
/// anything else is itself.
pub fn picked_transition<'a>(kind: &'a str, option: &'a str, seed: u64) -> (&'a str, &'a str) {
    if kind != "random" {
        return (kind, option);
    }
    let plays = |id: &str| !matches!(id, "none" | "cut" | "morph" | "random");
    let all: Vec<_> = kition_slide_model::anim::TRANSITIONS.iter().filter(|x| plays(x.0)).collect();
    let pick = |n: usize, salt: u64| (geometry::hash64(seed ^ salt) % n.max(1) as u64) as usize;
    let Some(found) = all.get(pick(all.len(), 0)) else { return ("fade", "") };
    (found.0, found.4.get(pick(found.4.len(), 0x5EED)).copied().unwrap_or(""))
}

/// `layers` as triangles for the machine's graphics, in the order they are drawn: six numbers per
/// corner, `x, y` on the slide and `u, v` in the source (0..1, y down), the opacity and the
/// [`Source`].
pub fn transition_mesh(layers: &[Layer]) -> Vec<f32> {
    let mut out = Vec::with_capacity(layers.len() * 36);
    for layer in layers {
        let (corners, triangles) = mesh::layer_mesh(layer);
        for at in triangles.iter().flatten() {
            if let Some(c) = corners.get(*at as usize) {
                out.extend([c.pos[0], c.pos[1], c.uv[0], c.uv[1], c.a, f64::from(layer.source as u8)].map(|v| v as f32));
            }
        }
    }
    out
}
