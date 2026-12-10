//! What a read gives goes back unchanged: a shape's `frame` and `fill`, a table, a chart and a
//! slide's transition as `slide.inspect` reads them, a drawing object as `drawing.describe` reads
//! it, the formatting `format.state` reads and the colour scheme `theme.colors` reads, each written
//! back with the commands that take the same values, leave the document as it was; and a value
//! written reads back as written.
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
    let gradient =
        json!({"stops": [{"position": 0, "color": {"rgb": "#336699", "alpha": 0.3}}, {"position": 0.7, "color": {"theme": "accent2"}}], "angle": 45});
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
                "fill": {"color": {"rgb": "#1F6F54", "alpha": 0.4}}, "stroke": {"color": {"theme": "accent1"}, "width": 2.5},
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
    s.execute("drawing.text", &json!({"ids": [id], "text": before["text"]})).unwrap_or_else(|e| panic!("{}: {e}", before["text"]));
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
    let spacing = json!(1.25);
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

#[test]
fn theme_colours_of_every_base_read_back_as_written_and_go_back_unchanged() {
    let mut s = deck();
    let colors = json!({
        "dark1": {"system": "windowText", "last": "#101010"},
        "light1": {"rgb": "#FAFAFA", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]},
        "dark2": {"preset": "lightGray"},
        "light2": {"gray": 0.5},
        "accent1": {"rgbFloat": [0.25, 0.5, 1.5]},
        "accent2": {"cmyk": [0.1, 0.5, 0.9, 0.2], "alpha": 0.5},
        "accent3": {"lab": [53.2, 80.1, 67.2]},
        "accent4": {"spot": "PANTONE 185 C", "fallback": {"cmyk": [0.05, 0.91, 0.76, 0.1]}},
        "accent5": {"index": 1},
        "accent6": {"rgb": "#336699", "alpha": 0.25},
        "hyperlink": {"system": "highlight", "last": "#3399FF", "mods": [{"kind": "shade", "amount": 0.5}]},
        "followedHyperlink": {"preset": "darkBlue", "alpha": 0.8}
    });
    let written = s.execute("theme.colors", &json!({"colors": colors})).unwrap();
    assert_eq!(written["colors"], colors, "each colour reads back as written");
    let before = s.execute("theme.colors", &json!({})).unwrap();
    assert_eq!(before, written);
    let inspected = s.execute("file.inspect", &json!({})).unwrap();
    let again = s.execute("theme.colors", &json!({"colors": before["colors"]})).unwrap();
    assert_eq!(again, before);
    assert_eq!(s.execute("file.inspect", &json!({})).unwrap(), inspected);
    // A scheme colour is a colour of its own: one naming a scheme slot is refused, saying so, and so
    // are the colours that stand for another's (`auto`, `byLayer`, `byBlock`).
    for inherited in [json!({"auto": true}), json!({"byLayer": true}), json!({"byBlock": true})] {
        let error = s.execute("theme.colors", &json!({"colors": {"accent5": inherited}})).unwrap_err().to_string();
        assert!(error.contains("colors.accent5"), "{error}");
    }
    let error = s.execute("theme.colors", &json!({"colors": {"accent1": {"theme": "accent2"}}})).unwrap_err().to_string();
    assert!(error.contains("colors.accent1") && error.contains("scheme slot"), "{error}");
}

#[test]
fn an_at_least_line_spacing_format_state_reads_is_written_back_unchanged() {
    let mut s = deck();
    let id = s.execute("textBox.insert", &json!({"text": "Hello", "frame": {"x": 40, "y": 40, "width": 300, "height": 60}})).unwrap()["id"].clone();
    s.execute("edit.select", &json!({"ids": [id]})).unwrap();
    for spacing in [json!({"atLeast": 20.0}), json!({"points": 18.0}), json!(1.5)] {
        s.execute("format.lineSpacing", &json!({"lineSpacing": spacing})).unwrap();
        let before = s.execute("format.state", &json!({})).unwrap();
        assert_eq!(before["lineSpacing"], spacing, "a line spacing written reads back as written: {before}");
        let all = shapes(&mut s);
        s.execute("format.lineSpacing", &json!({"lineSpacing": before["lineSpacing"]})).unwrap();
        assert_eq!(s.execute("format.state", &json!({})).unwrap(), before);
        assert_eq!(shapes(&mut s), all);
    }
    // A form the command does not take is refused with the three forms listed.
    let error = s.execute("format.lineSpacing", &json!({"lineSpacing": {"least": 20}})).unwrap_err().to_string();
    assert!(error.contains("atLeast") && error.contains("points"), "{error}");
}

