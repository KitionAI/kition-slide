//! What a read gives goes back unchanged: a shape's `frame` and `fill` as `slide.inspect` reads
//! them, a drawing object as `drawing.describe` reads it, the formatting `format.state` reads and
//! the colour scheme `theme.colors` reads, each written back with the command that takes the same
//! value, leave the document as it was; and a value written reads back as written.
use kition_slide_engine::Session;
use serde_json::{Value, json};

fn deck() -> Session {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    s
}

fn shapes(s: &mut Session) -> Value {
    s.execute("slide.inspect", &json!({"select": false})).unwrap()["shapes"].clone()
}

fn shape(s: &mut Session, id: &Value) -> Value {
    shapes(s).as_array().unwrap().iter().find(|shape| shape["id"] == *id).cloned().unwrap_or_else(|| panic!("no shape {id}"))
}

fn described(s: &mut Session, id: &Value) -> Value {
    s.execute("drawing.describe", &json!({"ids": [id]})).unwrap()["objects"][0].clone()
}

#[test]
fn a_shapes_frame_and_fill_as_slide_inspect_reads_them_are_written_back_unchanged() {
    let mut s = deck();
    let frame = json!({"x": 10.25, "y": 20.5, "width": 100.75, "height": 40.125, "rotation": 30.0, "flipH": true});
    let id = s.execute("shape.insert", &json!({"preset": "roundRect", "frame": frame, "adjust": {"adj": 25000}})).unwrap()["id"].clone();
    let gradient = json!({"stops": [{"pos": 0, "color": {"rgb": "#336699", "alpha": 0.3}}, {"pos": 0.7, "color": "accent2"}], "angle": 45});
    s.execute("shape.fill", &json!({"ids": [id], "gradient": gradient})).unwrap();
    let before = shapes(&mut s);
    let read = shape(&mut s, &id);
    assert_eq!(read["frame"], frame, "a frame written reads back as written");
    s.execute("shape.setFrame", &json!({"ids": [id], "frame": read["frame"]})).unwrap();
    let mut fill = read["fill"].clone();
    fill["ids"] = json!([id]);
    s.execute("shape.fill", &fill).unwrap_or_else(|e| panic!("the fill slide.inspect reads, written back: {fill}: {e}"));
    assert_eq!(shapes(&mut s), before);
}

#[test]
fn a_drawing_object_as_drawing_describe_reads_it_is_written_back_unchanged() {
    let mut s = deck();
    let id = s
        .execute(
            "drawing.insert",
            &json!({"kind": "shape", "geometry": {"preset": "roundRect", "adjust": {"adj": 20000}},
                "frame": {"x": 40.5, "y": 60.25, "width": 200, "height": 90, "rotation": 15},
                "fill": {"color": {"rgb": "#1F6F54", "alpha": 0.4}}, "stroke": {"color": "accent1", "width": 2.5},
                "effects": {"shadow": {"color": {"rgb": "#000000", "alpha": 0.35}, "blur": 6, "distance": 3, "angle": 90}},
                "text": {"paragraphs": [{"align": "center", "runs": [{"text": "Q3 review", "fontSize": 28, "bold": true}]}], "verticalAlign": "center"}}),
        )
        .unwrap()["id"]
        .clone();
    let before = described(&mut s, &id);
    let all = shapes(&mut s);
    s.execute("drawing.transform", &json!({"ids": [id], "frame": before["frame"]})).unwrap();
    let mut format = json!({"ids": [id]});
    for key in ["fill", "stroke", "geometry", "effects"] {
        if !before[key].is_null() {
            format[key] = before[key].clone();
        }
    }
    s.execute("drawing.format", &format).unwrap_or_else(|e| panic!("{format}: {e}"));
    s.execute("drawing.text", &json!({"id": id, "text": before["text"]})).unwrap_or_else(|e| panic!("{}: {e}", before["text"]));
    assert_eq!(described(&mut s, &id), before);
    assert_eq!(shapes(&mut s), all);
}

#[test]
fn the_formatting_format_state_reads_is_written_back_unchanged() {
    let mut s = deck();
    let id = s.execute("textBox.insert", &json!({"text": "Hello", "frame": {"x": 40, "y": 40, "width": 300, "height": 60}})).unwrap()["id"].clone();
    s.execute("edit.select", &json!({"ids": [id]})).unwrap();
    s.execute("format.fontName", &json!({"fontFamily": "Georgia"})).unwrap();
    s.execute("format.fontSize", &json!({"fontSize": 22.5})).unwrap();
    s.execute("format.bold", &json!({"on": true})).unwrap();
    let spacing = json!({"kind": "lines", "value": 1.25});
    s.execute("format.paragraph", &json!({"lineSpacing": spacing, "align": "center"})).unwrap();
    let before = s.execute("format.state", &json!({})).unwrap();
    assert_eq!(
        (&before["fontFamily"], &before["fontSize"], &before["bold"], &before["lineSpacing"], &before["align"]),
        (&json!("Georgia"), &json!(22.5), &json!(true), &spacing, &json!("center")),
        "values written read back as written: {before}"
    );
    let all = shapes(&mut s);
    s.execute("format.fontName", &json!({"fontFamily": before["fontFamily"]})).unwrap();
    s.execute("format.fontSize", &json!({"fontSize": before["fontSize"]})).unwrap();
    s.execute("format.bold", &json!({"on": before["bold"]})).unwrap();
    s.execute("format.paragraph", &json!({"lineSpacing": before["lineSpacing"], "align": before["align"]})).unwrap();
    assert_eq!(s.execute("format.state", &json!({})).unwrap(), before);
    assert_eq!(shapes(&mut s), all);
}

#[test]
fn the_colour_scheme_theme_colors_reads_is_written_back_unchanged() {
    let mut s = deck();
    let before = s.execute("theme.colors", &json!({})).unwrap();
    let inspected = s.execute("file.inspect", &json!({})).unwrap();
    let again = s.execute("theme.colors", &json!({"colors": before["colors"]})).unwrap();
    assert_eq!(again, before);
    assert_eq!(s.execute("file.inspect", &json!({})).unwrap(), inspected);
}
