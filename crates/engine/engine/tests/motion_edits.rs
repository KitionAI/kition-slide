//! What an edit of some of a slide's animations leaves of the others, in how many steps it is undone,
//! and what goes with the objects when they are copied.

use kition_slide_engine::cmd::base64_encode;
use kition_slide_engine::{Mods, PointerEvent, PointerKind, Session, sounds};
use serde_json::{Value, json};

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// The refusal of `command`, which changes nothing.
fn refused(s: &mut Session, command: &str, params: Value) -> String {
    let before = s.active().expect("a deck").doc.clone();
    let error = s.execute(command, &params).expect_err(command).to_string();
    assert!(before == s.active().expect("a deck").doc, "{command} {params} changed the slides it refused");
    error
}

/// A deck of `n` squares in a row, and their ids.
fn squares(n: usize) -> (Session, Vec<u64>) {
    let mut s = Session::with_new();
    let ids = (0..n).map(|i| square(&mut s, 60.0 + 150.0 * i as f64)).collect();
    (s, ids)
}

fn square(s: &mut Session, x: f64) -> u64 {
    let frame = json!({ "x": x, "y": 100, "width": 100, "height": 80 });
    run(s, "shape.insert", json!({ "preset": "rect", "frame": frame }))["id"].as_u64().expect("an id")
}

fn animations(s: &mut Session) -> Vec<Value> {
    run(s, "animation.get", json!({})).as_array().cloned().expect("a list")
}

/// What `keys` of each animation of the slide are.
fn read(s: &mut Session, keys: &[&str]) -> Vec<Vec<Value>> {
    animations(s).iter().map(|a| keys.iter().map(|key| a[*key].clone()).collect()).collect()
}

fn effects(s: &mut Session) -> Vec<String> {
    read(s, &["effect"]).iter().map(|a| a[0].as_str().expect("a word").to_owned()).collect()
}

/// One square with three animations, the last of them started by a click on another, which has one.
fn four() -> (Session, Vec<u64>) {
    let (mut s, ids) = squares(2);
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "fade" }));
    run(&mut s, "animation.add", json!({ "ids": [ids[1]], "effect": "wipe" }));
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "spin", "start": "afterPrevious", "delay": 300 }));
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "flyOut" }));
    run(&mut s, "animation.timing", json!({ "index": 3, "trigger": ids[1] }));
    (s, ids)
}

#[test]
fn another_effect_for_one_animation_leaves_the_others() {
    let (mut s, ids) = four();
    run(&mut s, "edit.deselectAll", json!({}));
    run(&mut s, "animation.set", json!({ "index": 2, "effect": "pulse" }));
    assert_eq!(effects(&mut s), ["fade", "wipe", "pulse", "flyOut"]);
    let now = animations(&mut s);
    assert_eq!(
        (now[2]["shape"].as_u64(), now[2]["start"].as_str(), now[2]["delay"].as_u64()),
        (Some(ids[0]), Some("afterPrevious"), Some(300)),
        "it plays where and when the one before it did"
    );
    run(&mut s, "animation.set", json!({ "indices": [3, 1], "effect": "zoomOut" }));
    assert_eq!(effects(&mut s), ["fade", "zoomOut", "pulse", "zoomOut"]);
    assert_eq!(animations(&mut s)[3]["trigger"].as_u64(), Some(ids[1]));
    // A shape by its id has all of its animations replaced, as ever.
    run(&mut s, "animation.set", json!({ "ids": [ids[0]], "effect": "appear" }));
    assert_eq!(effects(&mut s), ["appear", "zoomOut"]);
}

#[test]
fn a_given_start_is_used() {
    let (mut s, ids) = four();
    run(&mut s, "animation.set", json!({ "ids": [ids[1]], "effect": "split", "start": "withPrevious" }));
    run(&mut s, "animation.set", json!({ "index": 2, "effect": "pulse", "start": "onClick", "delay": 0 }));
    let now = read(&mut s, &["effect", "start", "delay"]);
    assert_eq!(now[1], [json!("split"), json!("withPrevious"), json!(0)]);
    assert_eq!(now[2], [json!("pulse"), json!("onClick"), json!(0)]);
}

