use std::sync::Arc;

use kition_slide_color::Rgba;
use kition_slide_geom::Xfrm;
use kition_slide_model::anim::TRANSITIONS;
use kition_slide_model::{Background, Color, Fill, Geom, Shape, ShapeId, SlideFile};

use super::*;
use crate::{Image, RenderOpts, ShapeState, render_slide};

const W: u32 = 160;
const H: u32 = 90;
const OLD: [u8; 4] = [220, 40, 40, 255];
const NEW: [u8; 4] = [30, 60, 200, 255];

fn plain(c: [u8; 4]) -> Image {
    Image { width: W, height: H, pixels: c.repeat((W * H) as usize) }
}

fn stills() -> TransitionStills {
    TransitionStills { old: Some(plain(OLD)), new: plain(NEW), parts: None }
}

/// What a frame shows at a point; a side of a card turned from the light is still its slide.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Is {
    Old,
    New,
    Black,
    White,
    Mix,
}

fn at(img: &Image, x: f64, y: f64) -> Is {
    let p = img.pixel(((x * f64::from(W)) as u32).min(W - 1), ((y * f64::from(H)) as u32).min(H - 1));
    let near = |c: [u8; 4]| (0..3).map(|k| p[k].abs_diff(c[k]) as u32).sum::<u32>() < 40;
    let shaded = |c: [u8; 4]| {
        let dot = |a: [u8; 4], b: [u8; 4]| (0..3).map(|k| f64::from(a[k]) * f64::from(b[k])).sum::<f64>();
        let k = dot(p, c) / dot(c, c);
        (0.3..=1.05).contains(&k) && (0..3).all(|i| (f64::from(p[i]) - k * f64::from(c[i])).abs() < 14.0)
    };
    if near(OLD) || (shaded(OLD) && !near([0; 4])) {
        Is::Old
    } else if near(NEW) || (shaded(NEW) && !near([0; 4])) {
        Is::New
    } else if near([0; 4]) {
        Is::Black
    } else if near([255; 4]) {
        Is::White
    } else {
        Is::Mix
    }
}

#[test]
fn every_transition_starts_on_the_old_slide_ends_on_the_new_and_is_neither_between() {
    let s = stills();
    for (kind, _, _, _, options) in TRANSITIONS {
        for option in if options.is_empty() { &[""][..] } else { options } {
            let (k, o) = picked_transition(kind, option, 7);
            assert_eq!(s.frame(k, o, 0.0).pixels, plain(OLD).pixels, "{kind} {option} at the start");
            assert_eq!(s.frame(k, o, 1.0).pixels, plain(NEW).pixels, "{kind} {option} at the end");
            if matches!(*kind, "none" | "cut") {
                continue;
            }
            let (old, new) = (plain(OLD), plain(NEW));
            let between = (1..20).filter(|n| {
                let frame = s.frame(k, o, f64::from(*n) / 20.0);
                assert_eq!((frame.width, frame.height), (W, H));
                frame.pixels != old.pixels && frame.pixels != new.pixels
            });
            assert!(between.count() >= 6, "{kind} {option} shows nothing between the slides");
        }
    }
}

/// How far two pictures are from each other, of all they could be.
fn off(a: &Image, b: &Image) -> f64 {
    let sum: f64 = a.pixels.iter().zip(&b.pixels).map(|(a, b)| f64::from(a.abs_diff(*b))).sum();
    sum / (a.pixels.len() as f64 * 255.0 * 0.75)
}

