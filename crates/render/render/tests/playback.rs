//! A slide's animations as the slide show plays them: the steps, each shape's state at a moment of
//! them, and the slide drawn at that moment.

use kition_slide_color::Rgba;
use kition_slide_model::anim::{AnimClass, AnimStart, Animation, TextBuild};
use kition_slide_model::style::{Color, Fill};
use kition_slide_model::text::TextBody;
use kition_slide_model::{Shape, ShapeId, ShapeKind, SlideFile, Xfrm};
use kition_slide_render::{Moment, Playback, RenderOpts, render_slide_played};

const RED: Rgba = Rgba::rgb(220, 20, 20);

fn block(id: u32, x: f64, y: f64) -> Shape {
    Shape { id: ShapeId(id), xfrm: Some(Xfrm::new(x, y, 100.0, 100.0)), fill: Some(Fill::solid(Color::from(RED))), ..Default::default() }
}

fn anim(shape: u32, class: AnimClass, effect: &str, start: AnimStart, duration_ms: u32) -> Animation {
    Animation { shape: ShapeId(shape), class, effect: effect.into(), start, duration_ms, ..Default::default() }
}

fn deck(shapes: Vec<Shape>, animations: Vec<Animation>) -> SlideFile {
    let mut p = SlideFile::default();
    let s = std::sync::Arc::make_mut(&mut p.slides[0]);
    s.shapes = shapes;
    s.animations = animations;
    p
}

/// Whether the pixel at slide point (x, y) is the blocks' red (drawn at 0.5 px per point).
fn red_at(p: &SlideFile, moment: &Moment, x: u32, y: u32) -> bool {
    let image = render_slide_played(p, 0, &Playback::new(p, 0), moment, &RenderOpts { scale: 0.5, ..Default::default() });
    let [r, g, b, _] = image.pixel(x / 2, y / 2);
    r > 180 && g < 80 && b < 80
}

#[test]
fn steps_follow_clicks_and_previous_animations_join_them() {
    use AnimClass::Entrance;
    use AnimStart::*;
    let mut late = anim(3, Entrance, "fade", WithPrevious, 400);
    late.delay_ms = 100;
    let p = deck(
        vec![block(1, 0.0, 0.0), block(2, 200.0, 0.0), block(3, 400.0, 0.0), block(4, 600.0, 0.0)],
        vec![
            anim(1, Entrance, "fade", WithPrevious, 300),
            anim(2, Entrance, "appear", OnClick, 0),
            late,
            anim(4, Entrance, "wipe", AfterPrevious, 500),
        ],
    );
    let playback = Playback::new(&p, 0);
    let lengths: Vec<f64> = playback.steps().iter().map(|s| s.length_ms).collect();
    // Step 0 plays as the slide comes up; the click's step lasts until the wipe after the fade.
    assert_eq!(lengths, vec![300.0, 1000.0]);
    assert_eq!(playback.built(), vec![0, 1]);
    // Before anything played every shape that comes in is hidden; built, all show.
    let states = playback.states(&Moment::default());
    assert!((1..=4).all(|id| !states[&ShapeId(id)].visible));
    let states = playback.states(&Moment { done: &[0, 1], playing: None });
    assert!((1..=4).all(|id| states[&ShapeId(id)].visible && states[&ShapeId(id)].opacity == 1.0));
    // 300 ms into the click: the appear is in, the fade (from 100 ms) half way, the wipe not begun.
    let states = playback.states(&Moment { done: &[0], playing: Some((1, 300.0)) });
    assert!(states[&ShapeId(2)].visible);
    assert!((states[&ShapeId(3)].opacity - 0.5).abs() < 1e-9, "{:?}", states[&ShapeId(3)]);
    assert!(!states[&ShapeId(4)].visible);
    // 750 ms in: the wipe (from 500 ms, from the bottom) has shown the lower half.
    let states = playback.states(&Moment { done: &[0], playing: Some((1, 750.0)) });
    assert_eq!(states[&ShapeId(4)].clip, Some([0.0, 0.5, 1.0, 1.0]));
}

#[test]
fn the_slide_is_drawn_at_each_moment() {
    use AnimStart::*;
    let p = deck(
        vec![block(1, 100.0, 100.0), block(2, 400.0, 100.0)],
        vec![anim(1, AnimClass::Entrance, "appear", OnClick, 0), anim(2, AnimClass::Exit, "fadeOut", OnClick, 1000)],
    );
    let none = Moment { done: &[0], playing: None };
    assert!(!red_at(&p, &none, 150, 150), "an entrance hides its shape until its click");
    assert!(red_at(&p, &none, 450, 150), "a shape that only leaves shows until then");
    let first = Moment { done: &[0, 1], playing: None };
    assert!(red_at(&p, &first, 150, 150), "the click shows it");
    let leaving = Moment { done: &[0, 1], playing: Some((2, 500.0)) };
    let image = render_slide_played(&p, 0, &Playback::new(&p, 0), &leaving, &RenderOpts { scale: 0.5, ..Default::default() });
    let [r, g, _, _] = image.pixel(225, 75);
    assert!(r > 200 && g > 100 && g < 160, "half way through the fade out the red is half white: {r} {g}");
    let gone = Moment { done: &[0, 1, 2], playing: None };
    assert!(!red_at(&p, &gone, 450, 150), "after its exit the shape is gone");
}

