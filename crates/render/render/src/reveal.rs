//! What shows of a shape (or a paragraph) while an entrance uncovers it or an exit covers it: bars,
//! blinds, a checkerboard, a circle, a wheel's sectors… over its box.

use kurbo::{BezPath, Point, Rect, Shape as _};

/// How far past the box (points) what lies at its edge shows: an outline, a shadow and text that runs
/// over are not cut at the box while the shape is uncovered.
const PAST: f64 = 2000.0;

/// The way a box is uncovered, by the effect and its option.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Uncover {
    /// From one side (`left`, `top`, `right`, `bottom`) to the other.
    Wipe(Side),
    /// Two edges moving across: from the box's edges to its middle (`inward`), or from the middle out.
    /// `vertical`: the edges are upright.
    Split {
        vertical: bool,
        inward: bool,
    },
    /// A figure growing from the middle, or (`inward`) all but one that shrinks to the middle.
    Figure {
        figure: Figure,
        inward: bool,
    },
    Blinds {
        vertical: bool,
    },
    /// Squares filled `down`ward or across, every other row (column) half a square on.
    Checkerboard {
        down: bool,
    },
    /// Stairs that go towards a corner.
    Strips {
        left: bool,
        up: bool,
    },
    /// Thin bars here and there.
    Bars {
        vertical: bool,
    },
    /// Small squares here and there.
    Dissolve,
    /// Sectors that turn clockwise, as many as spokes.
    Wheel(u32),
    /// Two sectors that open from the top down either side.
    Wedge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Figure {
    Circle,
    Box,
    Diamond,
    Plus,
}

/// A box being uncovered, or covered again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    pub how: Uncover,
    /// How far the uncovering went (0 to 1).
    pub done: f64,
    /// What it uncovers is what goes: an exit.
    pub leaving: bool,
}

impl Uncover {
    /// The way entrance `effect` uncovers a box with `option` and `spokes`; `None` for an effect that
    /// moves, scales or fades.
    pub fn of(effect: &str, option: &str, spokes: Option<u32>) -> Option<Uncover> {
        let figure = |figure| Uncover::Figure { figure, inward: !option.to_ascii_lowercase().ends_with("out") };
        Some(match effect {
            "wipe" => Uncover::Wipe(Side::of(option)),
            "split" => Uncover::Split { vertical: option.starts_with("vertical"), inward: !option.ends_with("Out") },
            "blinds" => Uncover::Blinds { vertical: option == "vertical" },
            "checkerboard" => Uncover::Checkerboard { down: option == "down" },
            "strips" => Uncover::Strips { left: option.ends_with("Left") || option.is_empty(), up: option.starts_with("up") || option.is_empty() },
            "randomBars" => Uncover::Bars { vertical: option == "vertical" },
            "dissolve" => Uncover::Dissolve,
            "wheel" => Uncover::Wheel(spokes.unwrap_or(1).clamp(1, 16)),
            "wedge" => Uncover::Wedge,
            "circle" => figure(Figure::Circle),
            "box" => figure(Figure::Box),
            "diamond" => figure(Figure::Diamond),
            "plus" => figure(Figure::Plus),
            "shape" if option.starts_with("box") => figure(Figure::Box),
            "shape" if option.starts_with("diamond") => figure(Figure::Diamond),
            "shape" if option.starts_with("plus") => figure(Figure::Plus),
            "shape" => figure(Figure::Circle),
            _ => return None,
        })
    }
}

impl Side {
    /// The side `option` names, `bottom` where it names none.
    pub fn of(option: &str) -> Side {
        match option {
            "left" => Side::Left,
            "top" => Side::Top,
            "right" => Side::Right,
            _ => Side::Bottom,
        }
    }
}

/// A number in 0..1 for cell (`x`, `y`), the same every time.
fn chance(x: usize, y: usize) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_add(1).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 10_007) as f64 / 10_007.0
}

/// How many pieces about `size` points long fit `length`, from `least` to `most`.
fn pieces(length: f64, size: f64, least: usize, most: usize) -> usize {
    ((length / size).round().max(0.0) as usize).clamp(least, most)
}

