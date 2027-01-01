//! A host's change (`origin: "system"`) is in no undo history, so its `edit.undo` and `edit.redo` have
//! no step of its own: without a `scope` they are refused, and the person's steps and the agents' stay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::dispatch::in_page;
use kition_kit::kdm::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

/// Who makes a shape in these tests, and where theirs is.
const PLACES: [(&str, f64); 3] = [("person", 41.0), ("agent", 241.0), ("host", 441.0)];

/// Inserts the shape of `name`, as `by`.
fn insert(doc: &mut SlideDocument, name: &str, by: &Origin) {
    let x = PLACES.iter().find(|(who, _)| *who == name).unwrap().1;
    let params = json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": x, "y": 40, "width": 72, "height": 36 } });
    doc.execute_as("drawing.insert", params, by).unwrap();
}

/// Whose shapes are on the slide.
fn names(doc: &mut SlideDocument) -> Vec<&'static str> {
    let slide = doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap();
    let at: Vec<f64> = slide["shapes"].as_array().unwrap().iter().filter_map(|shape| shape["frame"]["x"].as_f64()).collect();
    PLACES.iter().filter(|(_, x)| at.contains(x)).map(|(who, _)| *who).collect()
}

/// A presentation with a step of the person's, one of an agent's and a change of the host's.
fn edited(host: &Origin) -> SlideDocument {
    let mut doc = SlideDocument::create("Review.pptx", 960, 540).unwrap();
    insert(&mut doc, "person", &Origin::new(kition_kit::kdm::OriginKind::Person, "user:a"));
    insert(&mut doc, "agent", &Origin::agent("agent"));
    insert(&mut doc, "host", host);
    assert_eq!(names(&mut doc), ["person", "agent", "host"]);
    doc
}

/// `command` as the host's own call in the page, or its step through the tools.
fn hosts(doc: &mut SlideDocument, command: &str, params: Value, host: &Origin, published: bool) -> Result<Value, String> {
    in_page(host.kind, published, || doc.execute_as(command, params, host))
}

// regressions/issue-host-undoes-the-person
#[test]
fn a_hosts_undo_and_redo_leave_everybodys_steps() {
    let host = Origin::system("sync");
    for published in [false, true] {
        let mut doc = edited(&host);
        let before = doc.revision();
        let refused = hosts(&mut doc, "edit.undo", json!({}), &host, published).unwrap_err();
        assert!(refused.contains("no undo history") && refused.contains("`scope`"), "{refused}");
        assert_eq!((names(&mut doc), doc.revision()), (vec!["person", "agent", "host"], before));

        // The person's own Undo and Redo work on, and keep what the others changed.
        assert!(doc.undo().unwrap().0);
        assert_eq!(names(&mut doc), ["agent", "host"]);
        let refused = hosts(&mut doc, "edit.redo", json!({}), &host, published).unwrap_err();
        assert!(refused.contains("no undo history") && refused.contains("`scope`"), "{refused}");
        assert_eq!(names(&mut doc), ["agent", "host"]);
        assert!(doc.can_redo() && doc.redo().unwrap().0);
        assert_eq!(names(&mut doc).len(), 3);
    }
}

/// An application with an Undo button of its own says whose step it takes back.
#[test]
fn a_host_that_names_the_scope_takes_that_ones_step() {
    let host = Origin::system("sync");
    for (scope, left) in [("person", ["agent", "host"]), ("agent", ["person", "host"])] {
        let mut doc = edited(&host);
        hosts(&mut doc, "edit.undo", json!({ "scope": scope }), &host, false).unwrap();
        assert_eq!(names(&mut doc), left, "{scope}");
        hosts(&mut doc, "edit.redo", json!({ "scope": scope }), &host, false).unwrap();
        assert_eq!(names(&mut doc).len(), 3, "{scope}");
    }
}