#[test]
fn a_by_paragraph_build_takes_a_click_for_each_paragraph() {
    let mut text = block(1, 0.0, 0.0);
    text.text = Some(TextBody::plain("one\ntwo\nthree"));
    let mut a = anim(1, AnimClass::Entrance, "fade", AnimStart::OnClick, 500);
    a.text_build = TextBuild::ByParagraph;
    let p = deck(vec![text.clone()], vec![a.clone()]);
    let paragraphs = text.text.as_ref().map_or(0, |t| t.paragraphs.iter().filter(|p| !p.is_empty()).count());
    assert_eq!(Playback::new(&p, 0).steps().len(), 1 + paragraphs);
    let states = Playback::new(&p, 0).states(&Moment { done: &[0, 1], playing: None });
    let shown: Vec<bool> = states[&ShapeId(1)].paras.iter().map(|(_, s)| s.visible).collect();
    assert_eq!(shown.first(), Some(&true), "the first click shows the first paragraph");
    assert!(shown.iter().skip(1).all(|v| !v), "and only it: {shown:?}");
    // Started with the previous one, the paragraphs follow each other in one step.
    a.start = AnimStart::WithPrevious;
    let p = deck(vec![text], vec![a]);
    let playback = Playback::new(&p, 0);
    assert_eq!(playback.steps().len(), 1);
    assert_eq!(playback.steps()[0].length_ms, 500.0 * paragraphs as f64);
}

#[test]
fn a_trigger_plays_its_own_steps_and_says_where_it_is() {
    let mut a = anim(2, AnimClass::Entrance, "appear", AnimStart::OnClick, 0);
    a.trigger = Some(ShapeId(1));
    let p = deck(vec![block(1, 10.0, 20.0), block(2, 300.0, 0.0)], vec![a]);
    let playback = Playback::new(&p, 0);
    assert_eq!(playback.steps().len(), 2);
    assert_eq!(playback.steps()[1].trigger, Some(ShapeId(1)));
    assert_eq!(playback.built(), vec![0], "a trigger's step is no step of the slide's sequence");
    assert_eq!(playback.triggers(), &[(ShapeId(1), [10.0, 20.0, 100.0, 100.0])]);
    assert!(!playback.states(&Moment { done: &[0], playing: None })[&ShapeId(2)].visible);
    assert!(playback.states(&Moment { done: &[0, 1], playing: None })[&ShapeId(2)].visible);
}

#[test]
fn a_motion_path_and_a_spin_keep_where_they_end() {
    let mut path = anim(1, AnimClass::Path, "lines", AnimStart::OnClick, 1000);
    path.path = Some("M 0 0 L 0.25 0 E".into());
    let p = deck(vec![block(1, 0.0, 0.0)], vec![path, anim(1, AnimClass::Emphasis, "spin", AnimStart::OnClick, 1000)]);
    let playback = Playback::new(&p, 0);
    let half = playback.states(&Moment { done: &[0], playing: Some((1, 500.0)) });
    assert!((half[&ShapeId(1)].offset.x - p.slide_size.width * 0.125).abs() < 0.5, "{:?}", half[&ShapeId(1)].offset);
    let end = playback.states(&Moment { done: &[0, 1, 2], playing: None });
    assert!((end[&ShapeId(1)].offset.x - p.slide_size.width * 0.25).abs() < 0.5);
    assert_eq!(end[&ShapeId(1)].rotate, 360.0);
    // A pulse shows only while it plays.
    let p = deck(vec![block(1, 0.0, 0.0)], vec![anim(1, AnimClass::Emphasis, "pulse", AnimStart::OnClick, 1000)]);
    let playback = Playback::new(&p, 0);
    assert!(playback.states(&Moment { done: &[0], playing: Some((1, 500.0)) })[&ShapeId(1)].scale.0 > 1.0);
    assert_eq!(playback.states(&Moment { done: &[0, 1], playing: None })[&ShapeId(1)].scale, (1.0, 1.0));
}

#[test]
fn a_layout_shape_with_a_slide_shapes_id_is_not_animated() {
    let mut p = deck(vec![block(7, 500.0, 300.0)], vec![anim(7, AnimClass::Entrance, "appear", AnimStart::OnClick, 0)]);
    let layout = p.slides[0].layout;
    let master = std::sync::Arc::make_mut(&mut p.masters[0]);
    let at = master.layouts.iter().position(|l| l.id == layout).unwrap_or(0);
    if master.layouts.is_empty() {
        master.layouts.push(kition_slide_model::Layout { id: layout, ..Default::default() });
    }
    master.layouts[at].shapes.push(block(7, 100.0, 100.0));
    let none = Moment { done: &[0], playing: None };
    assert!(red_at(&p, &none, 150, 150), "the layout's shape 7 shows while the slide's shape 7 waits for its click");
    assert!(!red_at(&p, &none, 550, 350));
}

#[test]
fn a_group_moves_with_its_children() {
    let group = Shape {
        id: ShapeId(1),
        xfrm: Some(Xfrm::new(100.0, 100.0, 100.0, 100.0)),
        kind: ShapeKind::Group { children: vec![block(2, 0.0, 0.0)], child: Xfrm::new(0.0, 0.0, 100.0, 100.0) },
        ..Default::default()
    };
    let mut path = anim(1, AnimClass::Path, "lines", AnimStart::OnClick, 1000);
    path.path = Some(format!("M 0 0 L {} 0 E", 300.0 / SlideFile::default().slide_size.width));
    let p = deck(vec![group], vec![path]);
    let moved = Moment { done: &[0, 1], playing: None };
    assert!(!red_at(&p, &moved, 150, 150), "the group left its place");
    assert!(red_at(&p, &moved, 450, 150), "its child went with it");
}