impl Reveal {
    /// The rectangle that shows, as parts of the box (left, top, right, bottom, 0 to 1), where one does.
    pub fn rect(&self) -> Option<[f64; 4]> {
        let e = self.done.clamp(0.0, 1.0);
        let rest = 1.0 - e;
        match (self.how, self.leaving) {
            (Uncover::Wipe(Side::Left), false) => Some([0.0, 0.0, e, 1.0]),
            (Uncover::Wipe(Side::Right), false) => Some([rest, 0.0, 1.0, 1.0]),
            (Uncover::Wipe(Side::Top), false) => Some([0.0, 0.0, 1.0, e]),
            (Uncover::Wipe(Side::Bottom), false) => Some([0.0, rest, 1.0, 1.0]),
            (Uncover::Wipe(Side::Left), true) => Some([e, 0.0, 1.0, 1.0]),
            (Uncover::Wipe(Side::Right), true) => Some([0.0, 0.0, rest, 1.0]),
            (Uncover::Wipe(Side::Top), true) => Some([0.0, e, 1.0, 1.0]),
            (Uncover::Wipe(Side::Bottom), true) => Some([0.0, 0.0, 1.0, rest]),
            (Uncover::Split { vertical, inward }, leaving) if inward == leaving => {
                let half = if leaving { rest } else { e } / 2.0;
                Some(if vertical { [0.5 - half, 0.0, 0.5 + half, 1.0] } else { [0.0, 0.5 - half, 1.0, 0.5 + half] })
            }
            _ => None,
        }
    }

