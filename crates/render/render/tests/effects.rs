//! Every animation effect, with each of its options, played on a shape: half way it differs from what
//! was there before and from what is left after, and no two options look the same.

use kition_slide_color::Rgba;
use kition_slide_model::anim::{ANIMATIONS, AnimClass, AnimStart, Animation, TextBuild, has_spokes};
use kition_slide_model::style::{Color, Fill, Line};
use kition_slide_model::text::TextBody;
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile, Xfrm};
use kition_slide_render::{CueKind, Image, Moment, Playback, RenderOpts, render_slide_played};

/// A slide with one shape, a blue block with a green outline and two lines of text.
fn deck(animation: Animation) -> SlideFile {
    let shape = Shape {
        id: ShapeId(1),
        xfrm: Some(Xfrm::new(330.0, 160.0, 300.0, 200.0)),
        fill: Some(Fill::solid(Color::from(Rgba::rgb(40, 90, 200)))),
        line: Some(Line::solid(Color::from(Rgba::rgb(30, 160, 60)), 6.0)),
        text: Some(TextBody::plain("First line of it\nand the second")),
        ..Default::default()
    };
    with(shape, animation)
}

fn with(shape: Shape, animation: Animation) -> SlideFile {
    let mut p = SlideFile::default();
    let s = std::sync::Arc::make_mut(&mut p.slides[0]);
    s.shapes = vec![shape];
    s.animations = vec![animation];
    p
}

fn anim(class: AnimClass, effect: &str, option: &str) -> Animation {
    Animation {
        shape: ShapeId(1),
        class,
        effect: effect.into(),
        option: option.into(),
        start: AnimStart::OnClick,
        duration_ms: 1000,
        ..Default::default()
    }
}

/// The slide before the click, `at` ms after it, and once it was played.
fn drawn(p: &SlideFile, at: f64) -> [Image; 3] {
    let playback = Playback::new(p, 0);
    let opts = RenderOpts { scale: 0.25, ..Default::default() };
    let draw = |moment: Moment| render_slide_played(p, 0, &playback, &moment, &opts);
    [draw(Moment { done: &[0], playing: None }), draw(Moment { done: &[0], playing: Some((1, at)) }), draw(Moment { done: &[0, 1], playing: None })]
}

/// How many pixels of the two differ by more than a shade.
fn apart(a: &Image, b: &Image) -> usize {
    a.pixels.chunks(4).zip(b.pixels.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 6)).count()
}

