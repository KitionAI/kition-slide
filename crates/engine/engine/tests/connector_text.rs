//! A connector holds no text: a file has no place for it, so no command puts text on one, and a line that
//! has text stays a line.

use kition_slide_engine::{Mods, PointerEvent, PointerKind, Session, cmd::file};
use kition_slide_model::{Shape, ShapeId, ShapeKind};
use serde_json::{Value, json};

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

fn refused(s: &mut Session, command: &str, params: Value) -> String {
    let before = s.active().unwrap().doc.clone();
    let error = s.execute(command, &params).map(|answer| panic!("{command} {params}: {answer}")).unwrap_err().to_string();
    assert!(before == s.active().unwrap().doc, "{command} {params} changed the presentation");
    error
}

fn insert(s: &mut Session, preset: &str, x: f64) -> u64 {
    run(s, "shape.insert", json!({"preset": preset, "frame": {"x": x, "y": 100, "width": 100, "height": 60}}))["id"].as_u64().unwrap()
}

fn shape(s: &Session, id: u64) -> Shape {
    s.doc().unwrap().shape(ShapeId(id as u32)).unwrap().clone()
}

fn words(shape: &Shape) -> String {
    shape.text.as_ref().map(|t| t.text()).unwrap_or_default()
}

/// The shapes of the first slide after saving as `format` and opening again.
fn saved(s: &Session, format: &str) -> Vec<Shape> {
    let bytes = file::save_bytes(&s.doc().unwrap().doc, format).unwrap();
    file::open_slide_file(&format!("labels.{format}"), &bytes).unwrap().slides[0].shapes.clone()
}

fn press(s: &mut Session, kind: PointerKind, x: f64, y: f64) {
    s.pointer(PointerEvent { kind, x, y, ..Default::default() }).unwrap();
}

const CONNECTORS: [&str; 3] = ["straightConnector1", "bentConnector3", "curvedConnector3"];

#[test]
fn text_is_not_taken_on_a_connector() {
    for preset in CONNECTORS {
        let mut s = Session::with_new();
        let id = insert(&mut s, preset, 100.0);
        for (command, params) in [
            ("text.edit", json!({"id": id, "all": true})),
            ("text.edit", json!({})),
            ("text.set", json!({"id": id, "text": "Review required"})),
            ("drawing.text", json!({"ids": [id], "text": {"paragraphs": [{"runs": [{"text": "Review required"}]}]}})),
        ] {
            let error = refused(&mut s, command, params);
            assert!(error.contains("a connector") && error.contains("text box"), "{command}: {error}");
        }
        for key in ["Enter", "F2"] {
            assert!(s.key(key, Mods::default()).is_err(), "{preset} {key}");
        }
        assert!(s.doc().unwrap().selection.text.is_none(), "{preset}");
        assert!(shape(&s, id).text.is_none(), "{preset}");
    }
}

#[test]
fn a_shape_keeps_its_text_in_both_files() {
    let mut s = Session::with_new();
    let id = insert(&mut s, "rect", 100.0);
    run(&mut s, "text.edit", json!({"id": id, "all": true}));
    run(&mut s, "text.insert", json!({"text": "Review required"}));
    run(&mut s, "text.exit", json!({}));
    for format in ["kslide", "pptx"] {
        assert!(saved(&s, format).iter().any(|shape| words(shape) == "Review required"), "{format}");
    }
}

#[test]
fn a_line_is_not_inserted_with_text() {
    for preset in CONNECTORS.into_iter().chain(["line"]) {
        let mut s = Session::with_new();
        let error = refused(&mut s, "shape.insert", json!({"preset": preset, "text": "Review required"}));
        assert!(error.contains("text box"), "{preset}: {error}");
        run(&mut s, "shape.insert", json!({"preset": preset, "text": ""}));
    }
}

/// A plain line with text, between two rectangles.
fn labelled_line() -> (Session, [u64; 3]) {
    let mut s = Session::with_new();
    let (a, b, line) = (insert(&mut s, "rect", 50.0), insert(&mut s, "rect", 500.0), insert(&mut s, "line", 200.0));
    run(&mut s, "text.set", json!({"id": line, "text": "Yes"}));
    (s, [a, b, line])
}

#[test]
fn a_line_with_text_does_not_become_a_connector() {
    let (mut s, [a, b, line]) = labelled_line();
    for (command, params) in [
        ("shape.connect", json!({"from": a, "to": b, "id": line})),
        ("drawing.reconnect", json!({"ids": [line], "end": "start", "to": a, "site": 3})),
    ] {
        let error = refused(&mut s, command, params);
        assert!(error.contains("text"), "{command}: {error}");
    }
    run(&mut s, "drawing.reconnect", json!({"ids": [line], "end": "start", "point": [250, 300]}));
    let moved = shape(&s, line);
    assert!(matches!(moved.kind, ShapeKind::Shape) && words(&moved) == "Yes", "{moved:?}");
    assert!((moved.xfrm.unwrap().bounds().x0 - 250.0).abs() < 1.0, "{:?}", moved.xfrm);
    assert!(saved(&s, "pptx").iter().any(|shape| words(shape) == "Yes"));
    // Without its text it is glued, and holds no empty text either.
    run(&mut s, "text.set", json!({"id": line, "text": ""}));
    run(&mut s, "shape.connect", json!({"from": a, "to": b, "id": line}));
    let glued = shape(&s, line);
    assert!(matches!(glued.kind, ShapeKind::Connector { start: Some(_), end: Some(_) }) && glued.text.is_none(), "{glued:?}");
}

