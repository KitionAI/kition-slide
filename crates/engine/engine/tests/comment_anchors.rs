//! Comment anchors (Kit UI protocol 2.6 section 7k): what the editor sends a host that keeps
//! comment threads (`comment.create`) and where it marks them again (`comment.place`), through
//! slide reorders, shape moves, deletions, undo, and another person's replica.

use kition_slide_engine::cmd::file::{open_slide_file, save_bytes};
use kition_slide_engine::{DocState, Session, find_command};
use serde_json::{Value, json};

/// Three blank slides; the second holds a rectangle with text and an ellipse, and is current.
fn session() -> Session {
    let mut s = Session::with_new();
    s.prefs.snap_to_grid = false;
    s.prefs.smart_guides = false;
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s.execute("slide.go", &json!({"index": 1})).unwrap();
    s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 200, "height": 80}, "text": "Northern lights"}))
        .unwrap();
    s.execute("shape.insert", &json!({"preset": "ellipse", "frame": {"x": 400, "y": 100, "width": 100, "height": 80}})).unwrap();
    s
}

/// The engine id of the shape whose text is `text` on the current slide.
fn shape_with(s: &mut Session, text: Option<&str>) -> u64 {
    let slide = s.execute("slide.inspect", &json!({})).unwrap();
    let shapes = slide["shapes"].as_array().unwrap();
    let found = shapes.iter().find(|shape| shape["text"].as_str().filter(|t| !t.is_empty()) == text).unwrap();
    found["id"].as_u64().unwrap()
}

fn place(s: &mut Session, anchor: &Value) -> Value {
    let placed = s.execute("comment.place", &json!({ "anchors": [anchor] })).unwrap();
    placed[0].clone()
}

fn ids(anchor: &Value) -> Vec<String> {
    anchor["ids"].as_array().unwrap().iter().map(|id| id.as_str().unwrap().to_owned()).collect()
}

/// The id of the slide at `at` (from 0), as commands take it.
fn slide_id(s: &Session, at: impl TryInto<usize>) -> String {
    let at: usize = at.try_into().unwrap_or(usize::MAX);
    kition_slide_engine::cmd::inspect::slide_tool_id(s.active().unwrap().doc.slides[at].id)
}

#[test]
fn a_shape_anchor_follows_its_shape_through_reorder_and_move() {
    let mut s = session();
    let rect = shape_with(&mut s, Some("Northern lights"));
    s.execute("edit.select", &json!({"ids": [rect]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    let list = ids(&anchor);
    assert_eq!(list.len(), 2, "the shape, then its slide: {anchor}");
    assert_eq!(anchor["page"], "1");
    assert!(anchor.get("range").is_none());
    assert!(list.iter().all(|id| id.parse::<u64>().is_err()), "object ids, not engine numbers: {list:?}");

    let at = place(&mut s, &anchor);
    assert_eq!((at["found"].as_bool(), at["slide"].as_u64()), (Some(true), Some(1)), "{at}");
    assert_eq!((at["frame"]["x"].as_f64(), at["frame"]["y"].as_f64(), at["frame"]["width"].as_f64()), (Some(100.0), Some(100.0), Some(200.0)));

    // The slide moves to the end: the anchor goes with it.
    s.execute("slide.move", &json!({"ids": [slide_id(&s, 1)], "to": 3})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["found"].as_bool(), at["slide"].as_u64()), (Some(true), Some(2)), "{at}");

    // The shape moves: its marker follows.
    s.execute("slide.go", &json!({"index": 2})).unwrap();
    let rect = shape_with(&mut s, Some("Northern lights"));
    s.execute("shape.move", &json!({"ids": [rect], "dx": 50, "dy": 30})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["frame"]["x"].as_f64(), at["frame"]["y"].as_f64()), (Some(150.0), Some(130.0)), "{at}");

    // Placed from any slide, not only the current one.
    s.execute("slide.go", &json!({"index": 0})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["slide"].as_u64(), at["frame"]["x"].as_f64()), (Some(2), Some(150.0)), "{at}");
}

