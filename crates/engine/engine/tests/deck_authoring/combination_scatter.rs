//! A combination chart's secondary value axis and a scatter chart's X values, each in one form
//! (2026-12-10): the secondary value axis is axis 4, there from the call that makes a series
//! secondary, so one `drawing.insert` makes and formats it, and it is saved, reopened and described
//! the same; a scatter chart's X values are its `categories`, numbers as texts, stored as numbers on
//! its horizontal value axis, and a series' `xValues` is refused saying so.
use kition_slide_engine::{DocState, Session};
use serde_json::{Value, json};

fn describe(s: &mut Session, id: &Value) -> Value {
    s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0]["chart"].clone()
}

/// The active deck saved as a `.pptx` and opened again in a new session.
fn reopened(s: &mut Session) -> Session {
    let bytes = s.document_bytes("pptx").unwrap();
    let file = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &bytes).unwrap();
    let mut again = Session::new();
    again.add_document(DocState::new(file, None, "Deck".into()));
    again
}

/// The chart on the first slide's shapes, by its KitDrawing id.
fn chart_id(s: &mut Session) -> Value {
    let all = s.execute("drawing.describe", &json!({})).unwrap();
    all["objects"].as_array().unwrap().iter().find(|o| o["kind"] == "chart").unwrap()["id"].clone()
}

#[test]
fn a_combination_chart_formats_its_secondary_value_axis_in_the_call_that_makes_it() {
    let mut s = Session::with_new();
    s.execute("slide.layout", &json!({ "layout": "blank" })).unwrap();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "chart", "frame": { "x": 60, "y": 124, "width": 840, "height": 316 }, "chart": {
                "kind": "column", "categories": ["Jul", "Aug", "Sep"], "legend": "top",
                "series": [
                    { "name": "Booked", "values": [14200, 16900, 19300] },
                    { "name": "Share", "values": [0.41, 0.45, 0.49], "kind": "lineMarkers", "secondary": true }
                ],
                "axes": [{ "id": 2, "numberFormat": "#,##0", "min": 0 }, { "id": 4, "numberFormat": "0%", "min": 0, "max": 0.7 }]
            } }),
        )
        .unwrap_or_else(|e| panic!("{e}"))["id"]
        .clone();
    let chart = describe(&mut s, &made);
    let axes = chart["axes"].as_array().unwrap().clone();
    assert_eq!(axes.len(), 3, "{chart}");
    assert_eq!(axes[2], json!({ "id": 4, "kind": "value", "position": "right", "min": 0.0, "max": 0.7, "numberFormat": "0%" }), "{chart}");
    assert_eq!((axes[1]["id"].clone(), axes[1]["numberFormat"].clone()), (json!(2), json!("#,##0")));
    // drawing.chart names it by the same id.
    s.execute("drawing.chart", &json!({ "ids": [made], "axes": [{ "id": 4, "title": "Share online" }] })).unwrap();
    assert_eq!(describe(&mut s, &made)["axes"][2]["title"], "Share online");
    // Saved and reopened, it reads the same.
    let before = describe(&mut s, &made);
    let mut again = reopened(&mut s);
    let id = chart_id(&mut again);
    assert_eq!(describe(&mut again, &id), before, "the saved chart reads back as it was described");
    // Without a secondary series there is no axis 4, and the refusal says when it comes.
    let plain = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "chart", "chart": { "kind": "column", "categories": ["A"], "series": [{ "name": "S", "values": [1] }] } }),
        )
        .unwrap()["id"]
        .clone();
    let error = s.execute("drawing.chart", &json!({ "ids": [plain], "axes": [{ "id": 4, "max": 1 }] })).unwrap_err().to_string();
    assert!(error.contains("no axis 4") && error.contains("once a series is `secondary: true`"), "{error}");
}

#[test]
fn a_scatter_chart_takes_its_x_values_as_its_categories_and_stores_numbers() {
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "chart", "chart": { "kind": "scatter", "categories": ["0.5", "2", "7.25"],
                "series": [{ "name": "Yield", "values": [3, 4.5, 9] }] } }),
        )
        .unwrap()["id"]
        .clone();
    let chart = describe(&mut s, &made);
    assert_eq!(chart["categories"], json!(["0.5", "2", "7.25"]), "{chart}");
    assert_eq!((chart["axes"][0]["kind"].clone(), chart["axes"][0]["position"].clone()), (json!("value"), json!("bottom")), "{chart}");
    let stored = s.doc().unwrap().doc.slides.iter().flat_map(|slide| slide.shapes.iter()).find_map(|shape| match &shape.kind {
        kition_slide_model::ShapeKind::Chart(c) => Some(c.clone()),
        _ => None,
    });
    let stored = stored.unwrap();
    assert_eq!(stored.series[0].x_values, Some(kition_slide_model::chart::NumberData::Values(vec![Some(0.5), Some(2.0), Some(7.25)])));
    // Saved and reopened, its X values are numbers still, and they read back.
    let mut again = reopened(&mut s);
    let id = chart_id(&mut again);
    assert_eq!(describe(&mut again, &id)["categories"], json!(["0.5", "2", "7.25"]));
    let reread = again.doc().unwrap().doc.slides.iter().flat_map(|slide| slide.shapes.iter()).find_map(|shape| match &shape.kind {
        kition_slide_model::ShapeKind::Chart(c) => Some(c.series[0].x_values.clone()),
        _ => None,
    });
    assert_eq!(reread.flatten(), Some(kition_slide_model::chart::NumberData::Values(vec![Some(0.5), Some(2.0), Some(7.25)])));
    // A series' `xValues` is refused saying where the X values are.
    let error = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "chart", "chart": { "kind": "scatter", "series": [{ "name": "Yield", "values": [3], "xValues": [1] }] } }),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("`chart.series[0]` has no member `xValues`") && error.contains("the chart's `categories`"), "{error}");
}
