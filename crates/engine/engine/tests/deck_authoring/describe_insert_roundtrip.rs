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
    s.execute("drawing.chart", &json!({ "ids": [made], "title": null, "legend": null })).unwrap();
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
    let error = s.execute("drawing.chart", &json!({ "ids": [made], "axes": [{ "id": 1, "min": 0, "step": 1 }] })).unwrap_err().to_string();
    assert!(error.contains("an axis has no `step`"), "{error}");
}

/// What an object of the kind cannot hold is refused and named, and the slide stays as it was: a
/// `chart` without `kind: "chart"` is no plain shape, and a table, a chart and a picture take no
/// text, look or place of a shape.
#[test]
fn what_a_kind_does_not_take_is_refused_and_nothing_is_inserted() {
    let mut s = Session::with_new();
    let slide = |s: &mut Session| s.execute("drawing.describe", &json!({})).unwrap();
    let before = slide(&mut s);
    let chart = json!({ "kind": "pie", "title": "Share", "categories": ["A", "B"], "series": [{ "name": "S", "values": [1, 2] }] });
    let table = json!({ "cells": [["A", "B"]] });
    let words = json!({ "paragraphs": [{ "runs": [{ "text": "Sales" }] }] });
    let white = json!({ "color": { "rgb": "#FFFFFF" } });
    for (params, named) in [
        (json!({ "chart": chart }), "`chart` is for `kind: \"chart\"`"),
        (json!({ "kind": "shape", "chart": chart }), "`chart` is for `kind: \"chart\"`"),
        (json!({ "kind": "chart", "chart": chart, "text": words }), "`chart.title`"),
        (json!({ "kind": "chart", "chart": chart, "fill": white }), "a chart takes no `fill`"),
        (json!({ "kind": "chart", "chart": chart, "geometry": { "preset": "ellipse" } }), "a chart takes no `geometry`"),
        (json!({ "kind": "table", "table": table, "text": words }), "`table.cells`"),
        (json!({ "kind": "table", "table": table, "fill": white }), "a table takes no `fill`"),
        (json!({ "kind": "table", "table": table, "placement": { "kind": "inline" } }), "placed on the slide"),
        (json!({ "kind": "picture", "picture": { "path": "a.png" }, "text": words }), "`picture.description`"),
        (json!({ "kind": "picture", "picture": { "path": "a.png" }, "placement": { "kind": "float" } }), "placed on the slide"),
    ] {
        let error = s.execute("drawing.insert", &params).unwrap_err().to_string();
        assert!(error.contains(named), "{params}: {error}");
        assert_eq!(slide(&mut s), before, "{params}");
    }
}

/// A table made with `drawing.insert {kind: "table"}` reads back in the members it was given, and
/// inserting what describe read makes the same table again.
#[test]
fn a_table_is_inserted_as_drawing_describe_reads_it() {
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "table", "frame": { "x": 60, "y": 100, "width": 300, "height": 90 }, "table": {
                "cells": [["Region", "Sales"], ["East", "10"], ["West", "12"]],
                "widths": [200, 100], "heights": [30, 30, 30], "totalRow": true, "bandedRows": false,
                "fills": [{ "cell": { "row": 1, "column": 1 }, "fill": { "color": { "rgb": "#DDF1E6" } } }] } }),
        )
        .unwrap()["id"]
        .clone();
    let table = describe(&mut s, &made);
    assert_eq!(table["kind"], json!("table"));
    assert_eq!(table["table"]["cells"], json!([["Region", "Sales"], ["East", "10"], ["West", "12"]]));
    assert_eq!((table["table"]["widths"].clone(), table["table"]["totalRow"].clone()), (json!([200.0, 100.0]), json!(true)));
    assert_eq!(table["table"]["bandedRows"], json!(false));
    assert_eq!(table["table"]["fills"], json!([{ "cell": { "row": 1, "column": 1 }, "fill": { "color": { "rgb": "#DDF1E6" } } }]));
    let (before, after) = again(&mut s, &made);
    assert_eq!(after, before);
}

/// A picture inserted from an image file reads back by its media and alternative text, and the
/// same file inserted again with what describe read is the same picture.
#[test]
fn a_picture_is_inserted_from_a_file_as_drawing_describe_reads_it() {
    let dir = std::env::temp_dir().join(format!("slide-picture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("red.png");
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    std::fs::write(&path, png.into_inner()).unwrap();
    let path = path.to_string_lossy().to_string();
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "picture", "frame": { "x": 60, "y": 100, "width": 200, "height": 100 }, "picture": { "path": path, "description": "A red bar" } }),
        )
        .unwrap()["id"]
        .clone();
    let before = describe(&mut s, &made);
    assert_eq!(before["kind"], json!("picture"));
    assert_eq!(before["picture"]["description"], json!("A red bar"));
    assert!(before["picture"]["media"].is_string(), "{before}");
    let mut again = before.clone();
    again["picture"] = json!({ "path": path, "description": before["picture"]["description"] });
    let second = s.execute("drawing.insert", &again).unwrap()["id"].clone();
    assert_eq!(describe(&mut s, &second), before);
    let _ = std::fs::remove_dir_all(dir);
}

