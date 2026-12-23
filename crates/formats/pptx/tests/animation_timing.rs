//! Each parameter of `animation.timing` (`start`, `duration`, `delay`, `repeat`, `rewind`,
//! `trigger`), set alone, is what `animation.get` answers at once and after the deck is saved as
//! `.pptx` and opened again (problems-1223). Rewind was taken and lost: the timing tree says it with
//! the `fill` of the effect's time node, `remove` in place of `hold`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read;

use kition_slide_engine::Session;
use kition_slide_engine::cmd::base64_encode;
use serde_json::{Value, json};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A deck with two text boxes, the first of which fades in on a click; and the second one's id.
fn deck() -> (Session, Value) {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    let mut text = |text: &str, x: f64| {
        run(&mut s, "textBox.insert", json!({ "frame": { "x": x, "y": 40, "width": 200, "height": 60 }, "text": text }))["id"].clone()
    };
    let (one, two) = (text("One", 40.0), text("Two", 300.0));
    run(&mut s, "animation.add", json!({ "ids": [one], "effect": "fade", "start": "onClick", "duration": 500 }));
    (s, two)
}

fn effect(s: &mut Session) -> Value {
    let list = run(s, "animation.get", json!({}));
    assert_eq!(list.as_array().map(Vec::len), Some(1), "{list}");
    list[0].clone()
}

fn save(s: &Session) -> Vec<u8> {
    kition_slide_pptx::export(&s.doc().unwrap().doc).expect("export")
}

fn reopened(bytes: &[u8]) -> Session {
    let mut s = Session::new();
    run(&mut s, "file.openBytes", json!({ "name": "Deck.pptx", "data": base64_encode(bytes) }));
    s
}

fn slide_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut text = String::new();
    z.by_name("ppt/slides/slide1.xml").expect("slide1.xml").read_to_string(&mut text).expect("read");
    text
}

#[test]
fn every_timing_parameter_is_saved_in_a_pptx() {
    for (name, value) in [
        ("start", json!("withPrevious")),
        ("start", json!("afterPrevious")),
        ("duration", json!(900)),
        ("delay", json!(250)),
        ("repeat", json!(3)),
        ("repeat", json!("untilNextClick")),
        ("rewind", json!(true)),
        ("trigger", json!("the other box")),
    ] {
        let (mut s, other) = deck();
        let value = if name == "trigger" { other } else { value };
        let mut expected = effect(&mut s);
        assert_ne!(expected[name], value, "{name} is new");
        expected[name] = value.clone();
        let mut params = json!({ "index": 0 });
        params[name] = value.clone();
        run(&mut s, "animation.timing", params);
        assert_eq!(effect(&mut s), expected, "{name} {value}: at once");
        let mut again = reopened(&save(&s));
        assert_eq!(effect(&mut again), expected, "{name} {value}: saved and opened again");
    }
}

/// Rewind is taken off again too, from a file that has it.
#[test]
fn rewind_is_read_from_a_file_and_taken_off() {
    let (mut s, _) = deck();
    let holds = slide_xml(&save(&s));
    run(&mut s, "animation.timing", json!({ "index": 0, "rewind": true }));
    let bytes = save(&s);
    let rewinds = slide_xml(&bytes);
    assert_eq!((holds.matches(r#"fill="remove""#).count(), rewinds.matches(r#"fill="remove""#).count()), (0, 1), "{rewinds}");
    let mut again = reopened(&bytes);
    assert_eq!(slide_xml(&save(&again)), rewinds, "saved unchanged, the tree is the same");
    run(&mut again, "animation.timing", json!({ "index": 0, "rewind": false }));
    assert_eq!(effect(&mut again)["rewind"], false);
    assert_eq!(slide_xml(&save(&again)), holds);
}
