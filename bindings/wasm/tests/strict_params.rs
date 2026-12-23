//! A command never answers OK for what it did not do (task strict-1216, command model K12): a
//! parameter given in a form the command does not take is refused before anything changes, naming
//! the parameter, what it got and the form to send, for the person's calls as for an agent's; it
//! is never read as left out, as row 0 or as the default. A parameter left out keeps its default.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_slide_engine::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn person() -> Origin {
    Origin::person("person")
}

/// A deck with a three-row table (`r0`, `r1`, `r2`, one column) and a rectangle; answers the deck
/// and their numbers.
fn deck() -> (SlideDocument, u64, u64) {
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let table = doc.execute("table.insert", json!({ "data": [["r0"], ["r1"], ["r2"]] })).unwrap()["id"].as_u64().unwrap();
    let rect = doc.execute("shape.insert", json!({ "preset": "rect", "frame": { "x": 600, "y": 20, "width": 100, "height": 50 } })).unwrap()["id"]
        .as_u64()
        .unwrap();
    (doc, table, rect)
}

fn bytes(doc: &SlideDocument) -> Vec<u8> {
    doc.save(None).unwrap()
}

fn table_cells(doc: &mut SlideDocument, table: u64) -> Value {
    doc.execute("drawing.describe", json!({ "ids": [table] })).unwrap()["objects"][0]["table"].clone()
}

/// Refused, naming `says` (the parameter), and the deck is byte for byte as it was.
fn refused(doc: &mut SlideDocument, command: &str, params: Value, says: &[&str]) {
    let before = bytes(doc);
    let error = doc.execute_as(command, params.clone(), &person()).expect_err(&format!("{command} {params}"));
    for word in says {
        assert!(error.contains(word), "{command} {params}: `{word}` not in: {error}");
    }
    assert_eq!(bytes(doc), before, "{command} {params} changed the deck");
}

#[test]
fn a_row_or_column_that_is_no_whole_number_is_refused_not_read_as_zero() {
    let (mut doc, table, _) = deck();
    refused(&mut doc, "table.insertRowAbove", json!({ "id": table, "row": "2" }), &["`row`", "\"2\""]);
    refused(&mut doc, "table.deleteRow", json!({ "id": table, "row": 1.5 }), &["`row`"]);
    refused(&mut doc, "table.insertColumnLeft", json!({ "id": table, "column": -1 }), &["`column`"]);
    refused(&mut doc, "table.rowHeight", json!({ "id": table, "row": "3", "height": 90 }), &["`row`"]);
    // A whole number written as 2.0 is row 2.
    doc.execute_as("table.insertRowAbove", json!({ "id": table, "row": 2.0 }), &person()).unwrap();
    let cells = table_cells(&mut doc, table)["cells"].clone();
    assert_eq!(cells, json!([["r0"], ["r1"], [""], ["r2"]]), "the new row goes above row 2");
}

#[test]
fn a_cell_in_another_form_is_refused_not_taken_for_the_whole_table() {
    let (mut doc, table, _) = deck();
    let pen = json!({ "rgb": "#FF0000" });
    for from in [json!({ "r": 2, "c": 0 }), json!([2]), json!({ "row": 2, "column": 0, "side": "top" }), json!("2,0")] {
        refused(&mut doc, "table.border", json!({ "id": table, "edges": "all", "color": pen, "width": 3, "from": from }), &["`from`"]);
    }
    refused(&mut doc, "table.merge", json!({ "id": table, "from": { "r": 0, "c": 0 }, "to": [1, 0] }), &["`from`"]);
    refused(&mut doc, "table.split", json!({ "id": table, "cell": { "row": "0", "column": 0 } }), &["`cell`"]);
    refused(&mut doc, "table.selectCells", json!({ "id": table, "from": [0, 0], "to": { "r": 1, "c": 0 } }), &["`to`"]);
    // Both forms the handlers take still work.
    doc.execute_as("table.selectCells", json!({ "id": table, "from": { "row": 0, "column": 0 }, "to": [1, 0] }), &person()).unwrap();
    doc.execute_as("table.border", json!({ "id": table, "edges": "all", "color": pen, "width": 3, "from": [2, 0] }), &person()).unwrap();
}