#[test]
fn a_table_as_slide_inspect_reads_it_is_written_back_unchanged() {
    let mut s = deck();
    let frame = json!({"x": 60, "y": 120, "width": 480, "height": 120});
    let data = json!([["Region", "Q1", "Q2"], ["North", "1.5", "2.25"]]);
    let id = s.execute("table.insert", &json!({"rows": 2, "columns": 3, "frame": frame, "data": data})).unwrap()["id"].clone();
    s.execute("table.columnWidth", &json!({"id": id, "column": 1, "width": 120.5})).unwrap();
    s.execute("table.rowHeight", &json!({"id": id, "row": 0, "height": 40.25})).unwrap();
    s.execute("table.style", &json!({"id": id, "style": "medium2Accent1"})).unwrap();
    let before = shapes(&mut s);
    let table = shape(&mut s, &id)["table"].clone();
    assert_eq!((&table["rows"], &table["columns"], &table["cells"]), (&json!(2), &json!(3), &data), "{table}");
    assert_eq!((&table["widths"][1], &table["heights"][0]), (&json!(120.5), &json!(40.25)), "values written read back as written: {table}");
    s.execute("table.style", &json!({"id": id, "style": table["style"]})).unwrap();
    for (column, width) in table["widths"].as_array().unwrap().iter().enumerate() {
        s.execute("table.columnWidth", &json!({"id": id, "column": column, "width": width})).unwrap();
    }
    for (row, height) in table["heights"].as_array().unwrap().iter().enumerate() {
        s.execute("table.rowHeight", &json!({"id": id, "row": row, "height": height})).unwrap();
    }
    for (row, cells) in table["cells"].as_array().unwrap().iter().enumerate() {
        for (column, text) in cells.as_array().unwrap().iter().enumerate() {
            s.execute("text.set", &json!({"id": id, "text": text, "cell": [row, column]})).unwrap();
        }
    }
    assert_eq!(shapes(&mut s), before);
}

#[test]
fn a_slides_transition_as_slide_inspect_reads_it_is_written_back_unchanged() {
    let mut s = deck();
    s.execute("transition.set", &json!({"kind": "push", "option": "left", "duration": 750})).unwrap();
    s.execute("transition.timing", &json!({"advanceOnClick": false, "advanceAfter": 3000})).unwrap();
    let slide = |s: &mut Session| s.execute("slide.inspect", &json!({"select": false})).unwrap();
    let before = slide(&mut s);
    let read = before["transition"].clone();
    assert_eq!(
        (&read["kind"], &read["option"], &read["duration"], &read["advanceOnClick"], &read["advanceAfter"]),
        (&json!("push"), &json!("left"), &json!(750), &json!(false), &json!(3000)),
        "values written read back as written: {read}"
    );
    s.execute("transition.set", &json!({"kind": read["kind"], "option": read["option"], "duration": read["duration"]})).unwrap();
    s.execute("transition.timing", &json!({"advanceOnClick": read["advanceOnClick"], "advanceAfter": read["advanceAfter"]})).unwrap();
    assert_eq!(slide(&mut s), before);
}

#[test]
fn a_chart_as_slide_inspect_reads_it_is_written_back_unchanged() {
    let mut s = deck();
    let categories = json!(["Q1", "Q2", "Q3"]);
    let series = json!([{"name": "Sales", "values": [1.5, 2.25, 3.0]}, {"name": "Costs", "values": [1.0, 1.75, 2.5]}]);
    let id =
        s.execute("chart.insert", &json!({"kind": "column", "categories": categories, "series": series, "title": "Revenue"})).unwrap()["id"].clone();
    let before = shapes(&mut s);
    let chart = shape(&mut s, &id)["chart"].clone();
    assert_eq!(
        (&chart["kind"], &chart["title"], &chart["categories"], &chart["series"]),
        (&json!("column"), &json!("Revenue"), &categories, &series),
        "values written read back as written: {chart}"
    );
    s.execute("chart.type", &json!({"id": id, "kind": chart["kind"]})).unwrap();
    s.execute("chart.data", &json!({"id": id, "categories": chart["categories"], "series": chart["series"]})).unwrap();
    s.execute("chart.options", &json!({"id": id, "title": chart["title"]})).unwrap();
    assert_eq!(shapes(&mut s), before);
}