/// Every command that takes several animations changes those, and is undone in one step.
#[test]
fn several_animations_change_in_one_step() {
    let edits = [
        ("animation.timing", json!({ "duration": 1234 }), "duration", json!(1234)),
        ("animation.options", json!({ "autoReverse": true }), "autoReverse", json!(true)),
        ("animation.set", json!({ "effect": "pulse" }), "effect", json!("pulse")),
    ];
    for (command, mut params, key, value) in edits {
        let (mut s, _) = four();
        let before = animations(&mut s);
        params["indices"] = json!([0, 2]);
        run(&mut s, command, params);
        let changed: Vec<bool> = read(&mut s, &[key]).iter().map(|a| a[0] == value).collect();
        assert_eq!(changed, [true, false, true, false], "{command}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(animations(&mut s), before, "{command}: one step");
    }
    let (mut s, _) = four();
    let before = animations(&mut s);
    run(&mut s, "animation.sound", json!({ "indices": [1, 3], "sound": "click" }));
    assert_eq!(read(&mut s, &["sound"]).iter().map(|a| a[0].is_u64()).collect::<Vec<_>>(), [false, true, false, true]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "animation.remove", json!({ "indices": [0, 3] }));
    assert_eq!(effects(&mut s), ["wipe", "spin"]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(animations(&mut s), before);
}

#[test]
fn places_that_name_no_animation_are_refused() {
    let (mut s, _) = four();
    let commands = [
        ("animation.set", json!({ "effect": "pulse" })),
        ("animation.remove", json!({})),
        ("animation.timing", json!({ "duration": 100 })),
        ("animation.options", json!({ "autoReverse": true })),
        ("animation.sound", json!({ "sound": "click" })),
    ];
    for (command, params) in commands {
        for (places, says) in [
            (json!({ "indices": [] }), "`indices` is empty"),
            (json!({ "indices": [1, 1] }), "1 twice"),
            (json!({ "indices": [0, 4] }), "the slide has 4 animations"),
            (json!({ "indices": 2 }), "animation.get lists them"),
            (json!({ "indices": ["1"] }), "animation.get lists them"),
            (json!({ "index": 0, "indices": [1] }), "give `index` for one animation or `indices` for several"),
        ] {
            let mut params = params.clone();
            params.as_object_mut().expect("an object").extend(places.as_object().cloned().expect("an object"));
            let error = refused(&mut s, command, params.clone());
            assert!(error.contains(says), "{command} {params}: {error}");
        }
        let mut params = params;
        params["index"] = json!(4);
        refused(&mut s, command, params);
    }
}

#[test]
fn a_spin_turns_back_to_clockwise() {
    let (mut s, _) = four();
    for (option, amount) in [("counterClockwise", -360.0), ("clockwise", 360.0), ("counterClockwise", -360.0)] {
        run(&mut s, "animation.options", json!({ "index": 2, "option": option }));
        let now = animations(&mut s)[2].clone();
        // A spin that says no direction is clockwise.
        let turns = now["option"].as_str().filter(|option| !option.is_empty()).unwrap_or("clockwise");
        assert_eq!((turns, now["amount"].as_f64()), (option, Some(amount)));
    }
    // As far as it was told to, the other way.
    run(&mut s, "animation.options", json!({ "index": 2, "option": "clockwise", "amount": 90 }));
    run(&mut s, "animation.options", json!({ "index": 2, "option": "counterClockwise" }));
    assert_eq!(animations(&mut s)[2]["amount"], -90.0);
}

#[test]
fn a_file_without_sound_is_refused() {
    let (mut s, _) = four();
    let sound = sounds::wav("laser").expect("a sound");
    // What the start of a file says it is, is not enough.
    let (head, tail) = (b"ID3\x04\0\0\0\0\0\0".to_vec(), sound.get(..20).expect("a header").to_vec());
    for (name, bytes) in [("note.mp3", head), ("cut.wav", tail), ("words.txt", b"hello".to_vec())] {
        for (command, mut params) in [("animation.sound", json!({ "index": 0 })), ("transition.sound", json!({}))] {
            params["data"] = json!(base64_encode(&bytes));
            params["name"] = json!(name);
            let error = refused(&mut s, command, params);
            assert!(error.contains(name) && error.contains("is not a sound"), "{command}: {error}");
        }
    }
    let data = base64_encode(&sound);
    run(&mut s, "animation.sound", json!({ "index": 0, "data": data, "name": "own.wav" }));
    run(&mut s, "transition.sound", json!({ "data": data, "name": "own.wav" }));
}

/// An object that fades in with a sound, spins when it is clicked itself and goes when the second one
/// is, on a slide of two.
fn animated() -> (Session, Vec<u64>) {
    let (mut s, ids) = squares(2);
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "fade" }));
    run(&mut s, "animation.sound", json!({ "index": 0, "sound": "chime" }));
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "flyOut" }));
    run(&mut s, "animation.timing", json!({ "index": 1, "trigger": ids[1] }));
    run(&mut s, "animation.add", json!({ "ids": [ids[0]], "effect": "spin", "duration": 700 }));
    run(&mut s, "animation.timing", json!({ "index": 1, "trigger": ids[0] }));
    run(&mut s, "edit.select", json!({ "ids": [ids[0]] }));
    (s, ids)
}