#[test]
fn every_effect_shows_half_way_and_none_is_another() {
    let mut wrong = Vec::new();
    for (effect, _, class, _, default_ms, options) in ANIMATIONS {
        if *class == AnimClass::Media || *default_ms == 0 {
            continue;
        }
        let options: &[&str] = if options.is_empty() { &[""] } else { options };
        let mut halves: Vec<(&str, Image)> = Vec::new();
        for option in options {
            // Not at the half itself: what goes there and back is where it was.
            let [before, half, after] = drawn(&deck(anim(*class, effect, option)), 420.0);
            let (first, last) = (apart(&before, &half), apart(&half, &after));
            if first < 20 || last < 20 {
                wrong.push(format!("{effect} {option}: {first} pixels from before, {last} from after"));
            }
            for (other, image) in &halves {
                if apart(image, &half) < 20 {
                    wrong.push(format!("{effect}: {option} looks like {other}"));
                }
            }
            halves.push((option, half));
        }
        if has_spokes(effect) {
            let spokes = |n| drawn(&deck(Animation { spokes: Some(n), ..anim(*class, effect, "") }), 420.0);
            if apart(&spokes(1)[1], &spokes(4)[1]) < 20 {
                wrong.push(format!("{effect}: its spokes make no difference"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_entrance_ends_as_the_slide_is_and_an_exit_starts_so() {
    for (effect, _, class, ..) in ANIMATIONS.iter().filter(|a| matches!(a.2, AnimClass::Entrance | AnimClass::Exit)) {
        let p = deck(anim(*class, effect, ""));
        let mut plain = p.clone();
        std::sync::Arc::make_mut(&mut plain.slides[0]).animations.clear();
        let still = &drawn(&plain, 0.0)[0];
        // A moment from its start and from its end nothing jumps.
        let [before, early, _] = drawn(&p, 1.0);
        let [_, late, after] = drawn(&p, 999.0);
        let (shown, near) = if *class == AnimClass::Entrance { (&after, &late) } else { (&before, &early) };
        assert_eq!(apart(shown, still), 0, "{effect}: the shape whole");
        assert!(apart(near, still) < 700, "{effect}: {} pixels off a moment from whole", apart(near, still));
    }
}

#[test]
fn words_and_letters_come_one_after_another() {
    for (build, count) in [(TextBuild::ByWord, 7), (TextBuild::ByLetter, 25)] {
        for (effect, class) in
            [("fade", AnimClass::Entrance), ("wipe", AnimClass::Entrance), ("fly", AnimClass::Entrance), ("zoomOut", AnimClass::Exit)]
        {
            let p = deck(Animation { text_build: build, ..anim(class, effect, "") });
            let playback = Playback::new(&p, 0);
            // Each a tenth of the effect after the one before it.
            assert_eq!(playback.steps()[1].length_ms, 1000.0 + 100.0 * f64::from(count - 1), "{effect}");
            let state = |ms| playback.states(&Moment { done: &[0], playing: Some((1, ms)) }).remove(&ShapeId(1)).and_then(|s| s.units);
            let units = state(250.0).map(|u| u.states).unwrap_or_default();
            assert_eq!(units.len(), count as usize, "{effect}");
            assert!(units[0] != units[1] && units[1] != units[2], "{effect}: {units:?}");
            let waiting = units[3].visible && units[3].opacity == 1.0;
            assert_eq!(waiting, class == AnimClass::Exit, "{effect}: the fourth has not begun");
            let ends = playback.states(&Moment { done: &[0, 1], playing: None });
            assert!(ends[&ShapeId(1)].units.is_none(), "{effect}: played, it is one shape again");
            let [before, half, after] = drawn(&p, 420.0);
            assert!(apart(&before, &half) > 20 && apart(&half, &after) > 20, "{effect}");
        }
    }
    // Along a path the shape leads and its letters follow, all there at the end.
    let p = deck(Animation { text_build: TextBuild::ByLetter, ..anim(AnimClass::Path, "lines", "right") });
    let playback = Playback::new(&p, 0);
    let length = playback.steps()[1].length_ms;
    let state = |ms| playback.states(&Moment { done: &[0], playing: Some((1, ms)) }).remove(&ShapeId(1)).unwrap_or_default();
    let half = state(500.0);
    let offsets: Vec<f64> = half.units.map(|u| u.states.iter().map(|s| half.offset.x + s.offset.x).collect()).unwrap_or_default();
    assert!((half.offset.x - 120.0).abs() < 0.5 && offsets.windows(2).all(|w| w[0] >= w[1]) && offsets[24] == 0.0, "{offsets:?}");
    let last = state(length - 0.001);
    assert!((last.offset.x - 240.0).abs() < 0.5 && last.units.is_some_and(|u| u.states.iter().all(|s| s.offset.x.abs() < 0.01)));
    // What an emphasis made of each letter stays.
    let p = deck(Animation { text_build: TextBuild::ByLetter, ..anim(AnimClass::Emphasis, "growShrink", "") });
    let ended = Playback::new(&p, 0).states(&Moment { done: &[0, 1], playing: None }).remove(&ShapeId(1)).unwrap_or_default();
    assert!(ended.scale == (1.0, 1.0) && ended.units.is_some_and(|u| u.states.iter().all(|s| s.scale == (1.5, 1.5))));
    // Letters that show at once are typed.
    let p = deck(Animation { text_build: TextBuild::ByLetter, duration_ms: 0, ..anim(AnimClass::Entrance, "appear", "") });
    assert_eq!(Playback::new(&p, 0).steps()[1].length_ms, 1200.0);
}

#[test]
fn a_spin_turns_the_way_its_option_says() {
    for (option, amount, end) in
        [("clockwise", Some(360.0), 360.0), ("counterClockwise", Some(360.0), -360.0), ("counterClockwise", None, -360.0), ("", Some(-90.0), -90.0)]
    {
        let p = deck(Animation { amount, ..anim(AnimClass::Emphasis, "spin", option) });
        let states = Playback::new(&p, 0).states(&Moment { done: &[0, 1], playing: None });
        assert_eq!(states[&ShapeId(1)].rotate, end, "{option} {amount:?}");
    }
}

#[test]
fn a_float_goes_where_its_option_says() {
    for (effect, class) in [("float", AnimClass::Entrance), ("floatOut", AnimClass::Exit)] {
        for (option, up) in [("up", true), ("down", false), ("", true)] {
            let p = deck(anim(class, effect, option));
            let playback = Playback::new(&p, 0);
            let at = |ms: f64| playback.states(&Moment { done: &[0], playing: Some((1, ms)) })[&ShapeId(1)].offset.y;
            assert_eq!(at(700.0) < at(300.0), up, "{effect} {option}: {} then {}", at(300.0), at(700.0));
        }
    }
    let p = deck(anim(AnimClass::Exit, "sinkDown", ""));
    let sunk = Playback::new(&p, 0).states(&Moment { done: &[0], playing: Some((1, 500.0)) })[&ShapeId(1)].offset.y;
    assert!(sunk > 0.0, "what sinks goes down: {sunk}");
}

/// The second of two changes of colour goes on from the first: at its start nothing jumps back.
#[test]
fn a_second_colour_change_starts_from_the_first() {
    let to = |effect: &str, rgb: Option<(u8, u8, u8)>| Animation {
        color: rgb.map(|(r, g, b)| Color::from(Rgba::rgb(r, g, b))),
        ..anim(AnimClass::Emphasis, effect, "")
    };
    let (red, green) = (Some((220, 30, 30)), Some((30, 200, 60)));
    for (first, second) in [
        (to("fillColor", red), to("fillColor", green)),
        (to("objectColor", red), to("colorPulse", green)),
        (to("fillColor", red), to("complementaryColor", None)),
        (to("complementaryColor", None), to("fillColor", green)),
        (to("fontColor", red), to("fontColor", green)),
        (to("lineColor", red), to("lineColor", green)),
        (to("darken", None), to("lighten", None)),
        (to("desaturate", None), to("darken", None)),
        (to("darken", red), to("lighten", green)),
    ] {
        let names = format!("{} then {}", first.effect, second.effect);
        let mut p = deck(first);
        std::sync::Arc::make_mut(&mut p.slides[0]).animations.push(second);
        let playback = Playback::new(&p, 0);
        let opts = RenderOpts { scale: 0.25, ..Default::default() };
        let draw = |done: &[usize], playing| render_slide_played(&p, 0, &playback, &Moment { done, playing }, &opts);
        let (none, one) = (draw(&[0], None), draw(&[0, 1], None));
        assert!(apart(&none, &one) > 20, "{names}: the first does something");
        assert!(apart(&one, &draw(&[0, 1], Some((2, 0.0)))) < 20, "{names}: the second begins from what the first made");
        assert!(apart(&one, &draw(&[0, 1], Some((2, 500.0)))) > 20, "{names}: and goes on from there");
    }
}

/// An outline lies half outside the box: what uncovers the shape uncovers it with the box, not before.
#[test]
fn a_wipe_shows_nothing_at_its_start() {
    const UNCOVER: [&str; 14] = [
        "wipe",
        "split",
        "shape",
        "wheel",
        "randomBars",
        "blinds",
        "box",
        "checkerboard",
        "circle",
        "diamond",
        "dissolve",
        "strips",
        "plus",
        "wedge",
    ];
    let mut early = Vec::new();
    for (effect, _, class, _, _, options) in ANIMATIONS.iter().filter(|a| UNCOVER.contains(&a.0.trim_end_matches("Out"))) {
        for option in if options.is_empty() { &[""][..] } else { options } {
            let mut p = deck(anim(*class, effect, option));
            let shape = &mut std::sync::Arc::make_mut(&mut p.slides[0]).shapes[0];
            shape.line = Some(Line::solid(Color::from(Rgba::rgb(30, 160, 60)), 60.0));
            // With its outline it is on whole pixels of the picture, which is a quarter of the slide.
            shape.xfrm = Some(Xfrm::new(330.0, 150.0, 300.0, 200.0));
            let ([before, start, _], [_, end, after]) = (drawn(&p, 0.001), drawn(&p, 999.999));
            // No more than the first stair of the strips.
            if apart(&before, &start) > 40 || apart(&end, &after) > 40 {
                early.push(format!("{effect} {option}: {} at its start, {} at its end", apart(&before, &start), apart(&end, &after)));
            }
        }
    }
    assert!(early.is_empty(), "{}", early.join("\n"));
}

#[test]
fn it_repeats_until_the_next_click_and_rewinds() {
    let spin = Animation { repeat: u32::MAX, ..anim(AnimClass::Emphasis, "spin", "") };
    let p = deck(spin.clone());
    let playback = Playback::new(&p, 0);
    assert!(playback.steps()[1].loops);
    assert_eq!(playback.steps()[1].length_ms, 1000.0);
    let turned = |ms| playback.states(&Moment { done: &[0], playing: Some((1, ms)) })[&ShapeId(1)].rotate;
    assert!((turned(250.0) - 90.0).abs() < 1e-6);
    assert!((turned(60_250.0) - 90.0).abs() < 1e-6, "a minute on it still turns: {}", turned(60_250.0));
    let p = deck(Animation { rewind: true, ..anim(AnimClass::Emphasis, "growShrink", "") });
    let playback = Playback::new(&p, 0);
    assert!(!playback.steps()[1].loops);
    assert!(playback.states(&Moment { done: &[0], playing: Some((1, 900.0)) })[&ShapeId(1)].scale.0 > 1.4);
    assert_eq!(playback.states(&Moment { done: &[0, 1], playing: None })[&ShapeId(1)].scale, (1.0, 1.0));
    let [before, _, after] = drawn(&deck(Animation { rewind: true, ..anim(AnimClass::Entrance, "fade", "") }), 0.0);
    assert_eq!(apart(&before, &after), 0, "an entrance rewound is as before it");
}

#[test]
fn a_group_and_a_picture_turn_grey() {
    let child = Shape {
        id: ShapeId(2),
        xfrm: Some(Xfrm::new(0.0, 0.0, 100.0, 100.0)),
        fill: Some(Fill::solid(Color::from(Rgba::rgb(220, 20, 20)))),
        ..Default::default()
    };
    let group = Shape {
        id: ShapeId(1),
        xfrm: Some(Xfrm::new(200.0, 100.0, 400.0, 300.0)),
        kind: ShapeKind::Group { children: vec![child], child: Xfrm::new(0.0, 0.0, 100.0, 100.0) },
        ..Default::default()
    };
    for effect in ["desaturate", "darken", "lighten"] {
        let [before, half, after] = drawn(&with(group.clone(), anim(AnimClass::Emphasis, effect, "")), 500.0);
        let at = |image: &Image| image.pixel(100, 60);
        let (a, b, c) = (at(&before), at(&half), at(&after));
        assert!(a != b && b != c, "{effect}: {a:?} {b:?} {c:?}");
        assert_eq!(before.pixel(10, 10), after.pixel(10, 10), "{effect}: the slide around it stays");
    }
}

/// A picture of one colour with a hole in its left half.
fn picture(p: &mut SlideFile, rgb: [u8; 3]) -> ShapeKind {
    let image = image::RgbaImage::from_fn(40, 40, |x, _| image::Rgba([rgb[0], rgb[1], rgb[2], if x < 20 { 0 } else { 255 }]));
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let media = p.add_media("hole.png", "image/png", png.into_inner());
    ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) }
}

/// Grey, darker or lighter, and more so to its end, a group and a picture alike, and not around them.
#[test]
fn a_group_and_a_picture_change_the_way_the_effect_says() {
    const RGB: [u8; 3] = [220, 60, 20];
    let place = Xfrm::new(200.0, 100.0, 400.0, 300.0);
    for effect in ["desaturate", "darken", "lighten"] {
        for grouped in [true, false] {
            let child = Shape {
                id: ShapeId(2),
                xfrm: Some(Xfrm::new(0.0, 0.0, 100.0, 100.0)),
                fill: Some(Fill::solid(Color::from(Rgba::rgb(RGB[0], RGB[1], RGB[2])))),
                ..Default::default()
            };
            let mut p = with(Shape { id: ShapeId(1), xfrm: Some(place), ..Default::default() }, anim(AnimClass::Emphasis, effect, ""));
            let kind =
                if grouped { ShapeKind::Group { children: vec![child], child: Xfrm::new(0.0, 0.0, 100.0, 100.0) } } else { picture(&mut p, RGB) };
            std::sync::Arc::make_mut(&mut p.slides[0]).shapes[0].kind = kind;
            let [before, half, after] = drawn(&p, 500.0);
            let name = format!("{effect} of {}", if grouped { "a group" } else { "a picture" });
            let at = |image: &Image| image.pixel(125, 60);
            let (a, b, c) = (at(&before), at(&half), at(&after));
            assert!((0..3).all(|k| a[k].abs_diff(RGB[k]) < 12), "{name}: {a:?}");
            // How colourful it is, and how light.
            let spread = |p: [u8; 4]| i32::from(p[..3].iter().copied().max().unwrap_or(0)) - i32::from(p[..3].iter().copied().min().unwrap_or(0));
            let light = |p: [u8; 4]| p[..3].iter().map(|v| i32::from(*v)).sum::<i32>();
            let goes = |of: &dyn Fn([u8; 4]) -> i32, sign: i32| (of(b) - of(a)) * sign > 12 && (of(c) - of(b)) * sign > 12;
            match effect {
                "desaturate" => assert!(goes(&spread, -1) && (light(c) - light(a)).abs() < 150, "{name}: {a:?} {b:?} {c:?}"),
                "darken" => assert!(goes(&light, -1), "{name}: {a:?} {b:?} {c:?}"),
                _ => assert!(goes(&light, 1), "{name}: {a:?} {b:?} {c:?}"),
            }
            assert_eq!(before.pixel(10, 10), after.pixel(10, 10), "{name}: the slide around it stays");
            if !grouped {
                assert_eq!(before.pixel(70, 60), after.pixel(70, 60), "{name}: and what shows through its hole");
            }
        }
    }
}

#[test]
fn the_steps_say_what_media_does() {
    for (effect, kind) in [("play", CueKind::Play(ShapeId(1))), ("pause", CueKind::Pause(ShapeId(1))), ("stop", CueKind::Stop(ShapeId(1)))] {
        let p = deck(Animation { delay_ms: 300, duration_ms: 0, ..anim(AnimClass::Media, effect, "") });
        let playback = Playback::new(&p, 0);
        let cues: Vec<_> = playback.cues().iter().map(|c| (c.step, c.at_ms, c.kind)).collect();
        assert_eq!(cues, vec![(1, 300.0, kind)]);
    }
}

#[test]
fn a_preview_plays_the_chosen_ones_without_a_click() {
    let of = |effect: &str, start, trigger| Animation { start, trigger, ..anim(AnimClass::Emphasis, effect, "") };
    let mut p = deck(anim(AnimClass::Entrance, "fade", ""));
    std::sync::Arc::make_mut(&mut p.slides[0]).animations.extend([
        of("spin", AnimStart::OnClick, None),
        of("growShrink", AnimStart::WithPrevious, None),
        Animation { repeat: u32::MAX, ..of("pulse", AnimStart::OnClick, Some(ShapeId(1))) },
    ]);
    // All of them: one step, and the trigger's too, once.
    let all = Playback::preview(&p, 0, &[0, 1, 2, 3]);
    assert_eq!(all.steps().len(), 1);
    assert_eq!((all.steps()[0].trigger, all.steps()[0].loops, all.steps()[0].length_ms), (None, false, 3000.0));
    let when: Vec<_> = all.times().iter().map(|t| (t.animation, t.begin_ms, t.length_ms)).collect();
    assert_eq!(when, vec![(0, 0.0, 1000.0), (1, 1000.0, 1000.0), (2, 1000.0, 1000.0), (3, 2000.0, 1000.0)]);
    let at = |playback: &Playback, ms| playback.states(&Moment { done: &[], playing: Some((0, ms)) }).get(&ShapeId(1)).cloned().unwrap_or_default();
    assert_eq!(at(&all, 500.0).opacity, 0.5);
    // Without the entrance the shape is there from the start.
    let some = Playback::preview(&p, 0, &[1, 2]);
    assert_eq!(some.times().iter().map(|t| (t.animation, t.begin_ms)).collect::<Vec<_>>(), vec![(1, 0.0), (2, 0.0)]);
    let half = at(&some, 500.0);
    assert!(half.visible && half.opacity == 1.0 && half.rotate == 180.0, "{half:?}");
    assert!(Playback::preview(&p, 0, &[]).is_empty() && Playback::preview(&p, 0, &[9]).is_empty());
}

#[test]
fn a_shape_dims_or_hides_on_the_next_click() {
    let grey = Color::from(Rgba::rgb(200, 200, 200));
    for (after, seen) in [(None, true), (Some("hide"), false), (Some("hideOnNextClick"), true), (Some("dim"), true)] {
        let first = Animation { after: after.map(Into::into), after_color: Some(grey.clone()), ..anim(AnimClass::Emphasis, "pulse", "") };
        let mut p = deck(first);
        std::sync::Arc::make_mut(&mut p.slides[0]).animations.push(Animation { shape: ShapeId(7), ..anim(AnimClass::Emphasis, "spin", "") });
        let other = Shape { id: ShapeId(7), xfrm: Some(Xfrm::new(20.0, 20.0, 50.0, 50.0)), ..Default::default() };
        std::sync::Arc::make_mut(&mut p.slides[0]).shapes.push(other);
        let playback = Playback::new(&p, 0);
        let state = |done: &[usize]| playback.states(&Moment { done, playing: None })[&ShapeId(1)].clone();
        // Played: only `hide` shows at once. The next click does the others.
        assert_eq!(state(&[0, 1]).visible, seen, "{after:?}");
        assert!(state(&[0, 1]).fill.is_none());
        let next = state(&[0, 1, 2]);
        assert_eq!(next.visible, !matches!(after, Some("hide" | "hideOnNextClick")), "{after:?}");
        assert_eq!(next.fill.map(|fill| fill.of(Rgba::rgb(40, 90, 200))), (after == Some("dim")).then_some(Rgba::rgb(200, 200, 200)), "{after:?}");
    }
}
