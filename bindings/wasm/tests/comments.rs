//! Comment threads between two replicas of one slide, driven as a host drives the
//! editor's engine (`SlideDocument`'s commands and contract 2 members): a commenter's changes touch
//! only comment objects (what a sync server takes from the `commenter` role, kition-sync 1.6).

use kition_kit::KitDocument;
use kition_kit::kdm::{ActorId, Replica};
use kition_kit::session::KitModel;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Slide.kslide";

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A slide file with a shape on its first slide, and a second replica of it.
fn two_replicas() -> (SlideDocument, SlideDocument) {
    let mut a = SlideDocument::create(NAME, 0, 0).unwrap_or_else(|error| panic!("{error}"));
    run(&mut a, "shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 300, "width": 120, "height": 80}, "text": "box" }));
    let snapshot = a.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let blobs = a.blobs().unwrap_or_else(|error| panic!("{error}"));
    let b = SlideDocument::open_with_replica(NAME, &[], &snapshot, &blobs).unwrap_or_else(|error| panic!("{error}"));
    assert!(b.has_replica());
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
    assert_eq!(a.version().ok(), b.version().ok(), "the replicas converged");
}

/// The replicated state's hash, from a snapshot.
fn state_hash(doc: &mut SlideDocument) -> String {
    let snapshot = doc.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let replica = Replica::load(<kdm_model::SlideModel as KitModel>::schema(), &snapshot, ActorId::from_u64(40).unwrap_or_else(|_| panic!("actor")))
        .unwrap_or_else(|error| panic!("{error}"));
    replica.state_hash().unwrap_or_else(|error| panic!("{error}"))
}

fn threads(doc: &mut SlideDocument) -> Vec<Value> {
    run(doc, "comment.list", json!({})).as_array().cloned().unwrap_or_default()
}

#[test]
fn comment_revision_follows_edits_and_anchors_across_replicas() {
    let (mut a, mut b) = two_replicas();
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
    let (mut a, mut b) = two_replicas();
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
    let mut replica =
        Replica::load(schema.clone(), &base, ActorId::from_u64(41).unwrap_or_else(|_| panic!("actor"))).unwrap_or_else(|error| panic!("{error}"));
    let min = replica.min_schema_version();
    let changed = replica.import_changes(&changes).unwrap_or_else(|error| panic!("{error}"));
    assert!(!changed.is_empty());
    assert_eq!(replica.min_schema_version(), min);
    for object in &changed {
        let ty = replica.object_type(object).unwrap_or_else(|error| panic!("{object}: {error}"));
        assert!(ty == "CommentThread" || ty == "Comment", "the commenter's change touched {ty} {object}");
        if ty == "Comment" && replica.text(object, "body").unwrap_or_default() != "Please check" {
            assert_eq!(replica.get(object, "author").unwrap_or_default(), json!("user:bob"));
        }
    }
    sync(&mut a, &mut b);
    let listed = threads(&mut a);
    assert_eq!(listed.len(), 2);
    assert_eq!(state_hash(&mut a), state_hash(&mut b));
}
