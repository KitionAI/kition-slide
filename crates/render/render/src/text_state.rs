//! Text while an animation plays on parts of it: each paragraph, word or letter drawn with its own
//! state ([`ParaState`]), as a text of its own.

use std::collections::BTreeMap;

use kition_slide_model::resolve::Ctx;
use kition_slide_text::{Deco, GlyphRun, TextLayout};
use kurbo::{Affine, Rect};
use vello_cpu::{RenderContext, peniko};

use crate::{ParaState, ShapeState, draw_part_at, text_transform};

/// Whether the text of a shape in this state is drawn here, part by part.
pub(crate) fn plays(st: &ShapeState) -> bool {
    st.units.is_some() || !st.text.is_simple() || st.paras.iter().any(|(_, p)| !p.is_simple())
}

/// One paragraph, word or letter: what it draws (the text's lines are the text's, not its own), and its box.
struct Part {
    state: ParaState,
    text: TextLayout,
    bounds: Option<Rect>,
}

impl Part {
    fn grow(&mut self, by: Rect) {
        self.bounds = Some(self.bounds.map_or(by, |b| b.union(by)));
    }
}

pub(crate) fn draw(ctx: &mut RenderContext, rctx: &Ctx, l: &TextLayout, tr: Rect, m: Affine, st: &ShapeState) {
    let m = text_transform(m, tr, l.rotation);
    for ((para, _), mut part) in parts(rctx, l, st) {
        let state = part.state;
        if !state.visible || state.opacity <= 0.001 {
            continue;
        }
        let Some(bounds) = part.bounds.filter(|b| b.is_finite()) else { continue };
        if state.underline > 0.0 {
            part.text.decos.extend(underline(l, para, bounds, state.underline, &part.text.runs));
        }
        let middle = bounds.center().to_vec2();
        let at = m
            * Affine::translate(state.offset + middle)
            * Affine::rotate(state.rotate.to_radians())
            * Affine::scale_non_uniform(state.scale.0, state.scale.1)
            * Affine::translate(-middle);
        if let Some(reveal) = state.reveal {
            let mut path = reveal.path(bounds.width(), bounds.height());
            path.apply_affine(Affine::translate(bounds.origin().to_vec2()));
            ctx.set_transform(at);
            ctx.set_fill_rule(peniko::Fill::EvenOdd);
            ctx.push_clip_layer(&path);
            ctx.set_fill_rule(peniko::Fill::NonZero);
        }
        let look = ParaState { opacity: state.opacity.min(1.0), ..Default::default() };
        // Fills that go over several runs of a line look its lines up.
        draw_part_at(ctx, Some(rctx), &part.text, &l.lines, at, &[(para, look)]);
        if state.reveal.is_some() {
            ctx.pop_layer();
        }
    }
}

