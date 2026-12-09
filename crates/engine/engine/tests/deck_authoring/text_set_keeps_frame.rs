//! `text.set` on a text box whose body names no autofit (a `.pptx` text box without an autofit
//! element, which has none) keeps the frame its author gave it; a box that resizes to its text
//! (`textBox.insert` makes one) is fitted to the new text.
use std::sync::Arc;

use kition_slide_engine::Session;
use kition_slide_model::ShapeId;
use serde_json::json;

fn height(s: &Session, id: ShapeId) -> f64 {
    s.doc().unwrap().shape(id).unwrap().xfrm.unwrap().height
}

#[test]
fn a_text_box_without_autofit_keeps_its_frame_when_its_text_is_set() {
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "textBox", "frame": { "x": 80, "y": 324, "width": 700, "height": 36 },
                "text": { "insets": { "left": 0, "top": 0, "right": 0, "bottom": 0 }, "paragraphs": [{ "runs": [{ "text": "Finance · December 2026", "fontSize": 22 }] }] } }),
        )
        .unwrap();
    assert!(made["id"].is_string());
    let id = s.doc().unwrap().doc.slides[0].shapes.last().unwrap().id;
    // As a file without an autofit element holds it: no autofit named.
    {
        let st = s.doc_mut().unwrap();
        let doc = Arc::make_mut(&mut st.doc);
        let slide = Arc::make_mut(&mut doc.slides[0]);
        let shape = slide.shapes.iter_mut().find(|shape| shape.id == id).unwrap();
        shape.text.as_mut().unwrap().autofit = None;
    }
    s.execute("text.set", &json!({ "id": id.0, "text": "Finance · January 2027" })).unwrap();
    assert_eq!(height(&s, id), 36.0);
    let described = s.execute("drawing.describe", &json!({ "ids": [id.0] })).unwrap();
    assert_eq!(described["objects"][0]["text"]["autofit"], json!({ "kind": "none" }));

    // A box that resizes to its text follows it.
    let fitted = s.execute("textBox.insert", &json!({ "frame": { "x": 80, "y": 100, "width": 700, "height": 120 }, "text": "One line" })).unwrap();
    let fitted = ShapeId(u32::try_from(fitted["id"].as_u64().unwrap()).unwrap());
    assert!(height(&s, fitted) < 120.0);
    // drawing.insert makes the same box when its `autofit` says so.
    s.execute(
        "drawing.insert",
        &json!({ "kind": "textBox", "frame": { "x": 80, "y": 300, "width": 700, "height": 120 }, "text": { "autofit": { "kind": "resize" }, "paragraphs": [{ "runs": [{ "text": "One line" }] }] } }),
    )
    .unwrap();
    let inserted = s.doc().unwrap().doc.slides[0].shapes.last().unwrap().id;
    assert_eq!(height(&s, inserted), height(&s, fitted));
}
