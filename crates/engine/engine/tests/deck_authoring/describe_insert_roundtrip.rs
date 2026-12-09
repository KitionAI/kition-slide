//! What drawing.describe reads, drawing.insert makes again: a chart without a title or legend is
//! inserted without them (not with "Chart Title"), and a text box without a fill reads back
//! without one (not as `fill: {none: true}`).
use kition_slide_engine::Session;
use serde_json::{Value, json};

fn describe(s: &mut Session, id: &Value) -> Value {
    let mut object = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone();
    object.as_object_mut().unwrap().remove("id");
    object
}

/// The object `id` described, inserted again from exactly those members, and described again.
fn again(s: &mut Session, id: &Value) -> (Value, Value) {
    let before = describe(s, id);
    let made = s.execute("drawing.insert", &before).unwrap()["id"].clone();
    (before, describe(s, &made))
}

#[test]
fn a_chart_without_title_or_legend_stays_without_them() {
    let mut s = Session::with_new();
    let made = s.execute("drawing.insert", &json!({ "kind": "chart", "chart": { "kind": "column", "title": "Draft" } })).unwrap()["id"].clone();
    s.execute("drawing.chart", &json!({ "id": made, "title": null, "legend": null })).unwrap();
    let (before, after) = again(&mut s, &made);
    assert!(before["chart"].get("title").is_none() && before["chart"].get("legend").is_none(), "{before}");
    assert_eq!(after, before);
}

#[test]
fn a_text_box_without_fill_stays_without_one() {
    let mut s = Session::with_new();
    let made = s.execute("drawing.insert", &json!({ "kind": "textBox", "text": "Note" })).unwrap()["id"].clone();
    let (before, after) = again(&mut s, &made);
    assert!(before.get("fill").is_none(), "{before}");
    assert_eq!(after, before);
    // A fill of none, given, is kept and read back.
    let none = s.execute("drawing.insert", &json!({ "kind": "textBox", "text": "Note", "fill": {"none": true} })).unwrap()["id"].clone();
    assert_eq!(describe(&mut s, &none)["fill"], json!({"none": true}));
}