/// The parts of `l` in the state `st`, by paragraph, then unit; what belongs to a paragraph as a whole
/// (its bullet, a highlight) goes with its first unit.
fn parts(rctx: &Ctx, l: &TextLayout, st: &ShapeState) -> BTreeMap<(usize, usize), Part> {
    let paragraph = |i: usize| st.text.and(st.paras.iter().find(|(p, _)| *p == i).map(|(_, s)| *s).unwrap_or_default());
    let mut parts: BTreeMap<(usize, usize), Part> = BTreeMap::new();
    let of = |para: usize, at: usize| match &st.units {
        Some(units) => {
            let unit = units.unit(para, at);
            (unit, paragraph(para).and(units.state(unit)))
        }
        None => (0, paragraph(para)),
    };
    let part = |parts: &mut BTreeMap<(usize, usize), Part>, para: usize, at: usize, bounds: Rect, run: Option<GlyphRun>, deco: Option<Deco>| {
        let (unit, state) = of(para, at);
        let part = parts.entry((para, unit)).or_insert_with(|| Part { state, text: TextLayout::default(), bounds: None });
        part.grow(bounds);
        part.text.runs.extend(run);
        part.text.decos.extend(deco);
    };
    let height = |para: usize, baseline: f64, size: f64| {
        let line = l.lines.iter().find(|line| line.para == para && line.top <= baseline && baseline <= line.bottom + 0.01);
        line.map_or((baseline - size, baseline + size * 0.25), |line| (line.top, line.bottom))
    };
    for deco in l.decos.iter().filter(|d| d.behind) {
        part(&mut parts, deco.para, 0, deco.rect, None, Some(deco.clone()));
    }
    for run in &l.runs {
        let mut from = 0;
        while from < run.glyphs.len() {
            let at = |i: usize| run.cells.get(i).map_or(0, |cell| cell.0);
            let unit = of(run.para, at(from)).0;
            let to = (from + 1..run.glyphs.len()).find(|i| of(run.para, at(*i)).0 != unit).unwrap_or(run.glyphs.len());
            let glyphs = run.glyphs[from..to].to_vec();
            let state = of(run.para, at(from)).1;
            // From the first glyph's place to the next glyph's, or its own size where none follows.
            let xs = glyphs.iter().map(|g| g.1);
            let (left, last) = (xs.clone().fold(f64::INFINITY, f64::min), xs.fold(f64::NEG_INFINITY, f64::max));
            let next = run.glyphs.get(to).map(|g| g.1).filter(|x| *x > last).unwrap_or(last + run.size * 0.6);
            let baseline = glyphs.first().map_or(0.0, |g| g.2);
            let (top, bottom) = height(run.para, baseline, run.size);
            let bounds = if run.upright {
                Rect::new(left - run.size, baseline - run.size, last + run.size, baseline + run.size)
            } else {
                Rect::new(left, top, next, bottom)
            };
            let chars = if to - from == run.glyphs.len() { run.chars } else { (at(from), at(to - 1) + 1) };
            let cells = run.cells.get(from..to).unwrap_or_default().to_vec();
            let mut piece = GlyphRun { glyphs, cells, chars, ..run.clone() };
            piece.fake_bold |= state.bold;
            if let Some(change) = state.font {
                piece.color = change.of(piece.color);
                piece.outline = piece.outline.map(|(c, w)| (change.of(c), w));
                if let Some(g) = &mut piece.gradient {
                    for stop in &mut g.stops {
                        stop.color = change.of(crate::text_gradient::stop_color(&stop.color, piece.color)).into();
                    }
                }
                if piece.fill.is_some() {
                    piece.fill = change.fill(rctx, piece.fill.take(), None);
                    if let Some(kition_slide_model::style::Fill::Solid(_)) = piece.fill {
                        piece.fill = None;
                    }
                }
            }
            part(&mut parts, run.para, at(from), bounds, Some(piece), None);
            from = to;
        }
    }
    for deco in l.decos.iter().filter(|d| !d.behind) {
        let mut deco = deco.clone();
        if let Some(change) = paragraph(deco.para).font {
            deco.color = change.of(deco.color);
        }
        part(&mut parts, deco.para, 0, deco.rect, None, Some(deco));
    }
    parts
}

/// The lines under paragraph `para` within `bounds`, `by` (0..1) of their length.
fn underline(l: &TextLayout, para: usize, bounds: Rect, by: f64, runs: &[GlyphRun]) -> Vec<Deco> {
    let Some(run) = runs.iter().find(|run| run.para == para && !run.cells.is_empty()) else { return Vec::new() };
    let lines: Vec<(f64, f64, f64)> = l
        .lines
        .iter()
        .filter(|line| line.para == para && line.extent.1 > line.extent.0)
        .map(|line| (line.extent.0.max(bounds.x0), line.extent.1.min(bounds.x1), line.baseline))
        .filter(|(x0, x1, y)| x1 > x0 && *y >= bounds.y0 && *y <= bounds.y1 + 0.01)
        .collect();
    let mut left = by.clamp(0.0, 1.0) * lines.iter().map(|(x0, x1, _)| x1 - x0).sum::<f64>();
    let mut out = Vec::new();
    for (x0, x1, y) in lines {
        let length = left.min(x1 - x0);
        if length <= 0.0 {
            break;
        }
        let under = Rect::new(x0, y + run.size * 0.1, x0 + length, y + run.size * 0.16);
        out.push(Deco { rect: under, color: run.color, behind: false, para });
        left -= length;
    }
    out
}

#[cfg(test)]
mod tests {
    use kition_slide_color::Rgba;
    use kition_slide_model::style::{Color, Fill, Gradient, GradientStop};
    use kition_slide_model::text::TextBody;
    use kition_slide_model::{Shape, ShapeId, SlideFile, Xfrm};

    use super::*;
    use crate::{Image, Recolor, RenderOpts, Units, render_slide};

    /// The slide with one text box, drawn in `state`.
    fn drawn(state: &ShapeState) -> Image {
        let mut p = SlideFile::default();
        let slide = std::sync::Arc::make_mut(&mut p.slides[0]);
        slide.shapes = vec![Shape {
            id: ShapeId(5),
            xfrm: Some(Xfrm::new(100.0, 100.0, 600.0, 200.0)),
            text: Some(TextBody::plain("one two\nthree four")),
            ..Default::default()
        }];
        let of = |id: ShapeId| if id == ShapeId(5) { state.clone() } else { ShapeState::default() };
        render_slide(&p, 0, &RenderOpts { state: Some(&of), ..Default::default() })
    }

