//! Comment threads between two KDM states of one slide, driven as a host drives the
//! editor's engine (`SlideDocument`'s commands and contract 2 members): a commenter's changes touch
//! only comment objects (what a sync server takes from the `commenter` role, kition-sync 1.6).

use kition_kit::KitDocument;
use kition_kit::kdm::{ActorId, KdmState};
use kition_kit::session::KitModel;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Slide.kslide";

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A slide file with a shape on its first slide, and a second KDM state of it.
fn two_kdm_states() -> (SlideDocument, SlideDocument) {
    let mut a = SlideDocument::create(NAME, 0, 0).unwrap_or_else(|error| panic!("{error}"));
    run(&mut a, "shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 300, "width": 120, "height": 80}, "text": "box" }));
    let snapshot = a.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let blobs = a.blobs().unwrap_or_else(|error| panic!("{error}"));
    let b = SlideDocument::open_with_kdm_state(NAME, &[], &snapshot, &blobs).unwrap_or_else(|error| panic!("{error}"));
    assert!(b.has_kdm_state());
    (a, b)
}

fn send(from: &mut SlideDocument, to: &mut SlideDocument) {
    let since = to.version().unwrap_or_else(|error| panic!("{error}"));
    let changes = from.export_changes(&since).unwrap_or_else(|error| panic!("{error}"));
    to.add_blobs(&from.blobs_since(&since).unwrap_or_else(|error| panic!("{error}"))).unwrap_or_else(|error| panic!("{error}"));
    to.import_changes(&changes).unwrap_or_else(|error| panic!("{error}"));
}

fn sync(a: &mut SlideDocument, b: &mut SlideDocument) {
    for _ in 0..4 {
        send(a, b);
        send(b, a);
    }
    assert_eq!(a.version().ok(), b.version().ok(), "the KDM states converged");
}

/// The replicated state's hash, from a snapshot.
fn state_hash(doc: &mut SlideDocument) -> String {
    let snapshot = doc.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let kdm_state =
        KdmState::load(<kdm_model::SlideModel as KitModel>::schema(), &snapshot, ActorId::from_u64(40).unwrap_or_else(|_| panic!("actor")))
            .unwrap_or_else(|error| panic!("{error}"));
    kdm_state.state_hash().unwrap_or_else(|error| panic!("{error}"))
}

fn threads(doc: &mut SlideDocument) -> Vec<Value> {
    run(doc, "comment.list", json!({}))["threads"].as_array().cloned().unwrap_or_default()
}

#[test]
fn a_save_names_the_threads_of_deleted_slides() {
    for name in ["Slides.pptx", "Slides.kslide"] {
        let mut doc = SlideDocument::create(name, 0, 0).unwrap();
        run(&mut doc, "slide.new", json!({ "layout": "blank" }));
        let page = run(&mut doc, "file.inspect", json!({}))["slides"][1]["id"].clone();
        let thread = run(&mut doc, "comment.add", json!({ "anchor": { "page": page }, "body": "For this slide" }))["id"].clone();
        run(&mut doc, "slide.delete", json!({ "ids": [page] }));
        doc.save(Some(name)).unwrap();
        doc.mark_saved();
        run(&mut doc, "edit.undo", json!({}));
        let expected = if name.ends_with(".pptx") { json!([thread]) } else { json!([]) };
        assert_eq!(json!(doc.unheld_threads()), expected);
        doc.save(Some(name)).unwrap();
        assert!(doc.unheld_threads().is_empty());
    }
}

#[test]
fn comment_revision_follows_edits_and_anchors_across_kdm_states() {
    let (mut a, mut b) = two_kdm_states();
    let revision = |doc: &SlideDocument| doc.inspect().unwrap()["contentRevision"].as_u64().unwrap();
    let before = revision(&a);
    let peer_before = revision(&b);
    let shape = run(&mut a, "slide.inspect", json!({}))["shapes"].as_array().unwrap().last().unwrap()["id"].clone();
    run(&mut a, "edit.select", json!({ "ids": [shape] }));
    assert_eq!(revision(&a), before, "selection keeps the same threads and anchors");
    run(&mut a, "comment.add", json!({ "body": "Check here" }));
    let added = revision(&a);
    assert_ne!(added, before);
    run(&mut a, "shape.move", json!({ "ids": [shape], "dx": 20, "dy": 0 }));
    let moved = revision(&a);
    assert_ne!(moved, added, "the anchor moved");
    send(&mut a, &mut b);
    assert_ne!(revision(&b), peer_before, "a peer refreshes after an import");
    run(&mut a, "edit.undo", json!({}));
    assert_ne!(revision(&a), moved, "undo moved the anchor back");
}

#[test]
fn a_commenter_changes_only_comment_objects() {
    let (mut a, mut b) = two_kdm_states();
    let opened = run(&mut a, "comment.add", json!({ "body": "Please check", "author": "user:ann", "name": "Ann" }));
    let thread = opened["id"].as_str().unwrap_or_default().to_owned();
    sync(&mut a, &mut b);
    b.set_comment_only("user:bob");
    let base = b.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let since = b.version().unwrap_or_else(|error| panic!("{error}"));

    // Edits of the slides are refused, by command and by the engine tools.
    assert!(b.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 10, "y": 10, "width": 40, "height": 40} })).is_err());
    assert!(b.execute("slide.new", json!({})).is_err());
    // A press selects, as anyone's does; a drag from it changes nothing (D1, 2026-12-16). The
    // shape is at (100, 300) on the first slide, which the canvas shows from (40, 40): the press
    // is just inside its edge.
    let shape = run(&mut b, "slide.inspect", json!({ "index": 0, "select": false }))["shapes"].as_array().unwrap().last().unwrap()["id"].clone();
    let frame = |doc: &mut SlideDocument| run(doc, "shape.inspect", json!({ "id": shape }))["shape"]["frame"].clone();
    let before = frame(&mut b);
    let pointer =
        |action, x, y| ToolPointer { action, x, y, mods: ToolMods::default(), pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 };
    assert!(b.pointer(&pointer(PointerAction::Down, 144.0, 344.0)).is_ok());
    assert!(b.pointer(&pointer(PointerAction::Up, 144.0, 344.0)).is_ok());
    assert_eq!(b.editor_state()["selection"]["shapes"], json!([shape]), "the press selected the shape");
    let _ = b.pointer(&pointer(PointerAction::Down, 144.0, 344.0));
    let _ = b.pointer(&pointer(PointerAction::Drag, 194.0, 394.0));
    let _ = b.pointer(&pointer(PointerAction::Up, 194.0, 394.0));
    assert_eq!(frame(&mut b), before, "a commenter's drag moves nothing");
    assert!(KitTools::text(&mut b, "typed", 1.0).is_err());
    // Comments are not.
    run(&mut b, "comment.reply", json!({ "id": thread, "body": "Checked", "name": "Bob" }));
    run(&mut b, "comment.add", json!({ "body": "One more thing", "name": "Bob" }));
    run(&mut b, "comment.resolve", json!({ "id": thread }));
    assert!(!b.dirty(), "a commenter has nothing to save");

    // What B sends touches only CommentThread and Comment objects, and every comment B wrote
    // names B as its author.
    let changes = b.export_changes(&since).unwrap_or_else(|error| panic!("{error}"));
    let schema = <kdm_model::SlideModel as KitModel>::schema();
    let mut kdm_state =
        KdmState::load(schema.clone(), &base, ActorId::from_u64(41).unwrap_or_else(|_| panic!("actor"))).unwrap_or_else(|error| panic!("{error}"));
    let min = kdm_state.min_schema_version();
    let changed = kdm_state.import_changes(&changes).unwrap_or_else(|error| panic!("{error}"));
    assert!(!changed.is_empty());
    assert_eq!(kdm_state.min_schema_version(), min);
    for object in &changed {
        let ty = kdm_state.object_type(object).unwrap_or_else(|error| panic!("{object}: {error}"));
        assert!(ty == "CommentThread" || ty == "Comment", "the commenter's change touched {ty} {object}");
        if ty == "Comment" && kdm_state.text(object, "body").unwrap_or_default() != "Please check" {
            assert_eq!(kdm_state.get(object, "author").unwrap_or_default(), json!("user:bob"));
        }
    }
    sync(&mut a, &mut b);
    let listed = threads(&mut a);
    assert_eq!(listed.len(), 2);
    assert_eq!(state_hash(&mut a), state_hash(&mut b));
}

