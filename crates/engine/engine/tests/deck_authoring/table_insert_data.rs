//! `table.insert` sizes the table from `data` when `rows` or `columns` is left out, refuses a size
//! that cannot hold `data`, and a cell outside a table is refused with the command, the table's
//! size and the cell.
use kition_slide_engine::Session;
use kition_slide_model::ShapeKind;
use serde_json::{Value, json};

fn cells(s: &Session, id: &Value) -> Vec<Vec<String>> {
    let shape = s.doc().unwrap().shape(kition_slide_model::ShapeId(id.as_u64().unwrap() as u32)).unwrap().clone();
    let ShapeKind::Table(table) = &shape.kind else { panic!("not a table") };
    table.rows.iter().map(|row| row.cells.iter().map(|cell| cell.text.text()).collect()).collect()
}

fn data() -> Value {
    json!([["五件事", "代码", "说明"], ["看", "文本，直接读", "a"], ["改", "b", "c"], ["跑", "d", "e"], ["查", "f", "g"], ["交", "h", "i"]])
}

#[test]
fn data_sizes_the_table_when_rows_and_columns_are_left_out() {
    let mut s = Session::with_new();
    let frame = json!({"x": 40, "y": 40, "width": 600, "height": 300});
    let id = s.execute("table.insert", &json!({ "frame": frame, "data": data() })).unwrap()["id"].clone();
    let got = cells(&s, &id);
    assert_eq!(got.len(), 6);
    assert!(got.iter().all(|row| row.len() == 3));
    assert_eq!(got[5], ["交", "h", "i"]);
    // Only the columns given: the rows come from data.
    let id = s.execute("table.insert", &json!({ "columns": 4, "data": data() })).unwrap()["id"].clone();
    let got = cells(&s, &id);
    assert_eq!((got.len(), got[0].len()), (6, 4));
}

#[test]
fn a_size_that_cannot_hold_the_data_is_refused_with_both_sizes() {
    let mut s = Session::with_new();
    let error = s.execute("table.insert", &json!({ "rows": 2, "columns": 2, "data": data() })).unwrap_err().to_string();
    assert!(error.contains("6 rows × 3 columns") && error.contains("2 rows × 2 columns"), "{error}");
    let error = s.execute("table.insert", &json!({ "rows": 0, "columns": 2 })).unwrap_err().to_string();
    assert!(error.contains("1 to 75"), "{error}");
}

#[test]
fn a_cell_outside_the_table_names_the_command_the_size_and_the_cell() {
    let mut s = Session::with_new();
    let id = s.execute("table.insert", &json!({ "rows": 2, "columns": 3 })).unwrap()["id"].clone();
    let error =
        s.execute("table.cellFill", &json!({ "id": id, "cells": [[5, 1]], "fill": { "color": {"rgb": "#112233"} } })).unwrap_err().to_string();
    assert!(error.contains("table.cellFill"), "{error}");
    assert!(error.contains("[5, 1]") && error.contains("2 rows and 3 columns") && error.contains("[1, 2]"), "{error}");
    let error = s.execute("table.border", &json!({ "id": id, "edges": "all", "from": [0, 0], "to": [2, 0] })).unwrap_err().to_string();
    assert!(error.contains("table.border") && error.contains("[2, 0]"), "{error}");
}