#[test]
fn a_duration_in_seconds_is_refused_not_stored_as_the_default() {
    let (mut doc, _, rect) = deck();
    refused(&mut doc, "animation.add", json!({ "ids": [rect], "effect": "fade", "duration": 1.5 }), &["`duration`", "1.5", "milliseconds"]);
    refused(&mut doc, "animation.add", json!({ "ids": [rect], "effect": "fade", "delay": "250" }), &["`delay`"]);
    doc.execute_as("animation.add", json!({ "ids": [rect], "effect": "fade", "duration": 1500, "delay": 250.0 }), &person()).unwrap();
    refused(&mut doc, "animation.timing", json!({ "index": 0, "duration": 0.75 }), &["`duration`"]);
    refused(&mut doc, "animation.timing", json!({ "index": "0", "duration": 750 }), &["`index`"]);
    let listed = doc.execute("animation.get", json!({})).unwrap().to_string();
    assert!(listed.contains("1500") && listed.contains("250"), "{listed}");
    refused(&mut doc, "transition.set", json!({ "kind": "fade", "duration": 0.5 }), &["`duration`"]);
    refused(&mut doc, "transition.timing", json!({ "advanceAfter": "5000" }), &["`advanceAfter`"]);
    refused(&mut doc, "transition.timing", json!({ "duration": 700.5 }), &["`duration`"]);
}

#[test]
fn a_theme_font_that_is_no_family_name_is_refused_not_read_as_the_major() {
    let (mut doc, _, _) = deck();
    refused(&mut doc, "theme.fonts", json!({ "major": "Georgia", "minor": { "latin": "Arial" } }), &["`minor`", "latin"]);
    refused(&mut doc, "theme.fonts", json!({ "major": ["Georgia"], "minor": "Arial" }), &["`major`"]);
    refused(&mut doc, "theme.fonts", json!({ "name": "Office", "major": "Georgia" }), &["`name`", "`major`"]);
    doc.execute_as("theme.fonts", json!({ "major": "Georgia", "minor": "Arial" }), &person()).unwrap();
}

/// A top-level parameter of another kind than its schema declares is refused for the person too,
/// as kition-headless's gate refuses it for an agent.
#[test]
fn a_value_of_the_wrong_kind_is_refused_for_every_caller() {
    let (mut doc, _, rect) = deck();
    doc.execute("edit.select", json!({ "ids": [rect] })).unwrap();
    refused(&mut doc, "shape.adjust", json!({ "index": 0, "value": "5000" }), &["`value`"]);
    refused(&mut doc, "shape.adjust", json!({ "index": "0", "value": 5000 }), &["`index`"]);
    refused(&mut doc, "format.columns", json!({ "count": "2" }), &["`count`"]);
}

/// The schemas say what the handlers take: a table's row and column are whole numbers; the
/// editor's cell is `[row, column]` or `{row, column}`; a duration is whole milliseconds; a
/// theme's fonts are family names.
#[test]
fn the_schemas_declare_the_forms_the_handlers_take() {
    let doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let commands = doc.commands();
    let schema = |id: &str| commands.iter().find(|command| command.id == id).and_then(|command| command.schema.clone()).unwrap();
    for (id, key) in [("table.insertRowAbove", "row"), ("table.deleteColumn", "column"), ("table.rowHeight", "row"), ("table.columnWidth", "column")]
    {
        assert_eq!(schema(id)[key]["type"], "integer", "{id} {key}");
    }
    let select = schema("table.selectCells");
    for key in ["from", "to"] {
        let forms: Vec<&str> = select[key]["oneOf"].as_array().unwrap().iter().filter_map(|form| form["type"].as_str()).collect();
        assert_eq!(forms, ["array", "object"], "table.selectCells {key}: {select}");
        assert!(select[key].get("required").is_none(), "table.selectCells starts at the first cell without `{key}`");
    }
    for (id, key) in [("animation.add", "duration"), ("animation.timing", "delay"), ("transition.set", "duration")] {
        assert_eq!(schema(id)[key]["type"], "integer", "{id} {key}");
    }
    for key in ["major", "minor"] {
        assert_eq!(schema("theme.fonts")[key]["type"], "string", "theme.fonts {key}");
    }
    for command in &commands {
        if let Some(schema) = &command.schema {
            kition_kit::schema::validate(schema).unwrap_or_else(|error| panic!("{}: {error}", command.id));
        }
    }
}

/// A deck whose slide has speaker notes.
fn deck_with_notes() -> SlideDocument {
    let (mut doc, _, _) = deck();
    doc.execute_as("slide.notes", json!({ "text": "Speak slowly" }), &person()).unwrap();
    doc
}

/// Text in another form than a string is refused, never written as no text: the notes, an
/// outline and a name stay as they were (problems-1223).
#[test]
fn text_in_another_form_is_refused_not_written_as_empty() {
    let mut doc = deck_with_notes();
    let office = json!({ "paragraphs": [{ "runs": [{ "text": "Welcome everyone" }] }] });
    refused(&mut doc, "slide.notes", json!({ "text": office }), &["`text`", "string"]);
    refused(&mut doc, "slide.notes", json!({ "text": ["Welcome"] }), &["`text`", "string"]);
    refused(&mut doc, "slide.fromOutline", json!({ "text": office }), &["`text`", "string"]);
    refused(&mut doc, "slide.fromOutline", json!({ "text": ["One", "Two"] }), &["`text`", "string"]);
    refused(&mut doc, "edit.pasteText", json!({ "text": office }), &["`text`", "string"]);
    refused(&mut doc, "artText.insert", json!({ "text": office }), &["`text`", "string"]);
    // An empty string is the way to clear the notes; it is a text.
    doc.execute_as("slide.notes", json!({ "text": "" }), &person()).unwrap();
}

