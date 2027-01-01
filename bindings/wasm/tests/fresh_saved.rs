//! A document created and never saved is the document its first save opens as.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::kdm::reread;
use kition_kit::session::model::{Exchange, KdmStatePort};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn state(doc: &mut SlideDocument) -> Value {
    Exchange::new().kdm_state(doc).unwrap().state_json().unwrap()
}

/// One line per object and field that differs.
fn differences(doc: &mut SlideDocument, name: &str) -> Vec<String> {
    let memory = state(doc);
    let saved = state(&mut SlideDocument::open(name, &doc.save(Some(name)).unwrap()).unwrap());
    let diff = reread::diff_paired(&doc.model_schema(), &memory, &saved).to_json();
    let mut out = Vec::new();
    for list in ["created", "changed", "moved", "deleted"] {
        for entry in diff[list].as_array().into_iter().flatten() {
            match entry["edits"].as_array().filter(|edits| !edits.is_empty()) {
                Some(edits) => {
                    for edit in edits {
                        let text = |value: &Value| value.to_string().chars().take(160).collect::<String>();
                        out.push(format!(
                            "{list} {} {} {}: {} -> {}",
                            entry["id"],
                            entry["type"],
                            edit["field"],
                            text(&edit["before"]),
                            text(&edit["after"])
                        ));
                    }
                }
                None => out.push(format!("{list} {} {}", entry["id"], entry["type"])),
            }
        }
    }
    out
}

#[test]
fn a_fresh_document_is_what_its_first_save_opens_as() {
    for name in ["Fresh.pptx", "Fresh.kslide"] {
        let mut doc = SlideDocument::create(name, 960, 540).unwrap();
        let found = differences(&mut doc, name);
        assert!(found.is_empty(), "{name}: {} differences:\n{}", found.len(), found.join("\n"));
        doc.execute("textBox.insert", json!({"text": "Fresh", "frame": {"x": 10, "y": 10, "width": 200, "height": 50}})).unwrap();
        doc.execute("slide.new", json!({"layout": "titleAndContent", "title": "Second", "body": "Body"})).unwrap();
        let found = differences(&mut doc, name);
        assert!(found.is_empty(), "{name} after edits: {} differences:\n{}", found.len(), found.join("\n"));
    }
}

/// regressions/issue-new-slides-size: the size a host names is the size of the slides, before the
/// first save and after it, and the document starts there: nothing to undo, nothing unsaved of it.
#[test]
fn new_slides_have_the_size_that_was_asked_for() {
    let size = |doc: &mut SlideDocument| doc.execute("file.inspect", json!({})).unwrap()["slideSize"].clone();
    for name in ["Fresh.pptx", "Fresh.kslide"] {
        for (width, height) in [(1280, 720), (720, 540), (595, 842), (72, 4032)] {
            let mut doc = SlideDocument::create(name, width, height).unwrap();
            assert!(doc.summary().ends_with(&format!("{width} × {height} pt")), "{name}: {}", doc.summary());
            let undo = doc.commands().into_iter().find(|command| command.id == "edit.undo").unwrap();
            assert!(!undo.enabled, "{name}: the size is no step to take back");
            let found = differences(&mut doc, name);
            assert!(found.is_empty(), "{name} {width} × {height}: {} differences:\n{}", found.len(), found.join("\n"));
            let saved = doc.save(Some(name)).unwrap();
            let mut reopened = SlideDocument::open(name, &saved).unwrap();
            assert_eq!(size(&mut reopened), size(&mut doc), "{name}");
            assert!(reopened.summary().ends_with(&format!("{width} × {height} pt")), "{name}: {}", reopened.summary());
        }
        // No size named, and the document a host makes only to list the commands: 16:9.
        for (width, height) in [(0, 0), (64, 64), (960, 540)] {
            let doc = SlideDocument::create(name, width, height).unwrap();
            assert!(doc.summary().ends_with("960 × 540 pt"), "{name}: {}", doc.summary());
        }
        // A size no slide has is refused with the sizes there are, not made into another one.
        for (width, height) in [(50, 540), (960, 4033), (0, 540)] {
            let refused = SlideDocument::create(name, width, height).err().unwrap();
            assert!(refused.contains(&format!("{width} × {height} pt")) && refused.contains("72 to 4032"), "{refused}");
        }
    }
}