    /// What shows of a `w` by `h` box, its pieces filled by the even-odd rule.
    pub fn path(&self, w: f64, h: f64) -> BezPath {
        let e = self.done.clamp(0.0, 1.0);
        if let Some(part) = self.rect() {
            return past_edges(part, w, h).to_path(0.1);
        }
        // What lies past the box comes with the first of it, and goes with the last.
        if e <= 0.0 || e >= 1.0 {
            let all = (e > 0.0) != self.leaving;
            return if all { past_edges([0.0, 0.0, 1.0, 1.0], w, h).to_path(0.1) } else { BezPath::new() };
        }
        // Everything, less the pieces below where they are what goes.
        let mut out = BezPath::new();
        let all = |out: &mut BezPath| out.extend(Rect::new(-PAST, -PAST, w + PAST, h + PAST).path_elements(0.1));
        let mut less = self.leaving;
        let part = |out: &mut BezPath, x0: f64, y0: f64, x1: f64, y1: f64| {
            if x1 > x0 && y1 > y0 {
                out.extend(past_edges([x0, y0, x1, y1], w, h).path_elements(0.1));
            }
        };
        match self.how {
            Uncover::Wipe(_) => {}
            Uncover::Split { vertical, .. } => {
                // The edges' halves, going to or from the middle: the middle's rectangle taken away.
                less = true;
                let half = if self.leaving { e } else { 1.0 - e } / 2.0;
                let middle = if vertical { [0.5 - half, 0.0, 0.5 + half, 1.0] } else { [0.0, 0.5 - half, 1.0, 0.5 + half] };
                part(&mut out, middle[0], middle[1], middle[2], middle[3]);
            }
            Uncover::Figure { figure, inward } => {
                less = inward != self.leaving;
                let size = if inward { 1.0 - e } else { e };
                out = figure.path(size, w, h);
            }
            Uncover::Blinds { vertical } => {
                let n = pieces(if vertical { w } else { h }, 60.0, 4, 10);
                for i in 0..n {
                    let (a, b) = (i as f64 / n as f64, (i as f64 + e) / n as f64);
                    if vertical { part(&mut out, a, 0.0, b, 1.0) } else { part(&mut out, 0.0, a, 1.0, b) }
                }
            }
            Uncover::Checkerboard { down } => {
                // Rows of squares filled across, every other row half a square on; or columns, down.
                let (along, across) = if down { (h, w) } else { (w, h) };
                let (n, rows) = (pieces(along, 80.0, 3, 8), pieces(across, 40.0, 4, 16));
                for row in 0..rows {
                    let (y0, y1) = (row as f64 / rows as f64, (row + 1) as f64 / rows as f64);
                    let shift = if row % 2 == 1 { 0.5 } else { 0.0 };
                    for i in 0..=n {
                        let from = (i as f64 - shift) / n as f64;
                        let to = (from + e / n as f64).min(1.0);
                        let from = from.max(0.0);
                        if down { part(&mut out, y0, from, y1, to) } else { part(&mut out, from, y0, to, y1) }
                    }
                }
            }
            Uncover::Strips { left, up } => {
                let n = pieces(h, 20.0, 6, 32);
                for i in 0..n {
                    // The row the stairs reach last is one box width behind the first.
                    let turn = if up { n - 1 - i } else { i } as f64 / n as f64;
                    let reach = ((2.0 * e - turn).clamp(0.0, 1.0) * n as f64).ceil() / n as f64;
                    let (y0, y1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
                    if left { part(&mut out, 1.0 - reach, y0, 1.0, y1) } else { part(&mut out, 0.0, y0, reach, y1) }
                }
            }
            Uncover::Bars { vertical } => {
                let n = pieces(if vertical { w } else { h }, 4.0, 24, 160);
                for i in (0..n).filter(|&i| chance(i, 7) < e) {
                    let (a, b) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
                    if vertical { part(&mut out, a, 0.0, b, 1.0) } else { part(&mut out, 0.0, a, 1.0, b) }
                }
            }
            Uncover::Dissolve => {
                let (columns, rows) = (pieces(w, 8.0, 8, 96), pieces(h, 8.0, 6, 72));
                for y in 0..rows {
                    let (y0, y1) = (y as f64 / rows as f64, (y + 1) as f64 / rows as f64);
                    let mut from = None;
                    // Neighbours that show are one rectangle.
                    for x in 0..=columns {
                        let shows = x < columns && chance(x, y) < e;
                        match (from, shows) {
                            (None, true) => from = Some(x),
                            (Some(a), false) => {
                                part(&mut out, a as f64 / columns as f64, y0, x as f64 / columns as f64, y1);
                                from = None;
                            }
                            _ => {}
                        }
                    }
                }
            }
            Uncover::Wheel(spokes) => {
                let each = 1.0 / f64::from(spokes);
                for i in 0..spokes {
                    let from = f64::from(i) * each;
                    sector(&mut out, from, from + e * each, w, h);
                }
            }
            Uncover::Wedge => sector(&mut out, -e / 2.0, e / 2.0, w, h),
        }
        if less {
            all(&mut out);
        }
        out
    }
}

/// `part` of a `w` by `h` box, what lies at the box's edge going on past it. Nothing of the box is
/// nothing past it either.
fn past_edges([l, t, r, b]: [f64; 4], w: f64, h: f64) -> Rect {
    const AT: f64 = 1e-9;
    if r - l <= AT || b - t <= AT {
        return Rect::ZERO;
    }
    let from = |v: f64, size: f64| if v <= AT { -PAST } else { v * size };
    let to = |v: f64, size: f64| if v >= 1.0 - AT { size + PAST } else { v * size };
    Rect::new(from(l, w), from(t, h), to(r, w), to(b, h))
}

/// The rectangle `part` (left, top, right, bottom, 0 to 1) of a `w` by `h` box as a clip.
pub(crate) fn clip_path(part: [f64; 4], w: f64, h: f64) -> BezPath {
    past_edges(part, w, h).to_path(0.1)
}

/// Adds the sector from turn `from` to `to` (1 is a whole turn, clockwise from the top) around the box's
/// middle, past its edges.
fn sector(out: &mut BezPath, from: f64, to: f64, w: f64, h: f64) {
    let angle = (to - from).clamp(0.0, 1.0);
    if angle <= 0.0 {
        return;
    }
    let (middle, radius) = (Point::new(w / 2.0, h / 2.0), w.hypot(h) / 2.0 + PAST);
    let steps = ((angle * 48.0).ceil() as usize).max(1);
    out.move_to(middle);
    for i in 0..=steps {
        let turn = (from + angle * i as f64 / steps as f64) * std::f64::consts::TAU;
        out.line_to(Point::new(middle.x + radius * turn.sin(), middle.y - radius * turn.cos()));
    }
    out.close_path();
}

impl Figure {
    /// The figure around the middle of a `w` by `h` box; at `size` 1 it covers the box.
    fn path(self, size: f64, w: f64, h: f64) -> BezPath {
        let mut out = BezPath::new();
        if size <= 0.0 {
            return out;
        }
        let (cx, cy) = (w / 2.0, h / 2.0);
        let (rx, ry) = (cx * size, cy * size);
        match self {
            Figure::Circle => {
                let k = std::f64::consts::SQRT_2;
                out = kurbo::Ellipse::new((cx, cy), (rx * k, ry * k), 0.0).to_path(0.1);
            }
            Figure::Box => out = Rect::new(cx - rx, cy - ry, cx + rx, cy + ry).to_path(0.1),
            Figure::Diamond => {
                for (i, (x, y)) in [(0.0, -2.0), (2.0, 0.0), (0.0, 2.0), (-2.0, 0.0)].into_iter().enumerate() {
                    let at = Point::new(cx + x * rx, cy + y * ry);
                    if i == 0 { out.move_to(at) } else { out.line_to(at) }
                }
                out.close_path();
            }
            Figure::Plus => {
                let corners =
                    [(-rx, -h), (rx, -h), (rx, -ry), (w, -ry), (w, ry), (rx, ry), (rx, h), (-rx, h), (-rx, ry), (-w, ry), (-w, -ry), (-rx, -ry)];
                for (i, (x, y)) in corners.into_iter().enumerate() {
                    let at = Point::new(cx + x, cy + y);
                    if i == 0 { out.move_to(at) } else { out.line_to(at) }
                }
                out.close_path();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: &[(&str, &str)] = &[
        ("wipe", "left"),
        ("wipe", "top"),
        ("wipe", "right"),
        ("wipe", "bottom"),
        ("split", "horizontalIn"),
        ("split", "horizontalOut"),
        ("split", "verticalIn"),
        ("split", "verticalOut"),
        ("blinds", "horizontal"),
        ("blinds", "vertical"),
        ("checkerboard", "across"),
        ("checkerboard", "down"),
        ("strips", "upLeft"),
        ("strips", "downRight"),
        ("randomBars", "horizontal"),
        ("randomBars", "vertical"),
        ("dissolve", ""),
        ("wheel", ""),
        ("wedge", ""),
        ("circle", "in"),
        ("circle", "out"),
        ("box", "in"),
        ("box", "out"),
        ("diamond", "in"),
        ("diamond", "out"),
        ("plus", "in"),
        ("plus", "out"),
        ("shape", "circleOut"),
    ];

    /// How much of a 100 by 60 box shows, at the middles of a 50 by 30 grid, by the even-odd rule.
    fn shown(reveal: Reveal) -> (f64, Vec<bool>) {
        let path = reveal.path(100.0, 60.0);
        let at: Vec<bool> =
            (0..1500).map(|i| path.winding(Point::new(f64::from(i % 50) * 2.0 + 1.03, f64::from(i / 50) * 2.0 + 1.07)) % 2 != 0).collect();
        (at.iter().filter(|v| **v).count() as f64 / 1500.0, at)
    }

    #[test]
    fn a_box_is_uncovered_from_nothing_to_all_and_an_exit_covers_it_the_same_way() {
        for (effect, option) in EVERY {
            let how = Uncover::of(effect, option, None).unwrap();
            let mut before = -1.0;
            for step in 0..=10 {
                let done = f64::from(step) / 10.0;
                let (part, at) = shown(Reveal { how, done, leaving: false });
                assert!(part >= before - 1e-9, "{effect} {option} at {done}: {part} after {before}");
                let (left, still) = shown(Reveal { how, done, leaving: true });
                assert!((part + left - 1.0).abs() < 0.02, "{effect} {option} at {done}: {part} came, {left} is left");
                assert!(at.iter().zip(&still).filter(|(a, b)| a == b).count() < 30, "{effect} {option}: what came is what goes");
                before = part;
            }
            assert!(shown(Reveal { how, done: 0.0, leaving: false }).0 < 0.02, "{effect} {option} starts with nothing");
            assert!(shown(Reveal { how, done: 1.0, leaving: false }).0 > 0.98, "{effect} {option} ends with all");
            let half = shown(Reveal { how, done: 0.5, leaving: false }).0;
            assert!((0.15..=0.85).contains(&half), "{effect} {option} half way: {half}");
        }
    }

    /// An outline, a shadow or text past the box is there with the box, not before it nor after it.
    #[test]
    fn what_lies_past_the_box_comes_and_goes_with_it() {
        let past = [(-3.0, 30.0), (103.0, 30.0), (50.0, -3.0), (50.0, 63.0), (-3.0, -3.0), (103.0, 63.0)];
        for (effect, option) in EVERY {
            let how = Uncover::of(effect, option, None).unwrap();
            for (done, leaving) in [(0.0, false), (1.0, false), (0.0, true), (1.0, true)] {
                let path = Reveal { how, done, leaving }.path(100.0, 60.0);
                let shows = (done > 0.0) != leaving;
                for (x, y) in past {
                    assert_eq!(path.winding(Point::new(x, y)) % 2 != 0, shows, "{effect} {option} at {done}, leaving {leaving}: ({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn no_two_effects_uncover_a_box_alike() {
        let half: Vec<_> = EVERY[..EVERY.len() - 1]
            .iter()
            .map(|(effect, option)| (effect, option, shown(Reveal { how: Uncover::of(effect, option, None).unwrap(), done: 0.4, leaving: false }).1))
            .collect();
        for (i, a) in half.iter().enumerate() {
            for b in &half[i + 1..] {
                let apart = a.2.iter().zip(&b.2).filter(|(x, y)| x != y).count();
                assert!(apart > 60, "{} {} looks like {} {}: {apart}", a.0, a.1, b.0, b.1);
            }
        }
        let wheel = |spokes| shown(Reveal { how: Uncover::of("wheel", "", Some(spokes)).unwrap(), done: 0.4, leaving: false }).1;
        assert_ne!(wheel(1), wheel(4));
    }

    #[test]
    fn a_figure_comes_from_the_edges_in_or_from_the_middle_out() {
        let at = |option: &str, x: f64, y: f64| {
            let how = Uncover::of("circle", option, None).unwrap();
            Reveal { how, done: 0.3, leaving: false }.path(100.0, 60.0).winding(Point::new(x, y)) % 2 != 0
        };
        assert!(at("out", 50.0, 30.0) && !at("out", 3.0, 3.0));
        assert!(!at("in", 50.0, 30.0) && at("in", 3.0, 3.0));
    }
}
