//! What an undo leaves: nothing unsaved when the presentation is again what was saved (engine contract
//! E4, KHP A53), and one step of the person's taken back alone, for a value another takes the place of
//! (E14b).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_kit::kdm::{Origin, OriginKind};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

/// A new presentation called `name` with one ellipse on its slide, saved.
fn deck(name: &str) -> (SlideDocument, Value) {
    let mut doc = SlideDocument::create(name, 960, 540).unwrap();
    let frame = json!({ "x": 100, "y": 100, "width": 120, "height": 80 });
    let id = doc.execute("shape.insert", json!({ "preset": "ellipse", "frame": frame })).unwrap()["id"].clone();
    save(&mut doc);
    (doc, id)
}

fn save(doc: &mut SlideDocument) {
    doc.save(None).unwrap();
    doc.mark_saved();
    assert!(!doc.dirty());
}

fn shapes(doc: &mut SlideDocument) -> Vec<Value> {
    doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap()["shapes"].as_array().unwrap().clone()
}

fn left(doc: &mut SlideDocument, id: &Value) -> f64 {
    let shape = shapes(doc).into_iter().find(|shape| &shape["id"] == id);
    shape.expect("the ellipse is on the slide")["frame"]["x"].as_f64().unwrap()
}

/// Moves the ellipse 10 pt to the right as `by`: one undo step.
fn nudge(doc: &mut SlideDocument, id: &Value, by: &Origin) {
    let (command, id) = match by.kind {
        OriginKind::Person => ("shape.move", id.clone()),
        _ => ("drawing.transform", shapes(doc).into_iter().find(|shape| &shape["id"] == id).unwrap()["toolId"].clone()),
    };
    doc.execute_as(command, json!({ "ids": [id], "dx": 10, "dy": 0 }), by).unwrap();
}

/// Inserts a square as `by`, an agent or a host: one undo step of its own, or none.
fn square(doc: &mut SlideDocument, by: &Origin) {
    let params = json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 400, "y": 300, "width": 40, "height": 40 } });
    doc.execute_as("drawing.insert", params, by).unwrap();
}

/// Regression (issue-failed-run-undo): a step an agent makes after a save and that is taken back, as
/// a failed call's are, leaves nothing unsaved, so the presentation stays open and the step before
/// the save is still the agent's to undo.
#[test]
fn an_undo_back_to_the_save_leaves_nothing_unsaved() {
    for name in ["Deck.kslide", "Deck.pptx"] {
        let ((mut doc, id), agent) = (deck(name), Origin::agent("agent:test"));
        nudge(&mut doc, &id, &agent);
        assert!(doc.dirty(), "{name}");
        save(&mut doc);

        nudge(&mut doc, &id, &agent);
        nudge(&mut doc, &id, &agent);
        assert!(doc.dirty(), "{name}");
        for _ in 0..2 {
            doc.execute_as("edit.undo", json!({}), &agent).unwrap();
        }
        assert_eq!(left(&mut doc, &id), 110.0, "{name}");
        assert!(!doc.dirty(), "{name}: the presentation is what its file holds");
        doc.execute_as("edit.redo", json!({}), &agent).unwrap();
        assert!(doc.dirty(), "{name}");
        doc.execute_as("edit.undo", json!({}), &agent).unwrap();
        assert!(!doc.dirty(), "{name}");
        doc.execute_as("edit.undo", json!({}), &agent).unwrap();
        assert_eq!(left(&mut doc, &id), 100.0, "{name}: the step before the save");
        assert!(doc.dirty(), "{name}: the file holds what was undone");
    }
}

