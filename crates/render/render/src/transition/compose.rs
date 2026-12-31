//! A transition's frame drawn without the machine's graphics.

use super::mesh::layer_mesh;
use super::{Layer, Source, transition_layers, transition_moves_parts};
use crate::{Image, RenderOpts, SlidePart, render_slide_part};
use kition_slide_model::SlideFile;

/// Two slides as backdrop and contents, for the transitions that move the contents over the
/// backdrops ([`transition_moves_parts`]). Nothing is black and empty: before the first slide.
#[derive(Clone, Debug, Default)]
pub struct SlideParts {
    pub old_back: Option<Image>,
    pub old_content: Option<Image>,
    pub new_back: Image,
    pub new_content: Image,
}

/// The pictures one transition is made of, all of one size.
#[derive(Clone, Debug, Default)]
pub struct TransitionStills {
    /// The slide going out (`None`: black, where the show starts).
    pub old: Option<Image>,
    pub new: Image,
    pub parts: Option<SlideParts>,
}

impl TransitionStills {
    /// The stills of a transition from slide `from`, whose picture `old` is, to slide `to`, whose
    /// picture `new` is; the slides' parts are drawn as `was` and `opts` say when `kind` needs them.
    pub fn new(
        pres: &SlideFile,
        (from, old, was): (Option<usize>, Option<Image>, &RenderOpts),
        (to, new, opts): (usize, Image, &RenderOpts),
        kind: &str,
        option: &str,
    ) -> TransitionStills {
        let parts = transition_moves_parts(kind, option).then(|| SlideParts {
            old_back: from.map(|i| render_slide_part(pres, i, SlidePart::Backdrop, was)),
            old_content: from.map(|i| render_slide_part(pres, i, SlidePart::Content, was)),
            new_back: render_slide_part(pres, to, SlidePart::Backdrop, opts),
            new_content: render_slide_part(pres, to, SlidePart::Content, opts),
        });
        TransitionStills { old, new, parts }
    }

    /// The frame of transition `kind` with `option`, `t` (0..1) of the way through.
    pub fn frame(&self, kind: &str, option: &str, t: f64) -> Image {
        let aspect = f64::from(self.new.width) / f64::from(self.new.height.max(1));
        self.compose(&transition_layers(kind, option, t, aspect))
    }

    /// `layers` drawn in order over black.
    pub fn compose(&self, layers: &[Layer]) -> Image {
        let (width, height) = (self.new.width, self.new.height);
        let mut out = Image { width, height, pixels: [0u8, 0, 0, 255].repeat(width as usize * height as usize) };
        for layer in layers {
            if let Some(texture) = self.texture(layer.source) {
                draw(&mut out, layer, &texture);
            }
        }
        out
    }

    /// What `source` shows; `None`: nothing. Without the parts a backdrop is its whole slide.
    fn texture(&self, source: Source) -> Option<Texture<'_>> {
        fn slide(image: Option<&Image>) -> Texture<'_> {
            image.filter(|image| image.width > 0 && image.height > 0).map_or(Texture::Plain(0.0), Texture::Image)
        }
        Some(match (source, &self.parts) {
            (Source::Black, _) => Texture::Plain(0.0),
            (Source::White, _) => Texture::Plain(255.0),
            (Source::Old, _) | (Source::OldBack, None) => slide(self.old.as_ref()),
            (Source::New, _) | (Source::NewBack, None) => slide(Some(&self.new)),
            (Source::OldBack, Some(parts)) => slide(parts.old_back.as_ref()),
            (Source::NewBack, Some(parts)) => slide(Some(&parts.new_back)),
            (Source::OldContent, Some(parts)) => Texture::Image(parts.old_content.as_ref()?),
            (Source::NewContent, Some(parts)) => Texture::Image(&parts.new_content),
            (Source::OldContent | Source::NewContent, None) => return None,
        })
    }
}

enum Texture<'a> {
    Image(&'a Image),
    /// An opaque grey.
    Plain(f32),
}

