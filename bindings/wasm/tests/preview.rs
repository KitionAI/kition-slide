//! What the editor reads and draws of a slide's motion: the pane's list, the slides that move, and
//! a preview of the animations chosen, drawn by the frames the slide show is drawn by.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const WIDTH: u32 = 320;

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// Two slides: an empty one, then a box that fades in, spins and takes a sound.
fn deck() -> (SlideDocument, u64) {
    let mut doc = SlideDocument::create("Motion.kslide", 960, 540).unwrap();
    run(&mut doc, "slide.new", json!({"layout": "blank"}));
    let shape = run(&mut doc, "shape.insert", json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 300, "height": 200}}));
    let id = shape["id"].as_u64().unwrap();
    run(&mut doc, "animation.add", json!({"effect": "fade", "ids": [id], "duration": 1000}));
    run(&mut doc, "animation.add", json!({"effect": "spin", "ids": [id], "duration": 1000}));
    run(&mut doc, "animation.sound", json!({"index": 1, "sound": "chime"}));
    (doc, id)
}

#[test]
fn the_editor_reads_a_slides_motion() {
    let (mut doc, id) = deck();
    let slides = run(&mut doc, "file.inspect", json!({}))["slides"].clone();
    assert_eq!(
        doc.moving_slides().iter().map(|id| json!(format!("slide:{id}"))).collect::<Vec<_>>(),
        vec![slides[1]["id"].clone()],
        "only the second moves"
    );
    let motion = doc.slide_motion(1).unwrap();
    let said: Vec<_> = motion["animations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["shape"].as_u64().unwrap(), a["effect"].as_str().unwrap(), a["step"].clone()))
        .collect();
    assert_eq!(said, vec![(id, "fade", json!(1)), (id, "spin", json!(2))]);
    assert!(doc.slide_motion(2).is_err());
    run(&mut doc, "transition.set", json!({"ids": [slides[0]["id"]], "kind": "push"}));
    assert_eq!(doc.moving_slides().len(), 2, "a transition moves it too");
}

/// What the editor keeps an animation by: its place changes as others come, go and move, and with
/// every undo; its id does not.
#[test]
fn an_animation_keeps_its_id() {
    let (doc, _) = deck();
    // Read back from a file, before anything was changed in it.
    let saved = doc.save(Some("Deck.pptx")).unwrap();
    let mut doc = {
        drop(doc);
        SlideDocument::open("Deck.pptx", &saved).unwrap()
    };
    run(&mut doc, "slide.go", json!({"index": 1}));
    let ids = |doc: &mut SlideDocument| -> Vec<(String, String)> {
        let motion = doc.slide_motion(1).unwrap();
        let word = |a: &Value, key: &str| a[key].as_str().unwrap_or_else(|| panic!("no {key}: {a}")).to_owned();
        motion["animations"].as_array().unwrap().iter().map(|a| (word(a, "effect"), word(a, "id"))).collect()
    };
    let as_it_was = ids(&mut doc);
    let [(_, fade), (_, spin)] = &as_it_was[..] else { panic!("{as_it_was:?}") };
    assert_ne!(fade, spin);
    let said =
        |list: &[(&str, &String)]| -> Vec<(String, String)> { list.iter().map(|(effect, id)| ((*effect).to_owned(), (*id).clone())).collect() };
    run(&mut doc, "animation.move", json!({"index": 1, "to": 0}));
    assert_eq!(ids(&mut doc), said(&[("spin", spin), ("fade", fade)]));
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(ids(&mut doc), as_it_was);
    run(&mut doc, "animation.timing", json!({"index": 1, "duration": 300}));
    run(&mut doc, "animation.set", json!({"index": 0, "effect": "wipe"}));
    assert_eq!(ids(&mut doc), said(&[("wipe", fade), ("spin", spin)]));
    run(&mut doc, "animation.remove", json!({"index": 0}));
    assert_eq!(ids(&mut doc), said(&[("spin", spin)]));
    run(&mut doc, "edit.undo", json!({}));
    assert_eq!(ids(&mut doc), said(&[("wipe", fade), ("spin", spin)]));
}

#[test]
fn a_preview_is_one_step_of_the_shows_frames() {
    let (doc, _) = deck();
    let show = doc.slide_playback(1, 0, None).unwrap();
    // What starts by itself, then two clicks.
    assert_eq!(show["steps"].as_array().unwrap().len(), 3, "{show}");
    let preview = doc.slide_playback(1, 0, Some(&[1])).unwrap();
    assert_eq!(preview["steps"], json!([{"trigger": null, "length": 1000.0, "loops": false}]));
    let sound = preview["cues"][0]["sound"].as_u64().expect("the sound of the animation chosen");
    assert_eq!(&doc.sound_data(u32::try_from(sound).unwrap()).unwrap()[..4], b"RIFF");
    // A quarter of the way round, the preview draws what the show does.
    let previewed = doc.render_slide_played(1, WIDTH, &[], Some((0, 250.0)), Some(&[1])).unwrap();
    let shown = doc.render_slide_played(1, WIDTH, &[0, 1], Some((2, 250.0)), None).unwrap();
    assert!(previewed == shown, "the same frame");
    let still = doc.render_slide_played(1, WIDTH, &[0, 1], None, None).unwrap();
    assert!(previewed != still && still.len() == (WIDTH * WIDTH * 540 / 960 * 4) as usize, "a frame of the spin");
}
