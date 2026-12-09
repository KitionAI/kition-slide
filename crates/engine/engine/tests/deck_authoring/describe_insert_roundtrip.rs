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
    let made =
        s.execute("drawing.insert", &json!({ "kind": "textBox", "text": {"paragraphs": [{"runs": [{"text": "Note"}]}]} })).unwrap()["id"].clone();
    let (before, after) = again(&mut s, &made);
    assert!(before.get("fill").is_none(), "{before}");
    assert_eq!(after, before);
    // A fill of none, given, is kept and read back.
    let none = s
        .execute("drawing.insert", &json!({ "kind": "textBox", "text": {"paragraphs": [{"runs": [{"text": "Note"}]}]}, "fill": {"none": true} }))
        .unwrap()["id"]
        .clone();
    assert_eq!(describe(&mut s, &none)["fill"], json!({"none": true}));
}

/// A chart made in one step with everything drawing.chart takes reads back in the same members,
/// and inserting what describe read makes the same chart again.
#[test]
fn a_chart_with_labels_axes_and_series_colours_is_made_in_one_step() {
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "chart", "frame": { "x": 60, "y": 100, "width": 500, "height": 300 }, "chart": {
                "kind": "column", "title": "Revenue", "categories": ["Jul", "Aug"],
                "series": [{ "name": "2026", "values": [362, 371], "color": { "rgb": "#1F6F54" } }],
                "legend": "bottom", "labels": { "value": true, "position": "outsideEnd" },
                "axes": [{ "id": 1, "kind": "category", "position": "bottom" },
                         { "id": 2, "kind": "value", "position": "left", "min": 0, "max": 400, "numberFormat": "0", "majorGridlines": null }] } }),
        )
        .unwrap()["id"]
        .clone();
    let chart = describe(&mut s, &made)["chart"].clone();
    assert_eq!(
        (chart["labels"]["position"].clone(), chart["axes"][1].clone(), chart["series"][0]["color"].clone(), chart["legend"].clone()),
        (
            json!("outsideEnd"),
            json!({ "id": 2, "kind": "value", "position": "left", "min": 0.0, "max": 400.0, "numberFormat": "0" }),
            json!({ "rgb": "#1F6F54" }),
            json!("bottom")
        ),
        "{chart}"
    );
    let (before, after) = again(&mut s, &made);
    assert_eq!(after, before);
}

/// A member a drawing command does not take is refused naming it and the members there are.
#[test]
fn an_unknown_member_is_refused_with_the_members_there_are() {
    let mut s = Session::with_new();
    for (params, named) in [
        (json!({ "kind": "chart", "chart": { "type": "column" } }), "`chart` has no member `type`"),
        (json!({ "kind": "chart", "chart": { "legend": false } }), "null for no legend"),
        (json!({ "kind": "chart", "chart": { "dataLabels": { "position": "outsideEnd" } } }), "`chart` has no member `dataLabels`"),
        (json!({ "kind": "chart", "chart": { "axes": [{ "id": 2, "minimum": 0 }] } }), "`chart.axes[0]` has no member `minimum`"),
        (json!({ "kind": "shape", "fill": { "colour": { "rgb": "#FFFFFF" } } }), "`fill` has no member `colour`"),
        (json!({ "kind": "shape", "stroke": { "color": { "rgb": "#FFFFFF" }, "weight": 2 } }), "`stroke` has no member `weight`"),
        (json!({ "kind": "shape", "geometry": { "preset": "rect", "radius": 4 } }), "`geometry` has no member `radius`"),
        (json!({ "kind": "textBox", "text": { "paragraphs": [{ "runs": [{ "text": "a" }] }], "valign": "top" } }), "`text` has no member `valign`"),
        (
            json!({ "kind": "shape", "effects": { "shadow": { "color": { "rgb": "#000000" }, "spread": 2 } } }),
            "`effects.shadow` has no member `spread`",
        ),
    ] {
        let error = s.execute("drawing.insert", &params).unwrap_err().to_string();
        assert!(error.contains(named), "{params}: {error}");
    }
    let made = s.execute("drawing.insert", &json!({ "kind": "chart" })).unwrap()["id"].clone();
    let error = s.execute("drawing.chart", &json!({ "id": made, "axes": [{ "id": 1, "min": 0, "step": 1 }] })).unwrap_err().to_string();
    assert!(error.contains("an axis has no `step`"), "{error}");
}