#[test]
fn a_deleted_shape_leaves_its_thread_on_the_slide_and_undo_brings_it_back() {
    let mut s = session();
    let rect = shape_with(&mut s, Some("Northern lights"));
    s.execute("edit.select", &json!({"ids": [rect]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();

    s.execute("edit.delete", &json!({"ids": [rect]})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!(at["found"], false, "the commented shape is gone: {at}");
    assert_eq!((at["slide"].as_u64(), at["frame"].is_null()), (Some(1), true), "the thread stays on its slide: {at}");

    s.execute("edit.undo", &json!({})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["found"].as_bool(), at["slide"].as_u64(), at["frame"]["x"].as_f64()), (Some(true), Some(1), Some(100.0)), "{at}");

    // The slide goes: nothing is left to mark.
    s.execute("slide.delete", &json!({"ids": [slide_id(&s, 1)]})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["found"].as_bool(), at["slide"].is_null()), (Some(false), true), "{at}");
}

#[test]
fn several_shapes_mark_at_the_first_that_still_exists() {
    let mut s = session();
    s.execute("edit.selectAll", &json!({})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert_eq!(ids(&anchor).len(), 3, "two shapes and their slide: {anchor}");
    let first = shape_with(&mut s, Some("Northern lights"));
    s.execute("edit.delete", &json!({"ids": [first]})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["slide"].as_u64(), at["frame"]["x"].as_f64()), (Some(1), Some(400.0)), "the ellipse: {at}");
}

#[test]
fn selected_text_is_a_range_and_a_quote_in_its_shape() {
    let mut s = session();
    let rect = shape_with(&mut s, Some("Northern lights"));
    s.execute("text.edit", &json!({"id": rect})).unwrap();
    s.execute("text.select", &json!({"anchor": [0, 15], "caret": [0, 9]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert_eq!(anchor["range"], json!({"start": 9, "end": 15}), "{anchor}");
    assert_eq!(anchor["quote"], "lights");
    assert_eq!(ids(&anchor).len(), 2, "{anchor}");
    let at = place(&mut s, &anchor);
    assert_eq!((at["found"].as_bool(), at["frame"]["x"].as_f64()), (Some(true), Some(100.0)), "{at}");
}

#[test]
fn a_point_on_the_slide_is_kept_with_the_slide() {
    let mut s = session();
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({"x": 320.4, "y": 210})).unwrap();
    let list = ids(&anchor);
    assert_eq!(list.get(1).map(String::as_str), Some("pt:320,210"), "{anchor}");
    s.execute("slide.move", &json!({"ids": [slide_id(&s, 1)], "to": 1})).unwrap();
    let at = place(&mut s, &anchor);
    assert_eq!((at["found"].as_bool(), at["slide"].as_u64()), (Some(true), Some(0)), "{at}");
    assert_eq!(at["point"], json!({"x": 320.0, "y": 210.0}));

    // Nothing selected and no point: the slide.
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert_eq!(ids(&anchor).len(), 1, "{anchor}");
}

#[test]
fn another_persons_replica_places_the_same_anchor() {
    let mut a = session();
    let rect = shape_with(&mut a, Some("Northern lights"));
    a.execute("edit.select", &json!({"ids": [rect]})).unwrap();
    let anchor = a.execute("comment.anchor", &json!({})).unwrap();

    let mut b = Session::new();
    let blobs = a.blobs().unwrap();
    b.open_snapshot(&a.snapshot().unwrap(), blobs).unwrap();
    b.execute("slide.move", &json!({"ids": [slide_id(&b, 1)], "to": 1})).unwrap();
    let at = place(&mut b, &anchor);
    assert_eq!((at["found"].as_bool(), at["slide"].as_u64(), at["frame"]["x"].as_f64()), (Some(true), Some(0), Some(100.0)), "{at}");
}

#[test]
fn malformed_and_unknown_anchors_are_not_found() {
    let mut s = session();
    let placed = s.execute("comment.place", &json!({"anchors": [{"ids": ["no-such-object"]}, {"ids": []}, {}, "x"]})).unwrap();
    for at in placed.as_array().unwrap() {
        assert_eq!((at["found"].as_bool(), at["slide"].is_null()), (Some(false), true), "{at}");
    }
    assert_eq!(s.execute("comment.place", &json!({})).unwrap(), json!([]));
}

#[test]
fn placing_never_makes_the_replica_and_a_new_comment_does() {
    let mut s = Session::with_new();
    let placed = s.execute("comment.place", &json!({"anchors": [{"ids": ["x"]}]})).unwrap();
    assert_eq!(placed[0]["found"], false);
    assert!(s.kdm().is_none(), "placing anchors made a replica");
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert!(s.kdm().is_some());
    assert_eq!(place(&mut s, &anchor)["found"], true, "{anchor}");
}

#[test]
fn outside_the_slides_there_is_no_anchor() {
    let mut s = session();
    s.execute("view.slideMaster", &json!({})).unwrap();
    assert_eq!(s.execute("comment.anchor", &json!({})).unwrap(), Value::Null);
}

#[test]
fn document_anchors_work_without_a_replica_and_validate_points() {
    let mut s = Session::with_new();
    for invalid in [json!("unknown"), json!(true), Value::Null] {
        assert!(s.execute("comment.anchor", &json!({"space":invalid})).is_err());
        assert!(s.execute("comment.place", &json!({"space":invalid,"anchors":[]})).is_err());
    }
    let slide = s.execute("comment.anchor", &json!({"space": "document"})).unwrap();
    assert_eq!(slide, json!({"page": "0", "ids": [slide_id(&s, 0)]}));
    let point = s.execute("comment.anchor", &json!({"space": "document", "x": 12, "y": 20})).unwrap();
    assert_eq!(point["field"], "point");
    assert_eq!(point["ids"], slide["ids"]);
    let size = &s.active().unwrap().doc.slide_size;
    assert_eq!(point["point"], json!({"x": 12.0 / size.width, "y": 20.0 / size.height}));
    assert_eq!(s.execute("comment.anchor", &json!({"space": "document", "x": -1, "y": 20})).unwrap(), Value::Null);
    let anchors = json!([slide, point, {"page":"0"}, {"page":"0", "ids":slide["ids"], "field":"point", "point":{"x":0.5, "y":1.1}},
        {"ids":slide["ids"], "range":{"start":1,"end":2}}, {"ids":slide["ids"], "field":"point", "point":{"x":0,"y":0}, "range":{"start":1,"end":2}},
        {"page":"0", "field":"shape", "ids":["shape:missing"]}, {"page":"0", "ids":["1"]}, {"page":"0","ids":[]},
        {"page":"0","ids":[slide["ids"][0], slide["ids"][0]]}, {"page":"0","ids":[1]}, {"page":"0","field":"point","point":{"x":0,"y":0}}]);
    let placed = s.execute("comment.place", &json!({"space": "document", "anchors": anchors})).unwrap();
    assert_eq!(placed[0]["slide"], 0);
    assert_eq!(placed[1]["point"], json!({"x":12.0, "y":20.0}));
    for missing in &placed.as_array().unwrap()[2..] {
        assert_eq!(missing["found"], false);
        assert!(missing["slide"].is_null());
    }
    assert!(s.kdm().is_none());
}

#[test]
fn slide_and_point_anchors_follow_the_slide_across_edits_and_reopen() {
    let mut s = session();
    s.execute("slide.go", &json!({"index":1})).unwrap();
    let id = slide_id(&s, 1);
    let slide = s.execute("comment.anchor", &json!({"space":"document"})).unwrap();
    let point = s.execute("comment.anchor", &json!({"space":"document","x":12,"y":20})).unwrap();
    let query = json!({"space":"document","anchors":[slide,point]});
    let before = s.execute("comment.place", &query).unwrap();
    let slide_id = s.active().unwrap().doc.slides[1].id.0;
    let check = |s: &mut Session, index| {
        let placed = s.execute("comment.place", &query).unwrap();
        for at in placed.as_array().unwrap() {
            assert_eq!(at["slide"], index);
            assert_eq!(at["slideId"], slide_id);
        }
        assert_eq!(placed[1]["point"], before[1]["point"]);
    };
    s.execute("slide.new", &json!({"at":1})).unwrap();
    check(&mut s, 2);
    s.execute("slide.move", &json!({"ids":[id],"to":1})).unwrap();
    check(&mut s, 0);
    for at in before.as_array().unwrap() {
        assert_eq!(s.execute("slide.go", &json!({"id":at["slideId"]})).unwrap()["index"], 0);
    }
    for format in ["kslide", "pptx"] {
        let bytes = save_bytes(&s.active().unwrap().doc, format).unwrap();
        let doc = open_slide_file(&format!("test.{format}"), &bytes).unwrap();
        let mut reopened = Session::new();
        reopened.add_document(DocState::new(doc, None, "Test".into()));
        check(&mut reopened, 0);
    }
    s.execute("slide.delete", &json!({"ids":[id]})).unwrap();
    let missing = s.execute("comment.place", &query).unwrap();
    for at in missing.as_array().unwrap() {
        assert_eq!(at["found"], false);
        assert!(at["slide"].is_null());
    }
    s.execute("edit.undo", &json!({})).unwrap();
    check(&mut s, 0);
}

#[test]
fn document_picks_use_the_shape_tool_id_and_do_not_move_the_selection() {
    let mut s = session();
    let selected = s.execute("comment.anchor", &json!({"space": "document"})).unwrap();
    let shape = s.execute("comment.anchor", &json!({"space": "document", "x": 150, "y": 150})).unwrap();
    let slide = s.execute("slide.inspect", &json!({})).unwrap();
    assert_eq!(shape, json!({"page": "1", "field": "shape", "ids": [slide["shapes"][0]["toolId"]]}));
    assert_ne!(shape, selected);
    let blank = s.execute("comment.anchor", &json!({"space": "document", "x": 10, "y": 10})).unwrap();
    assert_eq!(blank["field"], "point");
    assert_eq!(s.execute("comment.anchor", &json!({"space": "document"})).unwrap(), selected);
    let mut range = shape.clone();
    range["range"] = json!({"start":1,"end":2});
    let before = s.execute("comment.place", &json!({"space": "document", "anchors": [shape, range]})).unwrap();
    assert_eq!(before[1]["found"], false);
    assert!(before[1]["slide"].is_null());
    s.execute("slide.move", &json!({"ids": [slide_id(&s, 1)], "to": 3})).unwrap();
    let placed = s.execute("comment.place", &json!({"space": "document", "anchors": [shape]})).unwrap();
    assert_eq!(placed[0]["slide"], 2);
    assert_eq!(placed[0]["frame"]["x"], 100.0);
    // A reorder between locating and navigating must not take the viewer to the former index.
    assert_eq!(placed[0]["slideId"], before[0]["slideId"]);
    assert_eq!(s.execute("slide.go", &json!({"id": before[0]["slideId"]})).unwrap()["index"], 2);
    let rect = shape_with(&mut s, Some("Northern lights"));
    s.execute("edit.select", &json!({"ids":[rect]})).unwrap();
    s.execute("edit.delete", &json!({})).unwrap();
    let gone = s.execute("comment.place", &json!({"space": "document", "anchors": [shape]})).unwrap();
    assert_eq!(gone[0]["found"], false);
    assert!(gone[0]["slide"].is_null());
}

#[test]
fn deleting_a_slide_or_section_cannot_discard_a_protected_thread() {
    let mut s = session();
    let annotated = slide_id(&s, 1);
    let other = slide_id(&s, 2);
    let section = s.execute("section.add", &json!({"name":"Review"})).unwrap();
    s.execute("comment.add", &json!({"body":"Keep this"})).unwrap();
    s.protect_file_comments();
    let version = s.version().unwrap();
    let original = s.execute("comment.list", &json!({})).unwrap();
    for (id, params) in [
        ("slide.delete", json!({"ids":[other, annotated]})),
        ("edit.delete", json!({"scope":"slides"})),
        ("section.remove", json!({"id":section["id"],"slides":true})),
    ] {
        assert!(s.execute(id, &params).unwrap_err().to_string().contains("read-only"));
        assert_eq!(s.version().unwrap(), version);
    }
    s.execute("section.remove", &json!({"id":section["id"]})).unwrap();
    s.execute("slide.delete", &json!({"ids":[other]})).unwrap();
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
}

#[test]
fn protected_file_threads_move_with_slides_but_are_not_copied() {
    let mut s = session();
    s.execute("comment.add", &json!({"body": "Keep this discussion"})).unwrap();
    let original = s.execute("comment.list", &json!({})).unwrap();
    let thread = &original[0]["id"];
    s.protect_file_comments();
    for (id, params) in [
        ("comment.add", json!({"body":"New"})),
        ("comment.reply", json!({"id":thread,"body":"A reply"})),
        ("comment.delete", json!({"all":true})),
        ("comment.resolve", json!({"id":thread})),
        ("comment.move", json!({"id":thread,"anchor":{"page":"0"}})),
        ("comment.edit", json!({"id":thread,"comment":original[0]["comments"][0]["id"],"body":"Edited"})),
    ] {
        assert!(s.execute(id, &params).unwrap_err().to_string().contains("read-only"));
    }
    s.execute("slide.duplicate", &json!({})).unwrap();
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
    s.execute("edit.undo", &json!({})).unwrap();
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
    s.execute("slide.go", &json!({"index":1})).unwrap();
    s.execute("edit.copy", &json!({"scope":"slides"})).unwrap();
    s.execute("edit.paste", &json!({})).unwrap();
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
    s.execute("slide.move", &json!({"ids":[slide_id(&s, 1)],"to":1})).unwrap();
    let moved = s.execute("comment.list", &json!({})).unwrap();
    assert_eq!(moved[0]["anchor"]["page"], "0");
    assert_eq!(moved[0]["comments"][0]["body"], "Keep this discussion");
    assert_eq!(moved[0]["anchor"]["frame"], original[0]["anchor"]["frame"]);
}

#[test]
fn a_protected_slide_refuses_cut_before_replacing_the_clipboard() {
    let mut s = session();
    s.execute("comment.add", &json!({"body":"Keep this discussion"})).unwrap();
    s.protect_file_comments();
    let original = s.execute("comment.list", &json!({})).unwrap();
    s.execute("slide.go", &json!({"index":0})).unwrap();
    s.execute("edit.copy", &json!({})).unwrap();
    let copied = s.clipboard.slides.clone();
    assert_eq!(copied.len(), 1);
    let cut = find_command("edit.cut").unwrap();
    for selection in [json!([1]), json!([1, 2])] {
        s.execute("slide.selectSlides", &json!({"indices":selection})).unwrap();
        assert!(cut.availability(&s).unwrap_err().contains("read-only"));
        let version = s.version().unwrap();
        for params in [json!({}), json!({"scope":"slides"})] {
            assert!(s.execute("edit.cut", &params).unwrap_err().to_string().contains("read-only"));
            assert_eq!(s.clipboard.slides, copied);
            assert_eq!(s.version().unwrap(), version);
            assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
        }
    }
    s.execute("slide.go", &json!({"index":2})).unwrap();
    cut.availability(&s).unwrap();
    s.execute("edit.cut", &json!({})).unwrap();
    assert_eq!(s.active().unwrap().doc.slides.len(), 2);
    s.execute("edit.paste", &json!({})).unwrap();
    assert_eq!(s.active().unwrap().doc.slides.len(), 3);
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
}

#[test]
fn protection_excludes_threads_copied_earlier_and_still_allows_shape_cuts() {
    let mut s = session();
    s.execute("comment.add", &json!({"body":"Old thread"})).unwrap();
    s.execute("edit.copy", &json!({"scope":"slides"})).unwrap();
    assert_eq!(s.clipboard.slides[0].comments.len(), 1);
    s.execute("comment.delete", &json!({"all":true})).unwrap();
    s.execute("comment.add", &json!({"body":"Current thread"})).unwrap();
    s.protect_file_comments();
    let original = s.execute("comment.list", &json!({})).unwrap();
    s.execute("edit.paste", &json!({})).unwrap();
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
    s.execute("slide.go", &json!({"index":1})).unwrap();
    let rect = shape_with(&mut s, Some("Northern lights"));
    s.execute("edit.cut", &json!({"id":rect})).unwrap();
    assert_eq!(s.clipboard.shapes.len(), 1);
    assert_eq!(s.execute("comment.list", &json!({})).unwrap(), original);
}
