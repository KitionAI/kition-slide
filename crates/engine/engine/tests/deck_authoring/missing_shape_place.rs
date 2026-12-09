//! A shape id that names nothing where a command edits is refused naming that slide, so an agent
//! sees it looked on another slide than it meant.
use kition_slide_engine::Session;
use serde_json::json;

#[test]
fn a_missing_shape_names_the_slide_looked_on() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
    let slide_id = s.doc().unwrap().doc.slides[1].id.0;
    let error = s.execute("shape.move", &json!({ "ids": [9999], "x": 10, "y": 10 })).unwrap_err().to_string();
    assert!(error.contains(&format!("slide 2 (id {slide_id})")), "{error}");
    let error = s.execute("drawing.transform", &json!({ "ids": ["9999"], "dx": 10 })).unwrap_err().to_string();
    assert!(error.contains(&format!("slide 2 (id {slide_id})")), "{error}");
}
