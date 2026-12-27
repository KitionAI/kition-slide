//! Filling in a template is writing words: an object's new words take the look of those they
//! replace, a whole table's are written in one step, and a text a template sets on its own picture
//! is judged as it is drawn.
use kition_slide_engine::Session;
use kition_slide_model::{Shape, ShapeKind};
use serde_json::{Value, json};

fn described(s: &mut Session, id: &Value) -> Value {
    s.execute("drawing.describe", &json!({ "ids": [id] })).unwrap()["objects"][0].clone()
}

/// A paragraph's `level` left out stays, as its other members do; one given is set.
#[test]
fn new_words_keep_a_paragraphs_level_and_look() {
    let mut s = Session::with_new();
    let text = json!({ "paragraphs": [{ "level": 2, "align": "right", "bullet": { "kind": "character", "character": "•" },
        "runs": [{ "text": "Sample text", "fontSize": 21.0, "bold": true, "color": { "theme": "accent2" } }] }] });
    let frame = json!({ "x": 60, "y": 60, "width": 400, "height": 80 });
    let id = s.execute("drawing.insert", &json!({ "kind": "textBox", "frame": frame, "text": text })).unwrap()["id"].clone();
    let words = |text: &str| json!({ "ids": [id], "text": { "paragraphs": [{ "runs": [{ "text": text }] }] } });
    s.execute("drawing.text", &words("Harbour works")).unwrap();
    let mut kept = text["paragraphs"].clone();
    kept[0]["runs"][0]["text"] = json!("Harbour works");
    assert_eq!(described(&mut s, &id)["text"]["paragraphs"], kept);
    let top = json!({ "ids": [id], "text": { "paragraphs": [{ "level": 0, "runs": [{ "text": "Harbour works" }] }] } });
    s.execute("drawing.text", &top).unwrap();
    assert_eq!(described(&mut s, &id)["text"]["paragraphs"][0].get("level"), None);
}

#[test]
fn a_tables_words_are_written_in_one_step_and_keep_their_look() {
    let mut s = Session::with_new();
    let frame = json!({ "x": 40, "y": 40, "width": 600, "height": 120 });
    let table = json!({ "cells": [["Workstream", "Owner"], ["Sample one", "Name"], ["Sample two", "Name"]] });
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "frame": frame, "table": table })).unwrap()["id"].clone();
    let look = json!({ "paragraphs": [{ "align": "center", "runs": [{ "text": "Sample one", "fontSize": 15, "italic": true, "color": { "rgb": "#166534" } }] }] });
    s.execute("drawing.text", &json!({ "ids": [id], "cell": { "row": 1, "column": 0 }, "text": look })).unwrap();
    let cells = json!([["Workstream", "Owner"], ["Dredging\nEast quay", "Ada"], ["", "Name"]]);
    s.execute("drawing.text", &json!({ "ids": [id], "cells": cells })).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"], cells);
    let local = id.as_str().map(str::to_owned);
    let st = s.doc().unwrap();
    let shape = kition_slide_engine::cmd::drawing::object_id;
    let table = st.shapes().iter().find(|sh| Some(shape(st, sh.id)) == local).map(|sh| &sh.kind);
    let Some(ShapeKind::Table(table)) = table else { panic!("the table") };
    let cell = &table.rows[1].cells[0].text;
    assert_eq!(cell.paragraphs.len(), 2, "a line break starts a paragraph: {cell:?}");
    for paragraph in &cell.paragraphs {
        let props = &paragraph.runs[0].props;
        assert_eq!((props.font_size, props.italic), (Some(15.0), Some(true)), "{paragraph:?}");
        assert_eq!(paragraph.props.align, Some(kition_slide_model::text::Align::Center));
    }
    // One step of its own to undo.
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"][2], json!(["Sample two", "Name"]));

    for (given, says) in [
        (json!({ "ids": [id], "cells": [["Workstream", "Owner"]] }), "has 3 rows and 2 columns"),
        (json!({ "ids": [id], "cells": [["a", "b"], ["c", null], ["d", "e"]] }), "`cells[1][1]` is null"),
    ] {
        let error = s.execute("drawing.text", &given).unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
    }
    let shape = s.execute("drawing.insert", &json!({ "kind": "textBox", "frame": frame })).unwrap()["id"].clone();
    let error = s.execute("drawing.text", &json!({ "ids": [shape], "cells": [["a"]] })).unwrap_err().to_string();
    assert!(error.contains("is not a table"), "{error}");
}

