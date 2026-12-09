//! `drawing.connect` takes the connector's `stroke` (and `effects`) as drawing.format does, in
//! the same call, and refuses a stroke drawing.format would refuse before it draws anything.
use kition_slide_engine::Session;
use serde_json::json;

#[test]
fn a_connector_is_drawn_with_its_stroke() {
    let mut s = Session::with_new();
    let frame = |x: f64| json!({"x": x, "y": 100, "width": 120, "height": 80});
    let a = s.execute("drawing.insert", &json!({ "kind": "shape", "geometry": {"preset": "rect"}, "frame": frame(60.0) })).unwrap()["id"].clone();
    let b = s.execute("drawing.insert", &json!({ "kind": "shape", "geometry": {"preset": "rect"}, "frame": frame(400.0) })).unwrap()["id"].clone();
    let stroke = json!({ "color": {"rgb": "#22F4CB"}, "width": 3, "dash": "dash" });
    let made = s.execute("drawing.connect", &json!({ "from": a, "to": b, "fromSite": 3, "toSite": 1, "stroke": stroke })).unwrap();
    let described = s.execute("drawing.describe", &json!({ "ids": [made["id"]] })).unwrap();
    let line = &described["objects"][0]["stroke"];
    assert_eq!(line["width"], json!(3.0), "{described}");
    assert_eq!(line["dash"], json!("dash"), "{described}");
    assert!(line["color"].to_string().to_ascii_uppercase().contains("22F4CB"), "{described}");
    // One undo takes the connector away, stroke and all.
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(s.execute("drawing.describe", &json!({ "ids": [made["id"]] })).is_err());
    let error = s.execute("drawing.connect", &json!({ "from": a, "to": b, "stroke": { "dash": "zigzag" } })).unwrap_err().to_string();
    assert!(error.contains("drawing.connect"), "{error}");
}