impl Texture<'_> {
    /// Premultiplied RGBA (0..255) at `(u, v)`, between the pixels around it.
    fn at(&self, u: f64, v: f64) -> [f32; 4] {
        let image = match self {
            Texture::Plain(c) => return [*c, *c, *c, 255.0],
            Texture::Image(image) => image,
        };
        let (w, h) = (image.width as usize, image.height as usize);
        if w == 0 || h == 0 {
            return [0.0; 4];
        }
        let x = (u * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
        let y = (v * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let (a, b, c, d) = (pixel(image, x0, y0), pixel(image, x1, y0), pixel(image, x0, y1), pixel(image, x1, y1));
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bottom = c[k] + (d[k] - c[k]) * fx;
            top + (bottom - top) * fy
        })
    }
}

fn pixel(image: &Image, x: usize, y: usize) -> [f32; 4] {
    let i = (y * image.width as usize + x) * 4;
    image.pixels.get(i..i + 4).map_or([0.0; 4], |p| [p[0], p[1], p[2], p[3]].map(f32::from))
}

fn draw(out: &mut Image, layer: &Layer, texture: &Texture) {
    // A whole slide where it is, at full strength: its pixels as they are.
    if *layer == Layer::full(layer.source, 1.0)
        && let Texture::Image(image) = texture
        && image.pixels.len() == out.pixels.len()
        && !matches!(layer.source, Source::OldContent | Source::NewContent)
    {
        out.pixels.copy_from_slice(&image.pixels);
        return;
    }
    let (corners, triangles) = layer_mesh(layer);
    let (w, h) = (f64::from(out.width), f64::from(out.height));
    for t in triangles {
        let [Some(a), Some(b), Some(c)] = t.map(|i| corners.get(i as usize)) else { continue };
        let alpha = [a.a, b.a, c.a].map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
        if alpha.iter().any(|v| *v > 0.0) {
            triangle(out, [a.pos, b.pos, c.pos].map(|p| [p[0] * w, p[1] * h]), [a.uv, b.uv, c.uv], alpha, texture);
        }
    }
}

/// Draws one triangle with corners `p` (pixels), source points `uv` and opacities `alpha`.
fn triangle(out: &mut Image, p: [[f64; 2]; 3], uv: [[f64; 2]; 3], alpha: [f64; 3], texture: &Texture) {
    let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
    if !area.is_finite() || area.abs() < 1e-9 {
        return;
    }
    // Each corner's share of a point is `x * slope + at_zero` along a row.
    let side = |a: [f64; 2], b: [f64; 2]| (-(b[1] - a[1]) / area, (b[0] - a[0]) / area, a);
    let sides = [side(p[1], p[2]), side(p[2], p[0]), side(p[0], p[1])];
    let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in p {
        (top, bottom) = (top.min(q[1]), bottom.max(q[1]));
    }
    let width = out.width as usize;
    let rows = top.floor().max(0.0) as usize..bottom.ceil().clamp(0.0, f64::from(out.height)) as usize;
    for y in rows {
        // A hair off the pixels' centres, so that a point on an edge two triangles share is in one
        // of them only.
        let fy = y as f64 + 0.5 + 2.31e-6;
        let (mut left, mut right) = (0.0_f64, width as f64);
        let shares = sides.map(|(slope, down, a)| (slope, down * (fy - a[1]) - slope * a[0]));
        for (slope, at_zero) in shares {
            if slope > 0.0 {
                left = left.max(-at_zero / slope);
            } else if slope < 0.0 {
                right = right.min(-at_zero / slope);
            } else if at_zero < 0.0 {
                right = -1.0;
            }
        }
        let offset = 0.5 + 1.17e-6;
        let (from, to) = ((left - offset).ceil().max(0.0), (right - offset).floor());
        if to < from {
            continue;
        }
        for x in from as usize..=(to as usize).min(width.saturating_sub(1)) {
            let fx = x as f64 + offset;
            let share = shares.map(|(slope, at_zero)| slope * fx + at_zero);
            let mix = |v: [f64; 3]| share[0] * v[0] + share[1] * v[1] + share[2] * v[2];
            let a = mix(alpha) as f32;
            if a <= 0.0 {
                continue;
            }
            let s = texture.at(mix(uv.map(|c| c[0])), mix(uv.map(|c| c[1])));
            let i = (y * width + x) * 4;
            let Some(d) = out.pixels.get_mut(i..i + 4) else { continue };
            let rest = 1.0 - s[3] * a / 255.0;
            for (d, s) in d.iter_mut().zip(s) {
                *d = (s * a + f32::from(*d) * rest).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}