/// The words of a merged cell are in its first; the cells it covers are written empty.
#[test]
fn the_cells_a_merge_covers_take_no_words() {
    let mut s = Session::with_new();
    let frame = json!({ "x": 40, "y": 40, "width": 600, "height": 120 });
    let table = json!({ "cells": [["Plan", ""], ["A", "B"]] });
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "frame": frame, "table": table })).unwrap()["id"].clone();
    // The table just inserted is the selected one.
    s.execute("table.merge", &json!({ "from": [0, 0], "to": [0, 1] })).unwrap();
    s.execute("drawing.text", &json!({ "ids": [id], "cells": [["Works", ""], ["C", "D"]] })).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"], json!([["Works", ""], ["C", "D"]]));
    let error = s.execute("drawing.text", &json!({ "ids": [id], "cells": [["Works", "more"], ["C", "D"]] })).unwrap_err().to_string();
    assert!(error.contains("`cells[0][1]` is part of the merged cell {row: 0, column: 0}"), "{error}");
}

/// The table `id` names, as the engine holds it.
fn table_of(s: &Session, id: &Value) -> kition_slide_model::Table {
    match &table_shape(s, id).kind {
        ShapeKind::Table(table) => table.clone(),
        other => panic!("not a table: {other:?}"),
    }
}

fn table_shape<'a>(s: &'a Session, id: &Value) -> &'a Shape {
    let st = s.doc().unwrap();
    let named = |sh: &&Shape| Some(kition_slide_engine::cmd::drawing::object_id(st, sh.id).as_str()) == id.as_str();
    st.shapes().iter().find(named).unwrap()
}

fn table_cells(s: &mut Session) -> Value {
    let all = s.execute("drawing.describe", &json!({})).unwrap();
    let table = all["objects"].as_array().unwrap().iter().find(|shape| shape["kind"] == "table").unwrap();
    table["table"]["cells"].clone()
}

#[test]
fn table_cells_use_the_editors_line_endings() {
    let mut s = Session::with_new();
    let table = json!({"cells": [["North\r\nSouth", "West\rEast"]]});
    let id = s.execute("drawing.insert", &json!({"kind": "table", "table": table})).unwrap()["id"].clone();
    let number = table_shape(&s, &id).id.0;
    assert_eq!(described(&mut s, &id)["table"]["cells"], json!([["North\nSouth", "West\nEast"]]));

    let changed = json!([["A\r\n\r\nB", "C\rD\n"]]);
    s.execute("drawing.text", &json!({"ids": [id], "cells": changed})).unwrap();
    let row = json!([["E\rF", "G\r\nH"]]);
    s.execute("table.insertRowBelow", &json!({"id": number, "row": 0, "cells": row})).unwrap();
    let cells = json!([["A\n\nB", "C\nD\n"], ["E\nF", "G\nH"]]);
    assert_eq!(described(&mut s, &id)["table"]["cells"], cells);
    let t = table_of(&s, &id);
    assert_eq!(t.rows[0].cells[0].text.paragraphs.len(), 3);
    assert_eq!(t.rows[1].cells[0].text.paragraphs.len(), 2);
    let saved = s.execute("file.saveBytes", &json!({"format": "pptx"})).unwrap();
    let mut reopened = Session::with_new();
    reopened.execute("file.openBytes", &json!({"name": "Lines.pptx", "data": saved["data"]})).unwrap();
    assert_eq!(table_cells(&mut reopened), cells);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"], json!([["A\n\nB", "C\nD\n"]]));
}

#[test]
fn table_insert_uses_the_same_line_endings_as_drawing_insert() {
    let mut s = Session::with_new();
    s.execute("table.insert", &json!({"data": [["A\r\nB", "C\rD"]]})).unwrap();
    assert_eq!(table_cells(&mut s), json!([["A\nB", "C\nD"]]));
}

