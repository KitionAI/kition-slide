//! An agent's `animation.get` is of the slide its call names, or of the one the call made: its
//! answer does not say which slide it is of, so a call that names none of several is refused
//! instead of answering for the slide that happens to be current.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::dispatch::{Role, in_published_form};
use kition_kit::{CallContext, KitDocument};
use kition_slide_engine::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn agent() -> Origin {
    Origin::agent("agent")
}

fn context(value: Value) -> CallContext {
    serde_json::from_value(value).unwrap()
}

/// `count` slides, a fade of 600 ms on a box of the last, the first slide current, and the last
/// slide's id and its box's.
fn deck(count: usize) -> (SlideDocument, Value, Value) {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    for _ in 1..count {
        doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    }
    let made = doc.execute("textBox.insert", json!({ "frame": { "x": 10, "y": 10, "width": 200, "height": 50 }, "text": "Box" })).unwrap();
    doc.execute("animation.add", json!({ "ids": [made["id"]], "effect": "fade", "duration": 600 })).unwrap();
    let last = doc.execute("slide.inspect", json!({ "index": count - 1, "select": false })).unwrap();
    let shapes = last["shapes"].as_array().unwrap();
    let shape = shapes.iter().find(|shape| shape["id"] == made["id"]).unwrap()["toolId"].clone();
    doc.execute("slide.go", json!({ "index": 0 })).unwrap();
    (doc, last["id"].clone(), shape)
}

fn get(doc: &mut SlideDocument, params: Value) -> Result<Value, String> {
    doc.execute_as("animation.get", params, &agent())
}

#[test]
fn a_call_that_names_no_slide_of_several_is_refused() {
    let (mut doc, last, shape) = deck(3);
    let before = (doc.revision(), doc.editor_state());
    for params in [json!({}), json!({ "id": null })] {
        let refused = get(&mut doc, params).unwrap_err();
        for says in ["has not named a slide", "has 3", "`id`", "`target`", "slide:257"] {
            assert!(refused.contains(says), "{says}: {refused}");
        }
    }
    assert_eq!((doc.revision(), doc.editor_state()), before);
    let named = get(&mut doc, json!({ "id": last })).unwrap();
    assert_eq!((named[0]["shape"].clone(), named[0]["effect"].clone(), named[0]["duration"].clone()), (shape, json!("fade"), json!(600)));
    // The editor shows the animations of the slide it is on.
    assert_eq!(doc.execute("animation.get", json!({})).unwrap(), json!([]));
}

#[test]
fn a_call_with_a_target_is_answered_of_that_slide_until_it_ends() {
    let (mut doc, last, shape) = deck(3);
    let person = doc.editor_state();
    for named in [json!({ "part": { "slide": 3 } }), json!({ "on": [shape] })] {
        doc.set_context(&context(named.clone())).unwrap();
        assert_eq!(get(&mut doc, json!({})).unwrap()[0]["shape"], shape, "{named}");
        // The next step of the call, whose state the host may have kept in between.
        doc.set_context(&CallContext::default()).unwrap();
        let between = doc.editor_state();
        doc.restore_editor_state(&between).unwrap();
        assert_eq!(get(&mut doc, json!({})).unwrap()[0]["shape"], shape, "{named}");
        // The call ends: the next one names its own slide.
        doc.restore_editor_state(&person).unwrap();
        assert_eq!(doc.editor_state(), person);
        assert!(get(&mut doc, json!({})).is_err(), "{named}");
    }
    // A slide without animations that the call names has none.
    let first = doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap()["id"].clone();
    assert_ne!(first, last);
    assert_eq!(get(&mut doc, json!({ "id": first })).unwrap(), json!([]));
}

#[test]
fn a_call_reads_the_slide_it_made() {
    let (mut doc, last, shape) = deck(2);
    doc.execute_as("slide.new", json!({ "layout": "blank" }), &agent()).unwrap();
    assert_eq!(get(&mut doc, json!({})).unwrap(), json!([]));
    let drawn = json!({ "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": { "x": 10, "y": 10, "width": 90, "height": 50 } });
    let id = doc.execute_as("drawing.insert", drawn, &agent()).unwrap()["id"].clone();
    doc.execute_as("animation.add", json!({ "ids": [id], "effect": "wipe" }), &agent()).unwrap();
    assert_eq!(get(&mut doc, json!({})).unwrap()[0]["shape"], id);

    // A copy of the slide the call is on.
    doc.set_context(&context(json!({ "part": { "id": last } }))).unwrap();
    doc.execute_as("slide.duplicate", json!({}), &agent()).unwrap();
    let copied = get(&mut doc, json!({})).unwrap();
    assert_eq!(copied[0]["effect"], "fade");
    assert_ne!(copied[0]["shape"], shape);
}

/// The slide that is current after the one the call named or made is gone is one it did not name.
#[test]
fn a_call_whose_slide_is_gone_has_named_none() {
    let (mut doc, _, _) = deck(2);
    doc.execute("slide.go", json!({ "index": 1 })).unwrap();
    doc.execute_as("slide.new", json!({ "layout": "blank" }), &agent()).unwrap();
    assert!(get(&mut doc, json!({})).is_ok());
    doc.execute_as("edit.undo", json!({}), &agent()).unwrap();
    assert!(get(&mut doc, json!({})).unwrap_err().contains("has not named a slide"));

    let (mut three, _, _) = deck(3);
    let second = three.execute("slide.inspect", json!({ "index": 1, "select": false })).unwrap()["id"].clone();
    three.set_context(&context(json!({ "part": { "id": second } }))).unwrap();
    assert_eq!(get(&mut three, json!({})).unwrap(), json!([]));
    three.execute_as("slide.delete", json!({ "ids": [second] }), &agent()).unwrap();
    assert!(get(&mut three, json!({})).unwrap_err().contains("has not named a slide"));

    // Copying another slide moves them along: whichever is at the place of the current one then, the
    // copy too, the call has not gone to it.
    let first = doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap()["id"].clone();
    doc.execute_as("slide.duplicate", json!({ "ids": [first] }), &agent()).unwrap();
    assert!(get(&mut doc, json!({})).unwrap_err().contains("has not named a slide"));
}

/// A slide the person made in the open editor is not one an agent's call has named.
#[test]
fn a_slide_the_person_made_is_not_the_calls() {
    let (mut doc, _, _) = deck(2);
    doc.execute_as("slide.new", json!({ "layout": "blank" }), &Origin::person("person")).unwrap();
    assert!(get(&mut doc, json!({})).unwrap_err().contains("has not named a slide"));
}

/// A host's step through the tools is in the form an agent's is; the editor's own is not.
#[test]
fn a_hosts_call_through_the_tools_names_its_slide_too() {
    let (mut doc, last, shape) = deck(2);
    let host = Origin::system("host");
    let refused = in_published_form(Role::System, || doc.execute_as("animation.get", json!({}), &host)).unwrap_err();
    assert!(refused.contains("has not named a slide"), "{refused}");
    let named = in_published_form(Role::System, || doc.execute_as("animation.get", json!({ "id": last }), &host)).unwrap();
    assert_eq!(named.as_array().map(Vec::len), Some(1), "{shape}: {named}");
    assert_eq!(doc.execute_as("animation.get", json!({}), &host).unwrap(), json!([]));
}

#[test]
fn a_presentation_of_one_slide_needs_no_name_for_it() {
    let (mut doc, _, shape) = deck(1);
    assert_eq!(get(&mut doc, json!({})).unwrap()[0]["shape"], shape);
}