/// Near its start and its end a transition is nearly the old or the new slide: what is left to do in the
/// last hundredth of its time is no jump, backwards either.
#[test]
fn a_transition_is_nearly_done_at_its_end() {
    let image = |x: u32, y: u32, of: [u8; 4]| if (x / 20 + y / 15).is_multiple_of(2) { of } else { [255 - of[0], 255 - of[1], 255 - of[2], 255] };
    let checks = |of: [u8; 4]| Image { width: W, height: H, pixels: (0..W * H).flat_map(|i| image(i % W, i / W, of)).collect() };
    let (old, new) = (checks(OLD), checks(NEW));
    let clear = Image { width: W, height: H, pixels: vec![0; (W * H * 4) as usize] };
    let parts = SlideParts { old_back: Some(old.clone()), old_content: Some(clear.clone()), new_back: new.clone(), new_content: clear };
    let mut jumps = Vec::new();
    for (kind, _, _, _, options) in TRANSITIONS.iter().filter(|t| !matches!(t.0, "none" | "cut" | "random")) {
        for option in if options.is_empty() { &[""][..] } else { options } {
            let parts = transition_moves_parts(kind, option).then(|| parts.clone());
            let s = TransitionStills { old: Some(old.clone()), new: new.clone(), parts };
            let (starts, ends) = (off(&s.frame(kind, option, 0.01), &old), off(&s.frame(kind, option, 0.99), &new));
            if starts > 0.06 || ends > 0.06 {
                jumps.push(format!("{kind} {option}: {starts:.3} from the old slide, {ends:.3} from the new"));
            }
            // And between them it shows the slides, not nothing.
            let dark = |n: u32| {
                let frame = s.frame(kind, option, f64::from(n) / 20.0);
                frame.pixels.chunks(4).filter(|p| p[0] < 12 && p[1] < 12 && p[2] < 12).count() as f64 / f64::from(W * H)
            };
            let mean = (1..20).map(dark).sum::<f64>() / 19.0;
            if mean > 0.75 {
                jumps.push(format!("{kind} {option}: {mean:.2} of it is black on the way"));
            }
        }
    }
    assert!(jumps.is_empty(), "{}", jumps.join("\n"));
}