/// A cell's text given back as it was read is not written: its runs keep their look, also when they
/// hold a line ending of another kind.
#[test]
fn words_given_back_as_they_were_read_keep_every_run() {
    let mut s = Session::with_new();
    let table = json!({ "cells": [["", "Before"]] });
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "table": table })).unwrap()["id"].clone();
    let number = table_shape(&s, &id).id.0;
    let runs = json!([{ "text": "North ", "bold": true }, { "text": "East\rWest", "italic": true }]);
    s.execute("drawing.text", &json!({ "ids": [id], "cell": { "row": 0, "column": 0 }, "text": { "paragraphs": [{ "runs": runs }] } })).unwrap();
    let before = table_of(&s, &id).rows[0].cells[0].clone();
    assert_eq!(before.text.paragraphs[0].runs.len(), 2, "{before:?}");

    let read = described(&mut s, &id)["table"]["cells"].clone();
    assert_eq!(read[0][0], json!("North East\rWest"));
    s.execute("drawing.text", &json!({ "ids": [id], "cells": [[read[0][0], "After"]] })).unwrap();
    assert_eq!(table_of(&s, &id).rows[0].cells[0], before);
    assert_eq!(described(&mut s, &id)["table"]["cells"][0][1], json!("After"));
    s.execute("text.set", &json!({ "id": number, "cell": [0, 0], "text": read[0][0] })).unwrap();
    assert_eq!(table_of(&s, &id).rows[0].cells[0], before);

    // Two paragraphs given back with Windows line endings are the same two.
    let two = json!([{ "runs": [{ "text": "North", "bold": true }] }, { "runs": [{ "text": "East", "italic": true }] }]);
    s.execute("drawing.text", &json!({ "ids": [id], "cell": { "row": 0, "column": 0 }, "text": { "paragraphs": two } })).unwrap();
    let before = table_of(&s, &id).rows[0].cells[0].clone();
    s.execute("drawing.text", &json!({ "ids": [id], "cells": [["North\r\nEast", "Done"]] })).unwrap();
    s.execute("text.set", &json!({ "id": number, "cell": [0, 0], "text": "North\r\nEast" })).unwrap();
    assert_eq!(table_of(&s, &id).rows[0].cells[0], before);
}

/// Every way of writing plain text takes the three line endings for the same one.
#[test]
fn plain_text_means_the_same_with_any_line_ending() {
    let mut s = Session::with_new();
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "table": { "cells": [["", ""]] } })).unwrap()["id"].clone();
    let number = table_shape(&s, &id).id.0;
    s.execute("text.set", &json!({ "id": number, "cell": [0, 0], "text": "West\rEast\r\n\r\nSouth" })).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"][0][0], json!("West\nEast\n\nSouth"));
    assert_eq!(table_of(&s, &id).rows[0].cells[0].text.paragraphs.len(), 4);
    let saved = s.execute("file.saveBytes", &json!({ "format": "pptx" })).unwrap();
    let mut reopened = Session::with_new();
    reopened.execute("file.openBytes", &json!({ "name": "Lines.pptx", "data": saved["data"] })).unwrap();
    let again = reopened.doc().unwrap().shapes().iter().find_map(|sh| if let ShapeKind::Table(t) = &sh.kind { Some(t.clone()) } else { None });
    assert_eq!(again.unwrap().rows[0].cells[0].text.paragraphs.len(), 4);

    // The table of a page, on a new slide and on an empty one that takes the page.
    let page = |end: &str| {
        let cell = format!("West{end}East");
        json!({ "component": "table", "title": "Routes", "rows": [["Way", "Days"], [cell, "3"]] })
    };
    let made = |command: &str, end: &str| {
        let mut s = Session::with_new();
        if command == "slide.layout" {
            s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
        }
        s.execute(command, &json!({ "layout": "blank", "page": page(end) })).unwrap();
        table_cells(&mut s)
    };
    for command in ["slide.new", "slide.layout"] {
        let lines = made(command, "\n");
        assert!(!lines.to_string().contains("\\r") && lines.to_string().contains("West"), "{lines}");
        assert_eq!((made(command, "\r"), made(command, "\r\n")), (lines.clone(), lines), "{command}");
    }
}

/// The size of a new table's text counts every line of a cell: two short lines take two.
#[test]
fn a_new_tables_text_size_counts_the_lines_of_a_cell() {
    let mut s = Session::with_new();
    let mut size = |text: &str| {
        let frame = json!({ "x": 60, "y": 60, "width": 50, "height": 45 });
        let id = s.execute("drawing.insert", &json!({ "kind": "table", "frame": frame, "table": { "cells": [[text]] } })).unwrap()["id"].clone();
        described(&mut s, &id)["table"]["textSize"].clone()
    };
    assert_eq!(size("A"), json!(18.0));
    // Two lines at 18 pt are 50.4 pt high with the cell's insets; at 15 pt they are 43.2 pt.
    for text in ["A\nB", "A\rB", "A\r\nB"] {
        assert_eq!(size(text), json!(15.0), "{text:?}");
    }
}