/// A text or a name the command cannot do without is asked for, not taken as empty.
#[test]
fn a_text_left_out_is_asked_for_not_written_as_empty() {
    let mut doc = deck_with_notes();
    refused(&mut doc, "slide.notes", json!({}), &["missing `text`"]);
    refused(&mut doc, "slide.fromOutline", json!({}), &["missing `text`"]);
    refused(&mut doc, "slide.rename", json!({}), &["missing `name`"]);
    let section = doc.execute_as("section.add", json!({ "name": "Opening" }), &person()).unwrap()["id"].clone();
    refused(&mut doc, "section.rename", json!({ "id": section }), &["missing `name`"]);
}

/// The texts and numbers inside a list: one in another form is refused, not dropped or left blank.
#[test]
fn a_list_item_in_another_form_is_refused_not_left_out() {
    let (mut doc, _, _) = deck();
    refused(&mut doc, "table.insert", json!({ "data": [["Region", 12]] }), &["`data`", "12"]);
    refused(&mut doc, "table.insert", json!({ "data": ["Region"] }), &["`data`", "Region"]);
    refused(&mut doc, "smartGraphic.insert", json!({ "items": ["Plan", { "text": "Build" }] }), &["`items`", "Build"]);
    let series = |series: Value| json!({ "kind": "column", "categories": ["A", "B"], "series": [series] });
    refused(&mut doc, "chart.insert", series(json!({ "name": "Sales", "values": "1, 2" })), &["`series.values`"]);
    refused(&mut doc, "chart.insert", series(json!({ "name": "Sales", "values": [1, "2"] })), &["`series.values`", "\"2\""]);
    refused(&mut doc, "chart.insert", series(json!({ "name": { "ref": "B1" }, "values": [1, 2] })), &["`series.name`"]);
    refused(&mut doc, "chart.insert", series(json!({ "name": "Sales", "values": [1, 2], "kind": 3 })), &["`series.kind`"]);
    refused(&mut doc, "chart.insert", series(json!({ "name": "Sales", "values": [1, 2], "totals": ["1"] })), &["`series.totals`"]);
    refused(&mut doc, "chart.insert", json!({ "kind": "column", "categories": [{ "text": "A" }] }), &["`categories`"]);
    refused(&mut doc, "chart.insert", json!({ "kind": "column", "title": { "text": "Sales" } }), &["`title`"]);
    // A gap in the values and a year as a category are what they say.
    let chart = doc
        .execute_as("chart.insert", json!({ "categories": [2024, "2025"], "series": [{ "name": "Sales", "values": [1, null] }] }), &person())
        .unwrap();
    refused(&mut doc, "chart.data", json!({ "id": chart["id"], "categories": [["A"]] }), &["`categories`"]);
    refused(&mut doc, "chart.data", json!({ "id": chart["id"], "series": [{ "name": "Sales", "values": { "0": 1 } }] }), &["`series.values`"]);
}

/// A kind of border or bevel in another form is refused, not passed over.
#[test]
fn a_border_or_bevel_in_another_form_is_refused_not_passed_over() {
    let (mut doc, table, rect) = deck();
    refused(&mut doc, "table.cellFormat", json!({ "id": table, "border": { "edges": "all" } }), &["`border`"]);
    refused(&mut doc, "shape.effects", json!({ "ids": [rect], "bevel": true }), &["`bevel`"]);
}

/// Every command's `text` says its form: a text the schema left open was offered to an agent as
/// the text object `{paragraphs}`, which these commands do not take. (`drawing.chart`'s is the
/// marks its text takes, `office.Chart.TextMarks`.)
#[test]
fn every_text_parameter_declares_its_form() {
    let doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let open: Vec<String> = doc
        .commands()
        .iter()
        .filter(|command| command.id != "drawing.chart" && command.schema.as_ref().is_some_and(|schema| schema["text"]["type"] == "json"))
        .map(|command| command.id.to_string())
        .collect();
    assert_eq!(open, Vec::<String>::new(), "commands whose `text` has no declared form");
    let commands = doc.commands();
    for id in ["slide.notes", "slide.fromOutline"] {
        let schema = commands.iter().find(|command| command.id == id).and_then(|command| command.schema.clone()).unwrap();
        assert_eq!(schema["text"]["type"], "string", "{id}: {schema}");
    }
}
