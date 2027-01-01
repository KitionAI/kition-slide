//! Animations are named by their places in the slide's list (`index`, or `indices` for several):
//! an agent needs no selected shape for it, a place the slide has not is refused, and a change of
//! some holds those and nothing else of the slide.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::{CallContext, KitDocument};
use kition_slide_engine::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const COMMANDS: [(&str, &str); 5] = [
    ("animation.set", r#"{"effect": "wipe"}"#),
    ("animation.timing", r#"{"duration": 900}"#),
    ("animation.options", r#"{"textBuild": "byParagraph"}"#),
    ("animation.sound", r#"{"sound": "click"}"#),
    ("animation.remove", r#"{}"#),
];

/// Two slides, the second with a box that fades in, spins and fades out; nothing is selected.
fn deck() -> SlideDocument {
    let mut doc = SlideDocument::create("Places.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let made = doc.execute("textBox.insert", json!({ "frame": { "x": 10, "y": 10, "width": 200, "height": 50 }, "text": "Box" })).unwrap();
    for effect in ["fade", "spin", "fadeOut"] {
        doc.execute("animation.add", json!({ "ids": [made["id"]], "effect": effect })).unwrap();
    }
    doc.execute("edit.deselectAll", json!({})).unwrap();
    doc
}

fn on_the_second(doc: &mut SlideDocument) {
    doc.set_context(&serde_json::from_value::<CallContext>(json!({ "part": { "slide": 2 } })).unwrap()).unwrap();
}

fn with(params: &str, places: &Value) -> Value {
    let mut params: Value = serde_json::from_str(params).unwrap();
    params.as_object_mut().unwrap().extend(places.as_object().unwrap().clone());
    params
}

fn listed(doc: &mut SlideDocument) -> Vec<Value> {
    doc.execute("slide.go", json!({ "index": 1 })).unwrap();
    doc.execute("animation.get", json!({})).unwrap().as_array().unwrap().clone()
}

#[test]
fn an_agent_changes_animations_by_their_places() {
    for (command, params) in COMMANDS {
        for (places, changed) in [(json!({ "index": 1 }), vec![1]), (json!({ "indices": [2, 0] }), vec![0, 2])] {
            let mut doc = deck();
            let before = listed(&mut doc);
            on_the_second(&mut doc);
            let params = with(params, &places);
            doc.execute_as(command, params.clone(), &Origin::agent("agent")).unwrap_or_else(|error| panic!("{command} {params}: {error}"));
            let after = listed(&mut doc);
            if command == "animation.remove" {
                let left: Vec<&Value> = (0..3).filter(|at| !changed.contains(at)).map(|at| &before[at]).collect();
                assert_eq!(after.iter().collect::<Vec<_>>(), left, "{params}");
                continue;
            }
            assert_eq!(after.len(), 3, "{command} {params}");
            let differ: Vec<usize> = (0..3).filter(|at| after[*at] != before[*at]).collect();
            assert_eq!(differ, changed, "{command} {params}");
        }
    }
}

#[test]
fn a_change_by_places_holds_those_animations() {
    let doc = {
        let mut doc = deck();
        on_the_second(&mut doc);
        doc
    };
    for (command, params) in COMMANDS {
        let under = doc.under(command, &with(params, &json!({ "indices": [0, 2] }))).unwrap().unwrap();
        let windows: Vec<(String, usize, usize)> = under.within.iter().map(|w| (w.field.clone(), w.from, w.to)).collect();
        assert_eq!(windows, [("animations".to_owned(), 0, 1), ("animations".to_owned(), 2, 3)], "{command}");
        let fields: Vec<&String> = under.premises.iter().flat_map(|premise| premise.fields.iter().flatten()).collect();
        for held in ["animations.0", "animations.2"] {
            assert!(fields.iter().any(|field| *field == held), "{command} holds {held}: {fields:?}");
        }
        assert!(!fields.iter().any(|field| *field == "animations" || *field == "animations.1"), "{command}: {fields:?}");
        let error = doc.under(command, &with(params, &json!({ "indices": [0, 3] }))).unwrap_err();
        assert!(error.contains("no such animation"), "{command}: {error}");
    }
}