/// A text of more lines than a `.pptx` is read with is refused; its end was gone from the file read
/// again.
#[test]
fn a_cell_of_too_many_lines_is_refused() {
    let mut s = Session::with_new();
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "table": { "cells": [["Plan"]] } })).unwrap()["id"].clone();
    let before = table_of(&s, &id);
    let long = format!("{}END", "\r".repeat(100_000));
    for (command, given) in [
        ("drawing.text", json!({ "ids": [id], "cells": [[long]] })),
        ("text.set", json!({ "id": table_shape(&s, &id).id.0, "cell": [0, 0], "text": long })),
        ("table.insert", json!({ "data": [[long]] })),
        ("drawing.insert", json!({ "kind": "table", "table": { "cells": [[long]] } })),
    ] {
        let error = s.execute(command, &given).unwrap_err().to_string();
        assert!(error.contains("100001 lines") && error.contains("at most 100000"), "{command}: {error}");
    }
    assert_eq!(table_of(&s, &id), before);
}

/// A new row or column looks as the one beside it, and new rows are written with their words.
#[test]
fn a_new_row_looks_as_the_one_beside_it_and_takes_its_words() {
    let mut s = Session::with_new();
    let frame = json!({ "x": 40, "y": 40, "width": 600, "height": 120 });
    let table = json!({ "cells": [["Workstream", "Cost"], ["Sample one", "10.00"]] });
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "frame": frame, "table": table })).unwrap()["id"].clone();
    let look =
        json!({ "paragraphs": [{ "align": "right", "runs": [{ "text": "10.00", "fontSize": 15, "italic": true, "color": { "rgb": "#166534" } }] }] });
    s.execute("drawing.text", &json!({ "ids": [id], "cell": { "row": 1, "column": 1 }, "text": look })).unwrap();
    // What `table.*` names the table by in the engine.
    let number = table_shape(&s, &id).id.0;
    s.execute("table.cellFill", &json!({ "id": number, "cells": [[1, 1]], "fill": { "color": { "rgb": "#DCFCE7" } } })).unwrap();
    let source = table_of(&s, &id).rows[1].cells[1].clone();
    let kept = |cell: &kition_slide_model::Cell, words: &str| {
        let paragraph = &cell.text.paragraphs[0];
        assert_eq!(paragraph.props.align, Some(kition_slide_model::text::Align::Right), "{cell:?}");
        let (props, written) = (&paragraph.runs[0].props, paragraph.runs.iter().map(|run| run.text.as_str()).collect::<String>());
        assert_eq!((written.as_str(), props.font_size, props.italic), (words, Some(15.0), Some(true)), "{cell:?}");
        assert_eq!(props, &source.text.paragraphs[0].runs[0].props, "the colour and the font too");
        assert!(cell.fill.is_some() && (&cell.fill, &cell.borders) == (&source.fill, &source.borders), "{cell:?}");
    };

    let rows = json!([["Dredging", "120.00"], ["Piling", "35.50"]]);
    s.execute("table.insertRowBelow", &json!({ "id": number, "row": 1, "cells": rows })).unwrap();
    let all = json!([["Workstream", "Cost"], ["Sample one", "10.00"], ["Dredging", "120.00"], ["Piling", "35.50"]]);
    assert_eq!(described(&mut s, &id)["table"]["cells"], all);
    let t = table_of(&s, &id);
    kept(&t.rows[2].cells[1], "120.00");
    kept(&t.rows[3].cells[1], "35.50");
    // One step of its own to undo.
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(table_of(&s, &id).rows.len(), 2);

    // Without words the look waits for them, and a new column takes it from the one beside it.
    s.execute("table.insertRowAbove", &json!({ "id": number, "row": 1 })).unwrap();
    s.execute("table.insertColumnRight", &json!({ "id": number, "row": 1, "column": 1 })).unwrap();
    let words = json!([["Workstream", "Cost", "Paid"], ["Survey", "8.00", "7.00"], ["Sample one", "10.00", "9.00"]]);
    s.execute("drawing.text", &json!({ "ids": [id], "cells": words })).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"], words);
    let t = table_of(&s, &id);
    for (cell, words) in [((1, 1), "8.00"), ((1, 2), "7.00"), ((2, 2), "9.00")] {
        kept(&t.rows[cell.0].cells[cell.1], words);
    }
}