/// Regression (issue-failed-run-undo): the bytes a save gave are what the file holds once the host says
/// so. Until then the file may hold them or what it held before, and after a save that failed it holds
/// that.
#[test]
fn a_save_counts_once_the_host_says_it_reached_the_file() {
    let person = Origin::person("person:local");
    for name in ["Deck.kslide", "Deck.pptx"] {
        let (mut doc, id) = deck(name);
        nudge(&mut doc, &id, &person);
        doc.save(None).unwrap();
        assert!(doc.dirty(), "{name}: the bytes are not in the file yet");
        doc.save_dropped();
        assert!(doc.dirty(), "{name}");
        doc.execute("edit.undo", json!({})).unwrap();
        assert!(!doc.dirty(), "{name}: the file holds the ellipse where it was");

        // The host answers after the undo.
        nudge(&mut doc, &id, &person);
        doc.save(None).unwrap();
        doc.execute("edit.undo", json!({})).unwrap();
        assert_eq!(left(&mut doc, &id), 100.0, "{name}");
        assert!(doc.dirty(), "{name}: the file may hold the ellipse moved");
        doc.mark_saved();
        assert!(doc.dirty(), "{name}: it does");
        doc.execute("edit.redo", json!({})).unwrap();
        assert_eq!(left(&mut doc, &id), 110.0, "{name}");
        assert!(!doc.dirty(), "{name}");

        // It never answers for one save, and the next one fails: the file may hold the first.
        nudge(&mut doc, &id, &person);
        doc.save(None).unwrap();
        nudge(&mut doc, &id, &person);
        doc.save(None).unwrap();
        doc.save_dropped();
        for _ in 0..2 {
            doc.execute("edit.undo", json!({})).unwrap();
        }
        assert_eq!(left(&mut doc, &id), 110.0, "{name}");
        assert!(doc.dirty(), "{name}: the file may hold the first of the two");
        save(&mut doc);
    }
}

/// Regression (issue-failed-run-undo): with neither the person's step nor the agent's left, the
/// presentation is what its file holds, whichever was made and undone first.
#[test]
fn undone_in_any_order_the_presentation_is_what_its_file_holds() {
    let (person, agent) = (Origin::person("person:local"), Origin::agent("agent:test"));
    for name in ["Deck.kslide", "Deck.pptx"] {
        for (made, undone) in [([&person, &agent], [&person, &agent]), ([&person, &agent], [&agent, &person]), ([&agent, &person], [&agent, &person])]
        {
            let (mut doc, id) = deck(name);
            for by in made {
                if by == &person {
                    nudge(&mut doc, &id, by);
                } else {
                    square(&mut doc, by);
                }
            }
            let what = format!("{name}: {made:?} undone {undone:?}");
            doc.execute_as("edit.undo", json!({}), undone[0]).unwrap();
            assert!(doc.dirty(), "{what}: one step is left");
            doc.execute_as("edit.undo", json!({}), undone[1]).unwrap();
            assert!(!doc.dirty(), "{what}");
            doc.execute_as("edit.redo", json!({}), undone[0]).unwrap();
            assert!(doc.dirty(), "{what}: one step is made again");
        }
    }
}

#[test]
fn the_last_value_of_an_edit_is_taken_back_alone() {
    for name in ["Deck.kslide", "Deck.pptx"] {
        let (mut doc, id) = deck(name);
        kition_kit::testing::check_take_back(
            &mut doc,
            |doc| doc.execute("shape.move", json!({ "ids": [id], "dx": 10, "dy": 0 })).map(|_| ()),
            |doc| doc.execute("shape.fill", json!({ "ids": [id], "color": {"rgb": "#cc0000"} })).map(|_| ()),
        )
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

/// What an agent and the host changed since the person's step stays when that is taken back, and
/// neither is a step of the person's. A step undone and redone is a new one.
#[test]
fn a_step_is_taken_back_under_what_others_changed_since() {
    let (mut doc, id) = deck("Deck.kslide");
    let (person, agent) = (Origin::person("person:local"), Origin::agent("agent:test"));
    nudge(&mut doc, &id, &person);
    let step = doc.undo_step().unwrap();
    assert!(step > 0);
    let count = shapes(&mut doc).len();
    for by in [&agent, &Origin::system("host")] {
        square(&mut doc, by);
    }
    assert_eq!(doc.undo_step(), Some(step), "neither is a step of the person's");
    assert!(doc.take_back_step(step).unwrap());
    assert_eq!(left(&mut doc, &id), 100.0);
    assert_eq!(shapes(&mut doc).len(), count + 2, "what they inserted stays");
    assert!(!doc.can_redo(), "nothing is left to redo");
    assert!(!doc.take_back_step(step).unwrap(), "only once");

    nudge(&mut doc, &id, &person);
    let made = doc.undo_step().unwrap();
    assert!(made > step);
    assert!(doc.undo().unwrap().0 && doc.redo().unwrap().0);
    assert!(doc.undo_step().unwrap() > made, "a redo makes a step of its own");
    assert!(!doc.take_back_step(made).unwrap());
    assert_eq!(left(&mut doc, &id), 110.0);
}
