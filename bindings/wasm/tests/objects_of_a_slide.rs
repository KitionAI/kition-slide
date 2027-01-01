//! `drawing.describe` without `ids` is of the slide the call is on. Its answer says which, in the form
//! the tools list: an agent that named no slide does not take the objects of the one that happens to
//! be current, or its having none, for those of another.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::dispatch::in_page;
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

/// Three slides, a text box on the first and the last, the first current; the slides' ids, and those
/// of the two boxes.
fn deck() -> (SlideDocument, Vec<Value>, [Value; 2]) {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    doc.execute("slide.layout", json!({ "layout": "blank" })).unwrap();
    for slide in 0..3 {
        if slide > 0 {
            doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
        }
        if slide != 1 {
            doc.execute("textBox.insert", json!({ "frame": { "x": 10, "y": 10, "width": 200, "height": 50 }, "text": "Box" })).unwrap();
        }
    }
    let slides: Vec<Value> = (0..3).map(|index| doc.execute("slide.inspect", json!({ "index": index, "select": false })).unwrap()).collect();
    doc.execute("slide.go", json!({ "index": 0 })).unwrap();
    let boxes = [0, 2].map(|index: usize| slides[index]["shapes"][0]["toolId"].clone());
    (doc, slides.iter().map(|slide| slide["id"].clone()).collect(), boxes)
}

/// The slide an answer names, and the ids of its objects.
fn read(answer: &Value) -> (Value, Vec<Value>) {
    (answer["slide"].clone(), answer["objects"].as_array().unwrap().iter().map(|object| object["id"].clone()).collect())
}

fn describe(doc: &mut SlideDocument, params: Value) -> Value {
    doc.execute_as("drawing.describe", params, &agent()).unwrap()
}

#[test]
fn a_read_of_a_whole_slide_says_which_slide_it_is_of() {
    let (mut doc, slides, [first, last]) = deck();
    assert!(slides[0].as_str().is_some_and(|id| id.starts_with("slide:")), "{slides:?}");
    assert_eq!(read(&describe(&mut doc, json!({}))), (slides[0].clone(), vec![first]), "no slide is named");
    // By the run's target, by the shapes of a step's `on`, and on the slide the call made.
    for (named, slide, objects) in [
        (json!({ "part": { "slide": 2 } }), &slides[1], vec![]),
        (json!({ "part": { "slide": 3 } }), &slides[2], vec![last.clone()]),
        (json!({ "on": [last] }), &slides[2], vec![last.clone()]),
    ] {
        doc.set_context(&context(named.clone())).unwrap();
        assert_eq!(read(&describe(&mut doc, json!({}))), (slide.clone(), objects), "{named}");
    }
    let made = doc.execute_as("slide.new", json!({ "layout": "blank" }), &agent()).unwrap();
    let (slide, objects) = read(&describe(&mut doc, json!({})));
    assert!(!slides.contains(&slide) && slide.is_string() && objects.is_empty(), "{slide}, made: {made}");
    // A host's step through the tools is answered as an agent's.
    let host = Origin::system("host");
    let hosts = in_page(host.kind, true, || doc.execute_as("drawing.describe", json!({}), &host)).unwrap();
    assert_eq!(read(&hosts), (slide, objects));
}

/// Where the person is in Slide Master view, what is read is a layout's or a master's, and no slide's.
#[test]
fn a_read_in_slide_master_view_names_no_slide() {
    let (mut doc, _, _) = deck();
    doc.execute("view.slideMaster", json!({ "master": 0, "layout": null })).unwrap();
    assert!(describe(&mut doc, json!({})).get("slide").is_none());
    // A call that names a slide reads that one.
    doc.set_context(&context(json!({ "part": { "slide": 1 } }))).unwrap();
    assert!(describe(&mut doc, json!({}))["slide"].is_string());
}

/// Shapes named by their ids may be of several slides; the editor knows which slide it is on.
#[test]
fn a_read_of_named_shapes_and_the_editors_name_no_slide() {
    let (mut doc, _, [first, last]) = deck();
    let both = describe(&mut doc, json!({ "ids": [last, first] }));
    assert_eq!(read(&both), (Value::Null, vec![last.clone(), first]));
    assert_eq!(read(&describe(&mut doc, json!({ "ids": [last] }))).0, Value::Null);
    assert!(doc.execute("drawing.describe", json!({})).unwrap().get("slide").is_none());
}