/// Words that do not fit the table are refused, and nothing of them is written.
#[test]
fn new_rows_that_do_not_fit_leave_the_table_as_it_was() {
    let mut s = Session::with_new();
    let frame = json!({ "x": 40, "y": 40, "width": 600, "height": 120 });
    let table = json!({ "cells": [["Plan", "", "Owner"], ["A", "", "C"], ["D", "E", "F"]] });
    let id = s.execute("drawing.insert", &json!({ "kind": "table", "frame": frame, "table": table })).unwrap()["id"].clone();
    let number = table_shape(&s, &id).id.0;
    s.execute("table.merge", &json!({ "id": number, "from": [0, 0], "to": [1, 0] })).unwrap();
    let before = table_of(&s, &id);
    for (given, says) in [
        (json!([["Works", "x", "y"], ["Survey", "Ada"]]), "`cells[1]` has 2 texts, and the table has 3 columns"),
        (json!([["Works", null, "y"]]), "`cells[0][1]` is null"),
        (json!(["Works", "x", "y"]), "`cells[0]` is \"Works\""),
        (json!([]), "`cells` is the new rows' texts"),
        // Below the merge's first row the new one is a part of it.
        (json!([["Works", "x", "y"]]), "`cells[0][0]` is part of the merged cell {row: 0, column: 0}: write its words there"),
    ] {
        let error = s.execute("table.insertRowBelow", &json!({ "id": number, "row": 0, "cells": given })).unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
        assert_eq!(table_of(&s, &id), before);
    }
    s.execute("table.insertRowBelow", &json!({ "id": number, "row": 0, "cells": [["", "x", "y"]] })).unwrap();
    assert_eq!(described(&mut s, &id)["table"]["cells"][1], json!(["", "x", "y"]));
}

/// A picture, its left half black and its right half white.
fn halves() -> Vec<u8> {
    let image = image::RgbImage::from_fn(96, 54, |x, _| image::Rgb(if x < 48 { [0, 0, 0] } else { [255, 255, 255] }));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// White words on the dark side of a picture read well, though the picture's average is grey; on
/// its bright side they do not. A picture over the whole slide leaves no empty space to fill.
#[test]
fn words_on_a_picture_are_judged_where_they_stand() {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({ "layout": "blank" })).unwrap();
    let size = s.doc().unwrap().doc.slide_size;
    s.edit(|doc, sel| {
        let media = doc.add_media("halves.png", "image/png", halves());
        let picture = Shape {
            name: "Photograph".into(),
            xfrm: Some(kition_slide_geom::Xfrm::new(0.0, 0.0, size.width, size.height)),
            kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(media) },
            ..Default::default()
        };
        let id = doc.slides[sel.slide].layout;
        for master in &mut doc.masters {
            if let Some(layout) = std::sync::Arc::make_mut(master).layouts.iter_mut().find(|layout| layout.id == id) {
                layout.shapes.insert(0, picture.clone());
            }
        }
        Ok(())
    })
    .unwrap();
    let mut words = |x: f64| {
        let text = json!({ "paragraphs": [{ "runs": [{ "text": "Harbour", "fontSize": 20, "color": { "rgb": "#FFFFFF" } }] }] });
        let frame = json!({ "x": x, "y": 200, "width": 160, "height": 40 });
        s.execute("drawing.insert", &json!({ "kind": "textBox", "frame": frame, "text": text })).unwrap()["id"].clone()
    };
    let (dark, bright) = (words(120.0), words(640.0));
    let st = s.doc().unwrap();
    let advice = kition_slide_engine::design::slide_advice(&st.doc, st.selection.slide);
    let low = advice.iter().find(|a| a["code"] == "design.low-contrast").unwrap_or_else(|| panic!("{advice:?}"));
    let named: Vec<String> = low["shapes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| kition_slide_engine::cmd::drawing::object_id(st, kition_slide_model::ShapeId(u32::try_from(id.as_u64().unwrap()).unwrap())))
        .collect();
    assert_eq!(named, [bright.as_str().unwrap()], "not {dark}: {advice:?}");
    assert!(!advice.iter().any(|a| a["code"] == "design.empty-space"), "{advice:?}");
}