    /// How dark the picture is, in all.
    fn ink(image: &Image) -> u64 {
        image.pixels.chunks(4).map(|p| 765 - u64::from(p[0]) - u64::from(p[1]) - u64::from(p[2])).sum()
    }

    #[test]
    fn text_drawn_part_by_part_is_the_text() {
        // A state that says nothing but is no simple one.
        let whole = ShapeState { text: ParaState { scale: (1.0 + 1e-12, 1.0), ..Default::default() }, ..Default::default() };
        assert!(plays(&whole));
        let (a, b) = (drawn(&ShapeState::default()), drawn(&whole));
        assert!(ink(&a) > 10_000, "the text is drawn");
        let apart = a.pixels.iter().zip(&b.pixels).filter(|(x, y)| x.abs_diff(**y) > 2).count();
        assert_eq!(apart, 0);
        // And in words.
        let of = std::sync::Arc::new(vec![vec![0, 0, 0, 0, 1, 1, 1], vec![2, 2, 2, 2, 2, 2, 3, 3, 3, 3]]);
        let words = |states: [bool; 4]| {
            let states = states.map(|visible| ParaState { visible, ..Default::default() }).to_vec();
            drawn(&ShapeState { units: Some(Units { of: of.clone(), states }), ..Default::default() })
        };
        let all = words([true; 4]);
        assert!(a.pixels.iter().zip(&all.pixels).filter(|(x, y)| x.abs_diff(**y) > 2).count() == 0, "all its words are the text");
        let inks: Vec<u64> = (0..=4).map(|n| ink(&words([n > 0, n > 1, n > 2, n > 3]))).collect();
        assert!(inks[0] == 0 && inks.windows(2).all(|w| w[1] > w[0]), "each word adds itself: {inks:?}");
    }

    /// What a letter keeps does not grow with the text: the text's lines are not copied for each of them.
    #[test]
    fn letters_share_their_lines() {
        let p = SlideFile::default();
        let rctx = Ctx::for_slide(&p, &p.slides[0]).expect("a slide");
        // A fill that goes over a line's runs looks the line up.
        let stop = |pos, color| GradientStop { pos, color: Color::from(color) };
        let red_to_blue = Gradient::linear(vec![stop(0.0, Rgba::rgb(220, 0, 0)), stop(1.0, Rgba::rgb(0, 0, 220))], 0.0);
        let mut body = TextBody::plain(&"word ".repeat(200));
        for run in body.paragraphs.iter_mut().flat_map(|p| &mut p.runs) {
            run.props.fill = Some(Fill::Gradient(red_to_blue.clone()));
        }
        let shape = Shape { text: Some(body.clone()), ..Default::default() };
        let rect = Rect::new(0.0, 0.0, 880.0, 500.0);
        let opts = kition_slide_text::Opts { rect, fields: &kition_slide_text::NoFields, prompt_color: None, no_shrink: false, empty_bullets: false };
        let layout = kition_slide_text::layout(&rctx, &shape, &body, &opts);
        assert!(layout.lines.len() > 3 && layout.runs.iter().all(|run| run.gradient.is_some()), "{} lines", layout.lines.len());
        let count: u32 = 1000;
        let units = Units { of: std::sync::Arc::new(vec![(0..count).collect()]), states: vec![ParaState::default(); count as usize] };
        let parts = parts(&rctx, &layout, &ShapeState { units: Some(units), ..Default::default() });
        assert!(parts.len() > 700, "{} letters", parts.len());
        assert!(parts.values().all(|part| part.text.lines.is_empty() && part.text.runs.len() < 3));
    }

    #[test]
    fn a_texts_colour_weight_and_underline_change() {
        let plain = drawn(&ShapeState::default());
        let with = |text: ParaState| drawn(&ShapeState { text, ..Default::default() });
        assert!(ink(&with(ParaState { bold: true, ..Default::default() })) > ink(&plain), "bold is heavier");
        let half = ink(&with(ParaState { underline: 0.5, ..Default::default() }));
        let all = ink(&with(ParaState { underline: 1.0, ..Default::default() }));
        assert!(ink(&plain) < half && half < all, "the line grows under the text");
        let red = with(ParaState { font: Some(Recolor::To(Rgba::rgb(220, 0, 0), 1.0)), ..Default::default() });
        assert!(red.pixels.chunks(4).any(|p| p[0] > 200 && p[1] < 30 && p[2] < 30), "the letters are red");
    }
}