/// A line's cap, join and arrowheads and a pattern fill are taken and read back as the stored
/// words, and inserting what describe read makes the same shape again.
#[test]
fn a_line_s_cap_join_and_arrowheads_and_a_pattern_fill_read_back() {
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 60, "y": 100, "width": 200, "height": 100 },
                "fill": { "pattern": { "preset": "darkDownwardDiagonal", "fg": { "rgb": "#1F6F54" }, "bg": { "rgb": "#FFFFFF" } } },
                "stroke": { "color": { "rgb": "#000000" }, "width": 2, "cap": "round", "join": "bevel", "tail": { "kind": "triangle" } },
                "text": { "paragraphs": [{ "align": "center", "runs": [{ "text": "Next" }] }] } }),
        )
        .unwrap()["id"]
        .clone();
    let shape = describe(&mut s, &made);
    assert_eq!((shape["stroke"]["cap"].clone(), shape["stroke"]["join"].clone()), (json!("round"), json!("bevel")), "{shape}");
    assert_eq!(shape["stroke"]["tail"]["kind"], json!("triangle"), "{shape}");
    assert_eq!(shape["fill"]["pattern"]["fg"], json!({ "rgb": "#1F6F54" }), "{shape}");
    let (before, after) = again(&mut s, &made);
    assert_eq!(after, before);
}

/// `drawing.transform` moves a group's member, written in its group's space and the group fitted
/// to its members as `shape.setFrame` does, and moves a table or a picture as any other object.
#[test]
fn a_group_member_and_a_table_move_with_drawing_transform() {
    let mut s = Session::with_new();
    let shape = |s: &mut Session, x: f64| {
        s.execute(
            "drawing.insert",
            &json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": x, "y": 100, "width": 100, "height": 50 } }),
        )
        .unwrap()["id"]
            .clone()
    };
    let (a, b) = (shape(&mut s, 100.0), shape(&mut s, 300.0));
    let group = s.execute("drawing.group", &json!({ "ids": [a, b] })).unwrap()["id"].clone();
    s.execute("drawing.transform", &json!({ "ids": [b], "frame": { "x": 340, "y": 200, "width": 120, "height": 60 } })).unwrap();
    let member = describe(&mut s, &b)["frame"].clone();
    assert_eq!(member, json!({ "x": 340.0, "y": 200.0, "width": 120.0, "height": 60.0 }), "{member}");
    let fitted = describe(&mut s, &group)["frame"].clone();
    assert_eq!((fitted["x"].clone(), fitted["width"].clone(), fitted["height"].clone()), (json!(100.0), json!(360.0), json!(160.0)), "{fitted}");
    assert_eq!(describe(&mut s, &a)["frame"]["x"], json!(100.0), "the other member stays");
    let table = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "table", "frame": { "x": 60, "y": 300, "width": 200, "height": 60 }, "table": { "cells": [["a", "b"]] } }),
        )
        .unwrap()["id"]
        .clone();
    s.execute("drawing.transform", &json!({ "ids": [table], "frame": { "x": 80, "y": 320, "width": 200, "height": 60 } })).unwrap();
    assert_eq!(describe(&mut s, &table)["frame"]["x"], json!(80.0));
}

/// A series given to drawing.chart without `values` (its colour alone) is refused saying what is
/// missing and the one form: the series' name and values again, with its look.
#[test]
fn a_series_without_values_is_refused_saying_what_is_missing() {
    let mut s = Session::with_new();
    let made = s
        .execute(
            "drawing.insert",
            &json!({ "kind": "chart", "chart": { "kind": "line", "categories": ["A", "B"], "series": [{ "name": "S", "values": [1, 2] }] } }),
        )
        .unwrap()["id"]
        .clone();
    let error =
        s.execute("drawing.chart", &json!({ "ids": [made], "series": [{ "name": "S", "color": { "rgb": "#007B72" } }] })).unwrap_err().to_string();
    assert!(error.contains("has no `values`") && error.contains("give its name and values again"), "{error}");
    s.execute("drawing.chart", &json!({ "ids": [made], "series": [{ "name": "S", "values": [1, 2], "color": { "rgb": "#007B72" } }] })).unwrap();
    assert_eq!(describe(&mut s, &made)["chart"]["series"][0]["color"], json!({ "rgb": "#007B72" }));
}