#[test]
fn the_end_of_a_line_with_text_is_dragged_to_a_shape_and_not_glued() {
    for text in ["Yes", ""] {
        let (mut s, [a, _, line]) = labelled_line();
        run(&mut s, "text.set", json!({"id": line, "text": text}));
        run(&mut s, "edit.select", json!({"ids": [line]}));
        // Its start, at (200, 100), to the middle of the right side of the first rectangle.
        press(&mut s, PointerKind::Down, 200.0, 100.0);
        press(&mut s, PointerKind::Drag, 160.0, 128.0);
        press(&mut s, PointerKind::Drag, 150.0, 130.0);
        press(&mut s, PointerKind::Up, 150.0, 130.0);
        let now = shape(&s, line);
        let start = now.xfrm.unwrap();
        assert!((start.x - 150.0).abs() < 1.0 && (start.y - 130.0).abs() < 1.0, "the end moved: {start:?}");
        if text.is_empty() {
            assert!(matches!(now.kind, ShapeKind::Connector { start: Some(c), .. } if u64::from(c.shape.0) == a), "{:?}", now.kind);
        } else {
            assert!(matches!(now.kind, ShapeKind::Shape) && words(&now) == text, "{now:?}");
        }
    }
}

#[test]
fn formatting_a_connector_s_text_makes_none() {
    let mut s = Session::with_new();
    let (rect, connector) = (insert(&mut s, "rect", 50.0), insert(&mut s, "straightConnector1", 300.0));
    run(&mut s, "text.set", json!({"id": rect, "text": "Start"}));
    run(&mut s, "edit.select", json!({"ids": [rect, connector]}));
    run(&mut s, "format.bold", json!({}));
    run(&mut s, "format.align", json!({"align": "right"}));
    run(&mut s, "format.verticalAlign", json!({"verticalAlign": "bottom"}));
    assert!(shape(&s, connector).text.is_none(), "{:?}", shape(&s, connector).text);
    let text = shape(&s, rect).text.unwrap();
    assert_eq!(text.paragraphs[0].runs[0].props.bold, Some(true));
}

#[test]
fn a_toggle_follows_the_first_shape_that_takes_text() {
    for first in ["connector", "picture"] {
        let mut s = Session::with_new();
        let first = match first {
            "connector" => insert(&mut s, "straightConnector1", 300.0),
            _ => {
                let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
                run(&mut s, "image.insert", json!({"data": pixel, "name": "dot.png"}))["id"].as_u64().unwrap()
            }
        };
        let rect = insert(&mut s, "rect", 50.0);
        run(&mut s, "text.set", json!({"id": rect, "text": "Start"}));
        run(&mut s, "edit.select", json!({"ids": [first, rect]}));
        for on in [true, false, true] {
            for command in ["format.bullets", "format.bold"] {
                run(&mut s, command, json!({}));
            }
            let text = shape(&s, rect).text.unwrap();
            assert_eq!(text.paragraphs[0].runs[0].props.bold, Some(on));
            let state = run(&mut s, "format.state", json!({}));
            assert_eq!((&state["effective"]["bullets"], &state["effective"]["bold"]), (&json!(on), &json!(on)), "{state}");
        }
        assert!(shape(&s, first).text.is_none());
    }
}

/// A presentation whose first slide has a connector with a text, as a file may have one.
fn with_a_label() -> (Session, u64) {
    let mut s = Session::with_new();
    let id = insert(&mut s, "straightConnector1", 100.0);
    let mut doc = (*s.active().unwrap().doc).clone();
    let connector = std::sync::Arc::make_mut(&mut doc.slides[0]).shapes.iter_mut().find(|shape| shape.id.0 as u64 == id).unwrap();
    connector.text = Some(kition_slide_model::TextBody::plain("Review required"));
    let mut s = Session::new();
    file::add_opened(&mut s, "label.kslide", None, doc);
    (s, id)
}

#[test]
fn the_words_a_file_has_on_a_connector_can_be_taken_off() {
    let (mut s, id) = with_a_label();
    run(&mut s, "text.edit", json!({"id": id, "all": true}));
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "text.exit", json!({}));
    assert_eq!(words(&shape(&s, id)), "");
    assert!(refused(&mut s, "text.edit", json!({"id": id})).contains("text box"), "without words it takes none");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(words(&shape(&s, id)), "Review required");

    let (mut s, id) = with_a_label();
    assert!(refused(&mut s, "text.set", json!({"id": id, "text": "Approved"})).contains("text box"));
    run(&mut s, "text.set", json!({"id": id, "text": ""}));
    assert!(shape(&s, id).text.is_none());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(words(&shape(&s, id)), "Review required");
}