#[test]
fn ids_are_thread_and_comment_kdm_object_ids_and_only_those_forms_are_taken() {
    let (mut a, mut b) = two_kdm_states();
    let added = run(&mut a, "comment.add", json!({ "body": "Here", "author": "user:ann", "name": "Ann" }));
    let thread = added["id"].as_str().unwrap().to_owned();
    let head = threads(&mut a)[0]["comments"][0]["id"].as_str().unwrap().to_owned();
    let (bare, bare_head) =
        (thread.strip_prefix("thread:").unwrap_or_else(|| panic!("{added}")), head.strip_prefix("comment:").unwrap_or_else(|| panic!("{head}")));
    let reply = run(&mut a, "comment.reply", json!({ "id": thread, "body": "There", "author": "user:bob", "name": "Bob" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let listed = threads(&mut a);
    assert_eq!(listed[0]["id"], json!(thread));
    assert_eq!((listed[0]["comments"][0]["id"].clone(), listed[0]["comments"][1]["id"].clone()), (json!(head), json!(reply)));
    // The ids are the KDM objects', as a peer reads them.
    sync(&mut a, &mut b);
    let snapshot = b.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let schema = <kdm_model::SlideModel as KitModel>::schema();
    let kdm_state =
        KdmState::load(schema, &snapshot, ActorId::from_u64(43).unwrap_or_else(|_| panic!("actor"))).unwrap_or_else(|error| panic!("{error}"));
    let object = |id: &str| kition_kit::kdm::ObjectId::from_string(id);
    assert_eq!(kdm_state.object_type(&object(bare)).ok().as_deref(), Some("CommentThread"));
    assert_eq!(kdm_state.object_type(&object(bare_head)).ok().as_deref(), Some("Comment"));
    assert_eq!(kdm_state.object_type(&object(reply.trim_start_matches("comment:"))).ok().as_deref(), Some("Comment"));
    assert_eq!(threads(&mut b), threads(&mut a), "a peer lists the same ids");
    // A bare id, a place, or a comment's id where a thread's is asked names no thread; a bare id
    // or the thread's names no comment.
    for id in [json!(bare), json!("@0:0"), json!(head)] {
        assert!(a.execute("comment.resolve", json!({ "id": id })).is_err(), "{id} is no thread's id");
    }
    for comment in [json!(bare_head), json!(thread), json!(format!("{thread}:0"))] {
        assert!(a.execute("comment.edit", json!({ "id": comment, "body": "x" })).is_err(), "{comment} is no comment's id");
    }
    // By its ids the comment is edited, and the answers name them so.
    run(&mut a, "comment.edit", json!({ "id": head, "body": "Here, edited" }));
    assert_eq!(threads(&mut a)[0]["comments"][0]["body"], "Here, edited");
    let went = run(&mut a, "comment.goto", json!({ "id": thread }));
    assert_eq!(went["id"], json!(thread));
}