#[test]
fn a_direction_is_where_things_move() {
    let s = stills();
    let probes: &[(&str, &str, f64, f64, f64, Is)] = &[
        ("fade", "smoothly", 0.5, 0.5, 0.5, Is::Mix),
        ("fade", "throughBlack", 0.5, 0.5, 0.5, Is::Black),
        ("cut", "throughBlack", 0.3, 0.5, 0.5, Is::Black),
        ("push", "left", 0.25, 0.97, 0.5, Is::New),
        ("push", "left", 0.25, 0.1, 0.5, Is::Old),
        ("push", "right", 0.25, 0.03, 0.5, Is::New),
        ("push", "up", 0.25, 0.5, 0.97, Is::New),
        ("push", "down", 0.25, 0.5, 0.03, Is::New),
        ("cover", "left", 0.5, 0.75, 0.5, Is::New),
        ("cover", "left", 0.5, 0.25, 0.5, Is::Old),
        ("cover", "downRight", 0.5, 0.05, 0.05, Is::New),
        ("uncover", "left", 0.5, 0.25, 0.5, Is::Old),
        ("uncover", "left", 0.5, 0.75, 0.5, Is::New),
        ("wipe", "right", 0.5, 0.05, 0.5, Is::New),
        ("wipe", "right", 0.5, 0.97, 0.5, Is::Old),
        ("wipe", "up", 0.5, 0.5, 0.97, Is::New),
        ("wipe", "up", 0.5, 0.5, 0.03, Is::Old),
        ("wipe", "upRight", 0.5, 0.03, 0.97, Is::New),
        ("wipe", "upRight", 0.5, 0.97, 0.03, Is::Old),
        ("split", "horizontalOut", 0.5, 0.5, 0.5, Is::New),
        ("split", "horizontalOut", 0.5, 0.5, 0.02, Is::Old),
        ("split", "horizontalIn", 0.5, 0.5, 0.02, Is::New),
        ("split", "verticalOut", 0.5, 0.02, 0.5, Is::Old),
        ("split", "verticalIn", 0.5, 0.02, 0.5, Is::New),
        ("shape", "circle", 0.5, 0.5, 0.5, Is::New),
        ("shape", "circle", 0.5, 0.02, 0.03, Is::Old),
        ("shape", "plus", 0.5, 0.5, 0.05, Is::New),
        ("shape", "in", 0.25, 0.05, 0.05, Is::New),
        ("shape", "out", 0.75, 0.05, 0.05, Is::Old),
        ("flash", "", 0.3, 0.5, 0.5, Is::White),
        ("clock", "clockwise", 0.25, 0.6, 0.15, Is::New),
        ("clock", "counterClockwise", 0.25, 0.4, 0.15, Is::New),
        ("clock", "wedge", 0.5, 0.5, 0.95, Is::Old),
        ("ripple", "center", 0.5, 0.02, 0.03, Is::Old),
        ("ripple", "upRight", 0.4, 0.03, 0.97, Is::New),
        ("comb", "horizontal", 0.5, 0.5, 0.97, Is::New),
        ("glitter", "left", 0.45, 0.03, 0.5, Is::New),
        ("glitter", "right", 0.45, 0.97, 0.5, Is::New),
        ("cube", "left", 0.5, 0.85, 0.5, Is::New),
        ("cube", "left", 0.5, 0.15, 0.5, Is::Old),
        ("cube", "up", 0.5, 0.5, 0.9, Is::New),
        ("box", "left", 0.25, 0.97, 0.5, Is::New),
        ("switch", "right", 0.25, 0.03, 0.5, Is::New),
        ("flip", "left", 0.2, 0.5, 0.5, Is::Old),
        ("flip", "left", 0.8, 0.5, 0.5, Is::New),
        ("doors", "vertical", 0.9, 0.5, 0.5, Is::New),
        ("peelOff", "left", 0.4, 0.98, 0.98, Is::New),
        ("peelOff", "right", 0.4, 0.02, 0.98, Is::New),
        ("pageCurlDouble", "left", 0.5, 0.9, 0.5, Is::New),
        ("pageCurlDouble", "right", 0.5, 0.1, 0.5, Is::New),
        ("airplane", "right", 0.5, 0.2, 0.68, Is::Old),
        ("curtains", "", 0.4, 0.5, 0.5, Is::New),
        ("curtains", "", 0.4, 0.02, 0.5, Is::Old),
    ];
    let wrong: Vec<_> = probes
        .iter()
        .filter_map(|(kind, option, t, x, y, want)| {
            let got = at(&s.frame(kind, option, *t), *x, *y);
            (got != *want).then(|| format!("{kind} {option} at {t}, ({x}, {y}): {got:?}, not {want:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn contents_move_over_backdrops_that_blend() {
    let square = |c: [u8; 4]| {
        let mut img = plain([0; 4]);
        for y in 35..55 {
            for x in 70..90 {
                let i = ((y * W + x) * 4) as usize;
                img.pixels[i..i + 4].copy_from_slice(&c);
            }
        }
        img
    };
    let parts =
        SlideParts { old_back: Some(plain(OLD)), old_content: Some(square([255; 4])), new_back: plain(NEW), new_content: square([255, 220, 0, 255]) };
    let s = TransitionStills { parts: Some(parts), ..stills() };
    assert!(transition_moves_parts("pan", "left") && !transition_moves_parts("reveal", "blackLeft"));
    let middle = s.frame("pan", "left", 0.5);
    let back = middle.pixel(5, 5);
    assert!(back[0] > 60 && back[2] > 60, "the backdrops blend: {back:?}");
    assert_eq!(middle.pixel(80, 45), back, "both squares are on their way");
    let coming = s.frame("pan", "right", 0.6);
    assert!((0..80).any(|x| matches!(coming.pixel(x, 45), [r, g, b, _] if r > 200 && g > 180 && b < 80)), "the new square comes from the left");
}

#[test]
fn the_mesh_is_whole_triangles_of_known_sources() {
    for (kind, _, _, _, options) in TRANSITIONS {
        let mesh = transition_mesh(&transition_layers(kind, options.first().copied().unwrap_or(""), 0.4, 16.0 / 9.0));
        assert!(!mesh.is_empty() && mesh.len().is_multiple_of(18), "{kind}");
        for corner in mesh.as_chunks::<6>().0 {
            assert!(corner.iter().all(|v| v.is_finite()) && (0.0..=1.0).contains(&corner[4]) && (0.0..8.0).contains(&corner[5]), "{kind} {corner:?}");
        }
    }
}

#[test]
fn random_is_another_transition_each_time() {
    let picked: std::collections::HashSet<_> = (0..40).map(|seed| picked_transition("random", "", seed)).collect();
    assert!(picked.len() > 10, "{picked:?}");
    assert!(picked.iter().all(|(kind, _)| !matches!(*kind, "random" | "none" | "cut" | "morph")));
    assert_eq!(picked_transition("push", "up", 3), ("push", "up"));
}

fn form(id: u32, name: &str, geom: &str, x: Xfrm, c: Rgba) -> Shape {
    Shape {
        id: ShapeId(id),
        name: name.into(),
        xfrm: Some(x),
        geom: Geom::preset(geom),
        fill: Some(Fill::solid(Color::from(c))),
        ..Default::default()
    }
}

/// Two slides on white, the second a Morph away from the first.
fn deck(a: Vec<Shape>, b: Vec<Shape>) -> SlideFile {
    let mut p = SlideFile::default();
    let mut first = (*p.slides[0]).clone();
    first.background = Some(Background::Fill { fill: Fill::solid(Color::from(Rgba::WHITE)) });
    first.shapes = a;
    let second = kition_slide_model::Slide { shapes: b, ..first.clone() };
    p.slides = vec![Arc::new(first), Arc::new(second)];
    p
}

#[test]
fn morph_moves_what_both_slides_have() {
    let (red, blue) = (Rgba::rgb(220, 0, 0), Rgba::rgb(0, 0, 220));
    let (from, to) = (Xfrm::new(60.0, 60.0, 120.0, 120.0), Xfrm::new(660.0, 300.0, 240.0, 120.0));
    let p = deck(
        vec![form(1, "Ball", "ellipse", from, red), form(2, "Gone", "rect", Xfrm::new(400.0, 20.0, 60.0, 60.0), red)],
        vec![form(9, "Ball", "ellipse", to, blue), form(3, "Come", "star5", Xfrm::new(100.0, 400.0, 80.0, 80.0), blue)],
    );
    assert_eq!(morph_pairs(&p.slides[0], &p.slides[1]), [(ShapeId(1), ShapeId(9))]);
    let o = RenderOpts { scale: 0.5, ..Default::default() };
    let same = |_: ShapeId| ShapeState::default();
    let frame = |t: f64| render_morph(&p, (0, &same), (1, &same), t, &o);
    assert_eq!(frame(0.0).pixels, render_slide(&p, 0, &o).pixels);
    assert_eq!(frame(1.0).pixels, render_slide(&p, 1, &o).pixels);
    // Halfway the ball is halfway, in a colour between the two; the others are half there.
    let middle = frame(0.5);
    let px = |x: f64, y: f64| middle.pixel((x * 0.5) as u32, (y * 0.5) as u32);
    let ball = px(450.0, 240.0);
    assert!((80..140).contains(&ball[0]) && (80..140).contains(&ball[2]) && ball[1] < 10, "{ball:?}");
    assert!((100..160).contains(&px(430.0, 50.0)[1]) && (100..160).contains(&px(140.0, 440.0)[1]), "{:?} {:?}", px(430.0, 50.0), px(140.0, 440.0));
    // A shape the new slide brings in with an entrance is not there yet.
    let hidden = |id: ShapeId| ShapeState { visible: id != ShapeId(3), ..Default::default() };
    let without = render_morph(&p, (0, &same), (1, &hidden), 0.5, &o);
    assert_eq!(without.pixel(70, 220), [255, 255, 255, 255]);
}

#[test]
fn morph_pairs_names_that_ask_for_it_first_and_uses_no_shape_twice() {
    let x = Xfrm::new(10.0, 10.0, 50.0, 50.0);
    let p = deck(
        vec![form(1, "Rectangle 1", "rect", x, Rgba::BLACK), form(2, "!!Hero", "rect", x, Rgba::BLACK), form(3, "A", "star5", x, Rgba::BLACK)],
        vec![form(4, "!!Hero", "ellipse", x, Rgba::BLACK), form(5, "Rectangle 1", "rect", x, Rgba::BLACK), form(6, "B", "star5", x, Rgba::BLACK)],
    );
    assert_eq!(morph_pairs(&p.slides[0], &p.slides[1]), [(ShapeId(2), ShapeId(4)), (ShapeId(1), ShapeId(5)), (ShapeId(3), ShapeId(6))]);
}
