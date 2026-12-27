//! A clean session reads its saved file again without losing its undo history
//! (kition-sdk `KitDocument::reconcile_reread`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Reread.pptx";

fn texts(doc: &mut SlideDocument) -> Vec<String> {
    let seen = doc.execute("slide.inspect", json!({"index": 0})).unwrap();
    seen["shapes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|shape| shape["text"].as_str().map(str::to_owned))
        .filter(|text| text.starts_with("Mine") || text.starts_with("Theirs"))
        .collect()
}

fn id_of(doc: &mut SlideDocument, text: &str) -> Value {
    let seen = doc.execute("slide.inspect", json!({"index": 0})).unwrap();
    seen["shapes"].as_array().unwrap().iter().find(|shape| shape["text"] == text).unwrap()["toolId"].clone()
}

fn deck() -> Vec<u8> {
    let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
    doc.execute("textBox.insert", json!({"text": "Mine", "frame": {"x": 10, "y": 10, "width": 200, "height": 50}})).unwrap();
    doc.execute("textBox.insert", json!({"text": "Theirs", "frame": {"x": 10, "y": 100, "width": 200, "height": 50}})).unwrap();
    doc.save(Some(NAME)).unwrap()
}

/// The session's own saved edit stays undoable after another program's edit is read in, and its
/// undo keeps that edit.
#[test]
fn a_reread_keeps_the_sessions_undo_and_the_files_edit() {
    let mut live = SlideDocument::open(NAME, &deck()).unwrap();
    let mine = id_of(&mut live, "Mine");
    live.execute("text.set", json!({"id": mine, "text": "Mine edited"})).unwrap();
    let saved = live.save(Some(NAME)).unwrap();
    live.mark_saved();

    let mut other = SlideDocument::open(NAME, &saved).unwrap();
    let theirs = id_of(&mut other, "Theirs");
    other.execute("text.set", json!({"id": theirs, "text": "Theirs edited"})).unwrap();
    let mut fresh = SlideDocument::open(NAME, &other.save(Some(NAME)).unwrap()).unwrap();
    fresh.restore_editor_state(&live.editor_state()).unwrap();

    assert_eq!(live.reconcile_reread(&fresh), Ok(true));
    assert!(!live.dirty(), "the reread session holds what the file holds");
    assert_eq!(texts(&mut live), ["Mine edited", "Theirs edited"]);
    live.execute("edit.undo", json!({})).unwrap();
    assert_eq!(texts(&mut live), ["Mine", "Theirs edited"], "undo takes back the session's edit only");
}

/// A file saved again unchanged changes nothing and keeps the history.
#[test]
fn an_unchanged_reread_keeps_everything() {
    let mut live = SlideDocument::open(NAME, &deck()).unwrap();
    let mine = id_of(&mut live, "Mine");
    live.execute("text.set", json!({"id": mine, "text": "Mine edited"})).unwrap();
    let saved = live.save(Some(NAME)).unwrap();
    live.mark_saved();
    let fresh = SlideDocument::open(NAME, &saved).unwrap();
    assert_eq!(live.reconcile_reread(&fresh), Ok(true));
    assert_eq!(id_of(&mut live, "Mine edited"), mine, "identities survive the reread");
    live.execute("edit.undo", json!({})).unwrap();
    assert_eq!(texts(&mut live), ["Mine", "Theirs"]);
}

/// Regression (issue-kslide-entries-kept): a `.kslide` has entries beside its content, the pictures
/// packed with it among them. The next save writes those the file has now, also during a drag.
#[test]
fn a_kslide_read_again_is_saved_with_the_entries_it_has_now() {
    let name = "Reread.kslide";
    let entries = |bytes: &[u8]| kdm_model::kslide::read(bytes).unwrap().extra;
    let mut made = SlideDocument::create(name, 960, 540).unwrap();
    made.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 100, "y": 300, "width": 200, "height": 100}})).unwrap();
    let plain = made.save(Some(name)).unwrap();
    let first = kdm_model::kslide::with_packed_media(&plain, &[b"first"]).unwrap();
    let second = kdm_model::kslide::with_packed_media(&plain, &[b"first", b"second"]).unwrap();
    assert_eq!((entries(&first).len(), entries(&second).len()), (1, 2));

    // With nothing to undo, and with this session's own step.
    for edited in [false, true] {
        let mut live = SlideDocument::open(name, &first).unwrap();
        if edited {
            let shape = id_of_first(&mut live);
            live.execute("text.set", json!({"id": shape, "text": "Mine"})).unwrap();
            live.save(Some(name)).unwrap();
            live.mark_saved();
        }
        let mut fresh = SlideDocument::open(name, &second).unwrap();
        fresh.restore_editor_state(&live.editor_state()).unwrap();
        assert_eq!(live.reconcile_reread(&fresh), Ok(true), "edited: {edited}");
        assert_eq!(entries(&live.save(Some(name)).unwrap()), entries(&second), "edited: {edited}");

        // The canvas shows the first slide from (40, 40).
        for (action, x, y) in [(PointerAction::Down, 240.0, 390.0), (PointerAction::Drag, 340.0, 420.0)] {
            let mods = ToolMods::default();
            live.pointer(&ToolPointer { action, x, y, mods, pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 }).unwrap();
        }
        let during = live.save(Some(name)).unwrap();
        assert_ne!(kdm_model::kslide::read(&during).unwrap().content, kdm_model::kslide::read(&second).unwrap().content, "the drag so far");
        assert_eq!(entries(&during), entries(&second), "edited: {edited}, during a drag");
    }
}

fn id_of_first(doc: &mut SlideDocument) -> Value {
    let seen = doc.execute("slide.inspect", json!({"index": 0})).unwrap();
    seen["shapes"][0]["toolId"].clone()
}
