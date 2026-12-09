//! `drawing.describe` reads a table as an object (`kind: "table"`, its `frame` and a `table` of
//! cell texts, sizes, style, options and cell fills), as the shared table object `drawing.insert`
//! takes, rather than leaving it out.
use kition_slide_engine::Session;
use serde_json::json;

#[test]
fn a_table_is_described_with_its_cells_sizes_style_options_and_fills() {
    let mut s = Session::with_new();
    let frame = json!({ "x": 40, "y": 40, "width": 600, "height": 120 });
    let id = s.execute("table.insert", &json!({ "frame": frame, "data": [["A", "B"], ["1", "2"]] })).unwrap()["id"].clone();
    s.execute("table.options", &json!({ "id": id, "bandedRows": false, "firstColumn": true })).unwrap();
    s.execute("table.cellFill", &json!({ "id": id, "cells": [[1, 1]], "fill": { "color": { "rgb": "#DDF1E6" } } })).unwrap();
    let objects = s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"].clone();
    let object = &objects[0];
    assert_eq!((object["kind"].clone(), object["frame"]["width"].clone()), (json!("table"), json!(600.0)), "{object}");
    let table = &object["table"];
    assert_eq!(table["cells"], json!([["A", "B"], ["1", "2"]]), "{table}");
    assert_eq!(table["widths"].as_array().unwrap().len(), 2, "{table}");
    assert_eq!(table["heights"].as_array().unwrap().len(), 2, "{table}");
    // A header row is the default of the shared table object, left out; the others are written.
    assert_eq!(
        (table.get("headerRow").is_none(), table["bandedRows"].clone(), table["firstColumn"].clone()),
        (true, json!(false), json!(true)),
        "{table}"
    );
    assert_eq!(table["fills"], json!([{ "cell": { "row": 1, "column": 1 }, "fill": { "color": { "rgb": "#DDF1E6" } } }]), "{table}");
    assert!(table["style"].is_string(), "{table}");
    // Described with the slide's other objects when no ids are named.
    let all = s.execute("drawing.describe", &json!({})).unwrap()["objects"].clone();
    assert!(all.as_array().unwrap().iter().any(|o| o["kind"] == "table"), "{all}");
}