/// The animations of shape `id`, by effect: its duration, what starts it, and whether it has a sound
/// that the deck holds.
fn of(s: &mut Session, id: u64) -> Vec<(String, u64, Option<u64>, bool)> {
    let held: Vec<u64> = s.active().expect("a deck").doc.media.iter().filter(|m| !m.data.is_empty()).map(|m| u64::from(m.id.0)).collect();
    let animations = animations(s);
    let own = animations.iter().filter(|a| a["shape"].as_u64() == Some(id));
    let mut own: Vec<_> = own
        .map(|a| {
            let sound = a["sound"].as_u64().is_some_and(|sound| held.contains(&sound));
            (a["effect"].as_str().expect("a word").to_owned(), a["duration"].as_u64().expect("a time"), a["trigger"].as_u64(), sound)
        })
        .collect();
    own.sort();
    own
}

fn expected(itself: u64, second: Option<u64>) -> Vec<(String, u64, Option<u64>, bool)> {
    vec![("fade".into(), 500, None, true), ("flyOut".into(), 500, second, false), ("spin".into(), 700, Some(itself), false)]
}

#[test]
fn copied_objects_keep_their_animations() {
    let pasted = |s: &mut Session| run(s, "edit.paste", json!({}))["ids"][0].as_u64().expect("an id");
    // Duplicated: the copy's own click spins it, a click on the second one sends both away.
    let (mut s, ids) = animated();
    let copy = run(&mut s, "edit.duplicate", json!({}))["ids"][0].as_u64().expect("an id");
    assert_eq!(of(&mut s, copy), expected(copy, Some(ids[1])));
    assert_eq!(of(&mut s, ids[0]), expected(ids[0], Some(ids[1])), "the one copied has its own still");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(animations(&mut s).len(), 3, "gone with the copy, in one step");
    // Copied and pasted on the same slide, and on another.
    run(&mut s, "edit.select", json!({ "ids": [ids[0]] }));
    run(&mut s, "edit.copy", json!({}));
    let copy = pasted(&mut s);
    assert_eq!(of(&mut s, copy), expected(copy, Some(ids[1])));
    run(&mut s, "slide.new", json!({}));
    let copy = pasted(&mut s);
    assert_eq!(of(&mut s, copy), expected(copy, None), "what starts one is not on this slide: it plays in the slide's order");
    // Cut and pasted.
    let (mut s, ids) = animated();
    run(&mut s, "edit.cut", json!({}));
    assert!(animations(&mut s).is_empty());
    let copy = pasted(&mut s);
    assert_eq!(of(&mut s, copy), expected(copy, Some(ids[1])));
    // Into another presentation, with the sound.
    let (mut s, _) = animated();
    run(&mut s, "edit.copy", json!({}));
    run(&mut s, "file.new", json!({}));
    let copy = pasted(&mut s);
    assert_eq!(of(&mut s, copy), expected(copy, None));
    // A group's members keep theirs.
    let (mut s, ids) = animated();
    run(&mut s, "edit.select", json!({ "ids": ids }));
    let group = run(&mut s, "arrange.group", json!({}))["id"].as_u64().expect("a group");
    run(&mut s, "animation.add", json!({ "ids": [group], "effect": "pulse" }));
    let before = animations(&mut s).len();
    run(&mut s, "edit.duplicate", json!({ "ids": [group] }));
    assert_eq!(animations(&mut s).len(), 2 * before, "{:?}", animations(&mut s));
    // Dragged as a copy.
    let (mut s, ids) = animated();
    let at = |kind, x: f64, y: f64| PointerEvent { kind, x, y, mods: Mods { alt: true, ..Default::default() }, tol: 3.0 };
    for event in [at(PointerKind::Down, 100.0, 140.0), at(PointerKind::Drag, 130.0, 240.0), at(PointerKind::Up, 130.0, 240.0)] {
        s.pointer(event).expect("a drag");
    }
    let copy = u64::from(s.active().expect("a deck").selection.shapes[0].0);
    assert_ne!(copy, ids[0]);
    assert_eq!(of(&mut s, copy), expected(copy, Some(ids[1])));
}
