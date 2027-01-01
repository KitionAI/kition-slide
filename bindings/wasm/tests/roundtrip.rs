//! Core editing survives save and reopen: each test edits a new deck only through engine commands
//! (as the editor and the agent do), checks the edit took, saves it as .kslide and as .pptx, opens
//! each saved file again and compares the deck before and after.
//!
//! The comparison is `file.inspect` plus, for every slide, `slide.inspect` and `shape.inspect`
//! of each of its shapes (geometry, text, paragraph and run properties, tables, fills). Left out:
//! object ids and refs (a .pptx gives every object a new one), the selection and undo state, and
//! the slide's design advice (derived from the content and naming shapes by id), the deck's title
//! (its file name) and a shape's `autofitInput` (a cache key recomputed on open).
//!
//! A .pptx states some things the model leaves implicit; `equivalent` writes both sides the same
//! way before comparing, and nothing else is forgiven:
//! - a shape's own text with no vertical alignment shows center (shapes) or top (text boxes, tables) in Kition
//!   (`resolve::body`); the .pptx writes that alignment out and reads it back explicitly
//!   (`write/shapes.rs`, `read/shapes.rs`);
//! - a text body with no paragraph is written with one empty paragraph, which the schema requires;
//! - an animation with no preset subtype is subtype 0 (`read/timing.rs`, `write/timing.rs`);
//! - sizes are compared to 1e-6 pt: a .pptx holds them in whole EMUs.

use kition_kit::KitDocument;
use kition_kit::session::model::Exchange;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn exec(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

#[test]
fn change_case_follows_the_full_selection() {
    for (word, mode, converted) in [("Straße", "upper", "STRASSE"), ("İzmir", "lower", "i\u{307}zmir"), ("Road", "upper", "ROAD")] {
        for backward in [false, true] {
            let mut doc = new_deck();
            let id = id_of(&exec(&mut doc, "textBox.insert", json!({"text": format!("A {word} B")})));
            exec(&mut doc, "text.edit", json!({"id": id}));
            let end = 2 + word.chars().count();
            let (a, b) = if backward { (end, 2) } else { (2, end) };
            exec(&mut doc, "text.select", json!({"anchor":[0,a],"caret":[0,b]}));
            exec(&mut doc, "format.case", json!({"mode":mode}));
            assert_eq!(exec(&mut doc, "edit.copy", json!({}))["text"], converted);
            exec(&mut doc, "text.insert", json!({"text":"New"}));
            assert_eq!(exec(&mut doc, "text.get", json!({"id":id}))["text"], "A New B");
        }
    }
}

fn new_deck() -> SlideDocument {
    SlideDocument::create("Deck.kslide", 960, 540).unwrap_or_else(|error| panic!("{error}"))
}

fn id_of(answer: &Value) -> Value {
    answer["id"].clone()
}

/// Drops the keys a reopened file may change for reasons other than lost content.
fn strip(value: &mut Value) {
    match value {
        Value::Object(object) => {
            for volatile in ["id", "ref", "selection", "dirty", "redo", "undo", "path", "design"] {
                object.remove(volatile);
            }
            object.values_mut().for_each(strip);
        }
        Value::Array(items) => items.iter_mut().for_each(strip),
        _ => {}
    }
}

/// Writes what a .pptx makes explicit the way it does (see the module comment).
fn equivalent(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if let Some(shape) = object.get_mut("shape").and_then(Value::as_object_mut) {
                let own = shape.get("placeholder").is_none_or(Value::is_null);
                let top = shape["kind"] == json!("textBox") || shape["kind"] == json!("table");
                if let Some(text) = shape.get_mut("text").and_then(Value::as_object_mut) {
                    if own && text.get("verticalAlign").is_none_or(Value::is_null) {
                        text.insert("verticalAlign".into(), json!(if top { "top" } else { "center" }));
                    }
                    if text.get("paragraphs") == Some(&json!([])) {
                        text.insert("paragraphs".into(), json!([{ "runs": [] }]));
                    }
                }
                shape.remove("autofitInput");
            }
            if let Some(subtype) = object.get_mut("presetSubtype")
                && subtype.is_null()
            {
                *subtype = json!(0);
            }
            object.values_mut().for_each(equivalent);
        }
        Value::Array(items) => items.iter_mut().for_each(equivalent),
        Value::Number(number) => {
            if let Some(float) = number.as_f64().filter(|_| number.is_f64()) {
                *value = json!((float * 1e6).round() / 1e6);
            }
        }
        _ => {}
    }
}

fn state(doc: &mut SlideDocument) -> Value {
    let mut deck = exec(doc, "file.inspect", json!({}));
    let count = deck["slides"].as_array().map_or(0, Vec::len);
    let mut slides = Vec::new();
    for index in 0..count {
        let mut slide = exec(doc, "slide.inspect", json!({ "index": index }));
        let shapes: Vec<Value> = slide["shapes"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|shape| exec(doc, "shape.inspect", json!({ "id": shape["id"], "onSlide": index + 1 })))
            .collect();
        strip(&mut slide);
        let mut shapes = Value::Array(shapes);
        strip(&mut shapes);
        slides.push(json!({ "slide": slide, "shapes": shapes }));
    }
    strip(&mut deck);
    // The deck's title is its file name, not content.
    deck.as_object_mut().map(|deck| deck.remove("title"));
    let mut state = json!({ "deck": deck, "slides": slides });
    equivalent(&mut state);
    state
}

/// Saves `doc` as `name`, opens the bytes again and asserts the deck did not change.
fn assert_survives(doc: &mut SlideDocument, name: &str) {
    let before = state(doc);
    let bytes = doc.save(Some(name)).unwrap_or_else(|error| panic!("save {name}: {error}"));
    let mut reopened = SlideDocument::open(name, &bytes).unwrap_or_else(|error| panic!("reopen {name}: {error}"));
    let after = state(&mut reopened);
    let mut changes = Vec::new();
    differences(&before, &after, "", &mut changes);
    assert!(changes.is_empty(), "the deck changed across saving and reopening {name}:\n{}", changes.join("\n"));
}

fn assert_survives_save_and_reopen(doc: &mut SlideDocument) {
    assert_survives(doc, "Round trip.kslide");
    assert_survives(doc, "Round trip.pptx");
}

/// Each JSON pointer where `before` and `after` differ, with both values.
fn differences(before: &Value, after: &Value, at: &str, out: &mut Vec<String>) {
    match (before, after) {
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys().filter(|key| !a.contains_key(*key))) {
                differences(a.get(key).unwrap_or(&Value::Null), b.get(key).unwrap_or(&Value::Null), &format!("{at}/{key}"), out);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                differences(x, y, &format!("{at}/{index}"), out);
            }
        }
        _ if before != after => out.push(format!("{at}: {before} -> {after}")),
        _ => {}
    }
}

/// The text of shape `id` on slide `slide` (counted from 1, as `onSlide` is).
fn shape_text(doc: &mut SlideDocument, id: &Value, slide: usize) -> Value {
    exec(doc, "shape.inspect", json!({ "id": id, "onSlide": slide }))["shape"]["text"].clone()
}

#[test]
fn slides_and_layouts_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "title": "Agenda", "body": "Goals\nTimeline\nBudget" }));
    exec(&mut doc, "slide.new", json!({ "title": "Timeline", "layout": "titleOnly" }));
    let slide_id = |doc: &mut SlideDocument, at: usize| exec(doc, "file.inspect", json!({}))["slides"][at]["id"].clone();
    let second = slide_id(&mut doc, 1);
    exec(&mut doc, "slide.duplicate", json!({ "ids": [second] }));
    let fourth = slide_id(&mut doc, 3);
    exec(&mut doc, "slide.move", json!({ "ids": [fourth], "to": 2 }));
    let fourth = slide_id(&mut doc, 3);
    exec(&mut doc, "slide.layout", json!({ "ids": [fourth], "layout": "sectionHeader" }));
    let deck = exec(&mut doc, "file.inspect", json!({}));
    let layouts: Vec<Value> = deck["slides"].as_array().unwrap().iter().map(|slide| slide["layout"].clone()).collect();
    // Title, Agenda, Timeline; the duplicate of Agenda goes after it; Timeline moves to second.
    assert_eq!(layouts, [json!("title"), json!("titleOnly"), json!("titleAndContent"), json!("sectionHeader")], "{deck}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn text_and_character_formatting_survive_save_and_reopen() {
    let mut doc = new_deck();
    let bold = id_of(&exec(&mut doc, "textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 400, "height": 60}, "text": "Bold and large" })));
    let italic = id_of(&exec(
        &mut doc,
        "textBox.insert",
        json!({ "frame": {"x": 60, "y": 140, "width": 400, "height": 60}, "text": "Italic, underlined, red" }),
    ));
    let font = id_of(&exec(&mut doc, "textBox.insert", json!({ "frame": {"x": 60, "y": 220, "width": 400, "height": 60}, "text": "A serif font" })));
    exec(&mut doc, "format.bold", json!({ "ids": [bold], "on": true }));
    exec(&mut doc, "format.fontSize", json!({ "ids": [bold], "fontSize": 36 }));
    exec(&mut doc, "format.italic", json!({ "ids": [italic], "on": true }));
    exec(&mut doc, "format.underline", json!({ "ids": [italic], "on": true, "style": "single" }));
    exec(&mut doc, "format.color", json!({ "ids": [italic], "color": {"rgb": "#C00000"} }));
    exec(&mut doc, "format.fontName", json!({ "ids": [font], "fontFamily": "Georgia" }));
    exec(&mut doc, "text.set", json!({ "id": font, "text": "A serif font, retyped" }));
    let text = shape_text(&mut doc, &bold, 1).to_string();
    assert!(text.contains("\"bold\":true") && text.contains("36"), "{text}");
    let text = shape_text(&mut doc, &italic, 1).to_string();
    assert!(text.contains("\"italic\":true") && text.contains("#C00000"), "{text}");
    let text = shape_text(&mut doc, &font, 1).to_string();
    assert!(text.contains("Georgia") && text.contains("retyped"), "{text}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn paste_without_words_keeps_the_text_selection() {
    for command in ["edit.paste", "edit.pasteText"] {
        for rectangle in [false, true] {
            let mut doc = new_deck();
            let id = id_of(&exec(&mut doc, "textBox.insert", json!({ "text": "Order 123 ready" })));
            if rectangle {
                exec(&mut doc, "shape.insert", json!({ "preset": "rect" }));
                assert_eq!(exec(&mut doc, "edit.copy", json!({}))["text"], "");
            }
            exec(&mut doc, "text.edit", json!({ "id": id }));
            exec(&mut doc, "text.select", json!({ "anchor": [0, 6], "caret": [0, 9] }));
            let before = exec(&mut doc, "file.inspect", json!({}));
            exec(&mut doc, command, json!({}));
            assert_eq!(exec(&mut doc, "text.get", json!({ "id": id }))["text"], "Order 123 ready");
            let after = exec(&mut doc, "file.inspect", json!({}));
            assert_eq!(after["selection"], before["selection"]);
            assert_eq!(after["undo"], before["undo"]);
            // A space is text. It still replaces exactly the selected digits in one step.
            exec(&mut doc, command, json!({ "text": " " }));
            assert_eq!(exec(&mut doc, "text.get", json!({ "id": id }))["text"], "Order   ready");
            exec(&mut doc, "edit.undo", json!({}));
            assert_eq!(exec(&mut doc, "text.get", json!({ "id": id }))["text"], "Order 123 ready");
            assert_survives_save_and_reopen(&mut doc);
        }
    }
}

#[test]
fn paragraph_formatting_survives_save_and_reopen() {
    let mut doc = new_deck();
    let centred =
        id_of(&exec(&mut doc, "textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 600, "height": 60}, "text": "A centred line" })));
    let list = id_of(&exec(
        &mut doc,
        "textBox.insert",
        json!({ "frame": {"x": 60, "y": 160, "width": 600, "height": 160}, "text": "First\nSecond\nThird" }),
    ));
    exec(&mut doc, "format.alignCenter", json!({ "ids": [centred] }));
    exec(&mut doc, "format.bullets", json!({ "ids": [list], "on": true }));
    exec(&mut doc, "format.indent", json!({ "ids": [list] }));
    let text = shape_text(&mut doc, &centred, 1).to_string();
    assert!(text.contains("\"ctr\"") || text.contains("center"), "{text}");
    let text = shape_text(&mut doc, &list, 1).to_string();
    assert!(text.contains("bullet") || text.contains("buChar"), "{text}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn shapes_survive_save_and_reopen() {
    let mut doc = new_deck();
    let card = id_of(&exec(
        &mut doc,
        "shape.insert",
        json!({ "preset": "roundRect", "frame": {"x": 80, "y": 80, "width": 240, "height": 120}, "text": "Card" }),
    ));
    let arrow = id_of(&exec(&mut doc, "shape.insert", json!({ "preset": "rightArrow", "frame": {"x": 360, "y": 110, "width": 160, "height": 60} })));
    exec(&mut doc, "shape.setFrame", json!({ "ids": [card], "frame": {"x": 100, "y": 90, "width": 260, "height": 140}}));
    exec(&mut doc, "shape.rotate", json!({ "ids": [arrow], "rotation": 30 }));
    let card_now = exec(&mut doc, "shape.inspect", json!({ "id": card, "onSlide": 1 }));
    assert_eq!(card_now["shape"]["frame"], json!({ "x": 100.0, "y": 90.0, "width": 260.0, "height": 140.0 }), "{card_now}");
    assert_eq!(card_now["shape"]["geometry"]["preset"], json!("roundRect"), "{card_now}");
    let arrow_now = exec(&mut doc, "shape.inspect", json!({ "id": arrow, "onSlide": 1 }));
    assert!(arrow_now.to_string().contains("30"), "{arrow_now}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn tables_survive_save_and_reopen() {
    let mut doc = new_deck();
    let table =
        id_of(&exec(&mut doc, "table.insert", json!({ "rows": 2, "columns": 2, "frame": {"x": 100, "y": 100, "width": 500, "height": 120} })));
    for (row, col, text) in [(0, 0, "Item"), (0, 1, "Price"), (1, 0, "Tea"), (1, 1, "3.50")] {
        exec(&mut doc, "text.set", json!({ "id": table, "cell": [row, col], "text": text }));
    }
    exec(&mut doc, "table.insertRowBelow", json!({ "id": table, "row": 1 }));
    exec(&mut doc, "text.set", json!({ "id": table, "cell": [2, 0], "text": "Coffee" }));
    let state = exec(&mut doc, "table.state", json!({ "id": table }));
    let shape = exec(&mut doc, "shape.inspect", json!({ "id": table, "onSlide": 1 })).to_string();
    for text in ["Item", "Price", "Tea", "3.50", "Coffee"] {
        assert!(shape.contains(text), "{text} missing: {shape}");
    }
    assert!(state.to_string().contains('3'), "three rows: {state}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn transitions_and_animations_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "title": "Moving parts", "body": "Fades in" }));
    let box_id = id_of(&exec(&mut doc, "textBox.insert", json!({ "frame": {"x": 100, "y": 400, "width": 300, "height": 60}, "text": "Appears" })));
    let second = exec(&mut doc, "file.inspect", json!({}))["slides"][1]["id"].clone();
    exec(&mut doc, "transition.set", json!({ "ids": [second], "kind": "fade", "duration": 700 }));
    exec(&mut doc, "animation.add", json!({ "ids": [box_id], "onSlide": 2, "category": "entrance", "effect": "fade" }));
    let slide = exec(&mut doc, "slide.inspect", json!({ "index": 1 }));
    assert!(slide["animations"].as_array().is_some_and(|items| !items.is_empty()), "{slide}");
    let deck = exec(&mut doc, "file.inspect", json!({}));
    assert!(!deck["slides"][1]["transition"].is_null(), "{deck}");
    assert_survives_save_and_reopen(&mut doc);
}

/// Saves `doc` as .kslide and as .pptx, opens each again and asserts `read` answers the same on
/// the reopened deck as on `doc`: for a read command's answer, and for what the deck stores that
/// [`state`] does not report.
fn assert_read_survives(doc: &mut SlideDocument, what: &str, read: impl Fn(&mut SlideDocument) -> Value) {
    let before = read(doc);
    for name in ["Round trip.kslide", "Round trip.pptx"] {
        let bytes = doc.save(Some(name)).unwrap_or_else(|error| panic!("save {name}: {error}"));
        let mut reopened = SlideDocument::open(name, &bytes).unwrap_or_else(|error| panic!("reopen {name}: {error}"));
        let after = read(&mut reopened);
        let mut changes = Vec::new();
        differences(&before, &after, "", &mut changes);
        assert!(changes.is_empty(), "{what} changed across saving and reopening {name}:\n{}", changes.join("\n"));
    }
}

/// The objects of the deck's KDM state, by id, and its root.
fn stored(doc: &mut SlideDocument) -> (Value, Value) {
    let state = Exchange::new().kdm_state(doc).unwrap_or_else(|error| panic!("{error}")).state_json().unwrap_or_else(|error| panic!("{error}"));
    let root = state["objects"].as_object().into_iter().flatten().map(|(_, object)| object).find(|object| object["$type"] == json!("SlideFile"));
    (state["objects"].clone(), root.cloned().unwrap_or_default())
}

/// What the deck stores and no inspect command reports: the slide show settings, the header and
/// footer settings, the custom shows (each its name and its slides by position, from 0) and
/// whether each slide shows its layout's and master's shapes.
fn stored_deck(doc: &mut SlideDocument) -> Value {
    let (objects, root) = stored(doc);
    let slides: Vec<Value> = root["slides"].as_array().cloned().unwrap_or_default();
    let place = |id: &str| slides.iter().position(|slide| slide.as_str() == Some(id.split('#').next().unwrap_or(id)));
    let custom: Vec<Value> = root["customShows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| objects.get(id.as_str()?))
        .map(|show| {
            let mut members: Vec<(i64, Option<usize>)> =
                show["slides"].as_object().into_iter().flatten().map(|(key, at)| (at.as_i64().unwrap_or_default(), place(key))).collect();
            members.sort();
            json!({ "name": show["name"], "slides": members.into_iter().map(|(_, slide)| slide).collect::<Vec<_>>() })
        })
        .collect();
    let shown: Vec<Value> =
        slides.iter().filter_map(|id| objects.get(id.as_str()?)).map(|slide| slide["props"]["showMasterShapes"].clone()).collect();
    json!({ "show": root["show"], "headerFooter": root["headerFooter"], "customShows": custom, "showMasterShapes": shown })
}

/// The id of the slide at `at` (from 0), as commands take it.
fn slide_at(doc: &mut SlideDocument, at: usize) -> Value {
    exec(doc, "file.inspect", json!({}))["slides"][at]["id"].clone()
}

#[test]
fn sections_survive_save_and_reopen() {
    let mut doc = new_deck();
    for title in ["Goals", "Plan", "Budget", "Close"] {
        exec(&mut doc, "slide.new", json!({ "title": title }));
    }
    // Each section's name and how many slides it holds.
    let sections = |doc: &mut SlideDocument| -> Vec<(String, usize)> {
        let deck = exec(doc, "file.inspect", json!({}));
        deck["sections"]
            .as_array()
            .unwrap_or_else(|| panic!("{deck}"))
            .iter()
            .map(|section| (section["name"].as_str().unwrap_or_default().to_owned(), section["slides"].as_array().map_or(0, Vec::len)))
            .collect()
    };
    let named = |list: &[(&str, usize)]| list.iter().map(|(name, count)| ((*name).to_owned(), *count)).collect::<Vec<_>>();
    let first = slide_at(&mut doc, 0);
    exec(&mut doc, "section.add", json!({ "name": "Draft", "slide": first }));
    let third = slide_at(&mut doc, 2);
    exec(&mut doc, "section.add", json!({ "name": "Spare", "slide": third }));
    assert_eq!(sections(&mut doc), named(&[("Draft", 2), ("Spare", 3)]));
    exec(&mut doc, "section.removeAll", json!({}));
    assert!(sections(&mut doc).is_empty(), "{}", exec(&mut doc, "file.inspect", json!({})));

    let slide = slide_at(&mut doc, 0);
    exec(&mut doc, "section.add", json!({ "name": "Intro", "slide": slide }));
    let slide = slide_at(&mut doc, 1);
    let main = id_of(&exec(&mut doc, "section.add", json!({ "name": "Main", "slide": slide })));
    let slide = slide_at(&mut doc, 3);
    let end = id_of(&exec(&mut doc, "section.add", json!({ "name": "End", "slide": slide })));
    let slide = slide_at(&mut doc, 4);
    let spare = id_of(&exec(&mut doc, "section.add", json!({ "name": "Spare", "slide": slide })));
    assert_eq!(sections(&mut doc), named(&[("Intro", 1), ("Main", 2), ("End", 1), ("Spare", 1)]));
    exec(&mut doc, "section.rename", json!({ "id": main, "name": "Body" }));
    exec(&mut doc, "section.move", json!({ "id": end, "to": 1 }));
    exec(&mut doc, "section.remove", json!({ "id": spare }));
    // End moved first, taking its slide (Budget) to the front; Spare's slide (Close) joined Body.
    assert_eq!(sections(&mut doc), named(&[("End", 1), ("Intro", 1), ("Body", 3)]));
    let deck = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!((deck["slides"][0]["title"].clone(), deck["slides"][4]["title"].clone()), (json!("Budget"), json!("Close")), "{deck}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn duplicated_slides_in_sections_stay_before_a_later_section() {
    let mut doc = new_deck();
    let first = slide_at(&mut doc, 0);
    let last = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Appendix" })));
    exec(&mut doc, "section.add", json!({ "name": "Main", "slide": first }));
    let copy = exec(&mut doc, "slide.duplicate", json!({ "ids": [first] }))["ids"][0].clone();
    exec(&mut doc, "slide.notes", json!({ "id": copy, "text": "Keep me" }));
    let extra = id_of(&exec(&mut doc, "section.add", json!({ "name": "Extra", "slide": last })));
    exec(&mut doc, "section.remove", json!({ "id": extra, "slides": true }));
    let deck = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!(deck["slides"][1]["notes"], "Keep me");
    assert_eq!(deck["sections"][0]["slides"], json!([first, copy]));
    assert_eq!(deck["slides"].as_array().map(Vec::len), Some(2));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn duplicated_slides_in_sections_follow_the_last_selected_slide() {
    let mut doc = new_deck();
    let first = slide_at(&mut doc, 0);
    let middle = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Plan" })));
    let last = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Budget" })));
    exec(&mut doc, "section.add", json!({ "name": "Intro", "slide": first }));
    exec(&mut doc, "section.add", json!({ "name": "Main", "slide": middle }));
    let copies = exec(&mut doc, "slide.duplicate", json!({ "ids": [middle, first] }))["ids"].clone();
    let deck = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!(deck["sections"][0]["slides"], json!([first]));
    assert_eq!(deck["sections"][1]["slides"], json!([middle, copies[0], copies[1], last]));
    assert_eq!(deck["slides"][3]["title"], "Plan");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn duplicated_slides_in_sections_pass_over_a_slide_in_none() {
    let mut doc = new_deck();
    let first = slide_at(&mut doc, 0);
    let middle = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Plan" })));
    let last = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Budget" })));
    exec(&mut doc, "section.add", json!({ "name": "Main", "slide": first }));
    exec(&mut doc, "section.add", json!({ "name": "Extra", "slide": middle }));
    exec(&mut doc, "slide.last", json!({}));
    exec(&mut doc, "edit.copy", json!({ "scope": "slides" }));
    let pasted = exec(&mut doc, "edit.paste", json!({ "scope": "slides" }))["ids"][0].clone();
    let copy = exec(&mut doc, "slide.duplicate", json!({ "ids": [pasted] }))["ids"][0].clone();
    let deck = exec(&mut doc, "file.inspect", json!({}));
    assert_eq!(deck["slides"][4]["id"], copy);
    assert_eq!(deck["sections"][0]["slides"], json!([first]), "not at the front of the first section");
    let extra = deck["sections"][1]["slides"].as_array().unwrap();
    assert_eq!((&extra[0], &extra[1], extra.last()), (&middle, &last, Some(&copy)));
}

#[test]
fn pasted_slides_join_the_section_of_the_slide_before_them() {
    let mut doc = new_deck();
    let first = slide_at(&mut doc, 0);
    let middle = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Plan" })));
    let last = id_of(&exec(&mut doc, "slide.new", json!({ "title": "Budget" })));
    exec(&mut doc, "section.add", json!({ "name": "Main", "slide": first }));
    exec(&mut doc, "section.add", json!({ "name": "Extra", "slide": middle }));
    let members = |doc: &mut SlideDocument| -> Vec<Value> {
        let deck = exec(doc, "file.inspect", json!({}));
        deck["sections"].as_array().unwrap().iter().map(|section| section["slides"].clone()).collect()
    };
    // Two slides, pasted after the first one.
    exec(&mut doc, "slide.selectSlides", json!({ "indices": [1, 2] }));
    exec(&mut doc, "edit.copy", json!({ "scope": "slides" }));
    exec(&mut doc, "slide.first", json!({}));
    let pasted = exec(&mut doc, "edit.paste", json!({ "scope": "slides" }))["ids"].clone();
    assert_eq!(members(&mut doc), [json!([first, pasted[0], pasted[1]]), json!([middle, last])]);
    exec(&mut doc, "edit.undo", json!({}));
    assert_eq!(members(&mut doc), [json!([first]), json!([middle, last])]);
    // A slide cut from one section and pasted in the other.
    exec(&mut doc, "slide.last", json!({}));
    exec(&mut doc, "edit.cut", json!({ "scope": "slides" }));
    exec(&mut doc, "slide.first", json!({}));
    let moved = exec(&mut doc, "edit.paste", json!({ "scope": "slides" }))["ids"][0].clone();
    assert_eq!(members(&mut doc), [json!([first, moved]), json!([middle])]);
    assert_survives_save_and_reopen(&mut doc);
    // After a slide in no section, as one from an outline is: in the section of the nearest before it.
    exec(&mut doc, "slide.go", json!({ "index": 1 }));
    exec(&mut doc, "slide.fromOutline", json!({ "text": "Notes" }));
    exec(&mut doc, "slide.go", json!({ "index": 2 }));
    let after = exec(&mut doc, "edit.paste", json!({ "scope": "slides" }))["ids"][0].clone();
    assert_eq!(slide_at(&mut doc, 3), after);
    assert_eq!(members(&mut doc)[0].as_array().unwrap().last(), Some(&after));
    assert_eq!(members(&mut doc)[1], json!([middle]));
    // A duplicate of that slide passes over it too: between the pasted slide and the one before it.
    let none = slide_at(&mut doc, 2);
    let copy = exec(&mut doc, "slide.duplicate", json!({ "ids": [none] }))["ids"][0].clone();
    assert_eq!(slide_at(&mut doc, 3), copy);
    assert_eq!(members(&mut doc), [json!([first, moved, copy, after]), json!([middle])]);
}

#[test]
fn arranged_objects_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let rect = |doc: &mut SlideDocument, x: f64, y: f64| {
        id_of(&exec(doc, "shape.insert", json!({ "preset": "rect", "frame": {"x": x, "y": y, "width": 100, "height": 60} })))
    };
    let (a, b, c, d) = (rect(&mut doc, 100.0, 100.0), rect(&mut doc, 250.0, 140.0), rect(&mut doc, 420.0, 180.0), rect(&mut doc, 600.0, 220.0));
    // The slide's shapes from back to front, and one shape as slide.inspect reads it.
    let stack = |doc: &mut SlideDocument| -> Vec<Value> {
        exec(doc, "slide.inspect", json!({ "index": 1 }))["shapes"].as_array().unwrap().iter().map(|shape| shape["id"].clone()).collect()
    };
    let read = |doc: &mut SlideDocument, id: &Value| -> Value {
        let slide = exec(doc, "slide.inspect", json!({ "index": 1 }));
        slide["shapes"].as_array().unwrap().iter().find(|shape| shape["id"] == *id).cloned().unwrap_or_else(|| panic!("no {id}: {slide}"))
    };
    exec(&mut doc, "arrange.bringToFront", json!({ "ids": [a] }));
    assert_eq!(stack(&mut doc), [b.clone(), c.clone(), d.clone(), a.clone()]);
    exec(&mut doc, "arrange.sendToBack", json!({ "ids": [d] }));
    assert_eq!(stack(&mut doc), [d.clone(), b.clone(), c.clone(), a.clone()]);
    exec(&mut doc, "arrange.bringForward", json!({ "ids": [b] }));
    assert_eq!(stack(&mut doc), [d.clone(), c.clone(), b.clone(), a.clone()]);
    exec(&mut doc, "arrange.sendBackward", json!({ "ids": [a] }));
    assert_eq!(stack(&mut doc), [d.clone(), c.clone(), a.clone(), b.clone()]);
    exec(&mut doc, "arrange.reorder", json!({ "id": c, "index": 0 }));
    assert_eq!(stack(&mut doc), [c.clone(), d.clone(), a.clone(), b.clone()]);

    let group = id_of(&exec(&mut doc, "arrange.group", json!({ "ids": [a, b] })));
    assert_eq!(stack(&mut doc), [c.clone(), d.clone(), group.clone()]);
    exec(&mut doc, "arrange.ungroup", json!({ "ids": [group] }));
    assert_eq!(stack(&mut doc), [c.clone(), d.clone(), a.clone(), b.clone()]);
    // Regroup groups the selected objects again after an ungroup.
    let members = [read(&mut doc, &a)["toolId"].clone(), read(&mut doc, &b)["toolId"].clone()];
    exec(&mut doc, "edit.select", json!({ "ids": members }));
    let regrouped = id_of(&exec(&mut doc, "arrange.regroup", json!({})));
    assert_eq!(stack(&mut doc), [c.clone(), d.clone(), regrouped.clone()]);
    let children = read(&mut doc, &regrouped)["children"].as_array().map_or(0, Vec::len);
    assert_eq!(children, 2, "{}", read(&mut doc, &regrouped));

    exec(&mut doc, "arrange.align", json!({ "ids": [c], "horizontal": "left", "vertical": "top" }));
    assert_eq!(read(&mut doc, &c)["frame"], json!({ "x": 0.0, "y": 0.0, "width": 100.0, "height": 60.0 }));
    // Between c (0 to 100) and d (600 to 700), the group (250 wide) gets equal gaps of 125.
    exec(&mut doc, "arrange.distribute", json!({ "ids": [c, d, regrouped], "direction": "horizontal" }));
    assert_eq!(read(&mut doc, &regrouped)["frame"]["x"], json!(225.0), "{}", read(&mut doc, &regrouped));
    exec(&mut doc, "arrange.rotateRight", json!({ "ids": [d] }));
    exec(&mut doc, "arrange.rotateLeft", json!({ "ids": [c] }));
    exec(&mut doc, "arrange.flipHorizontal", json!({ "ids": [d] }));
    exec(&mut doc, "arrange.flipVertical", json!({ "ids": [c] }));
    exec(&mut doc, "arrange.nudge", json!({ "ids": [d], "dx": 6, "dy": -6 }));
    assert_eq!(read(&mut doc, &c)["frame"], json!({ "x": 0.0, "y": 0.0, "width": 100.0, "height": 60.0, "rotation": 270.0, "flipV": true }));
    assert_eq!(read(&mut doc, &d)["frame"], json!({ "x": 606.0, "y": 214.0, "width": 100.0, "height": 60.0, "rotation": 90.0, "flipH": true }));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn drawing_objects_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let object = |doc: &mut SlideDocument, id: &Value| exec(doc, "drawing.describe", json!({ "ids": [id] }))["objects"][0].clone();
    let gone = |doc: &mut SlideDocument, id: &Value| doc.execute("drawing.describe", json!({ "ids": [id] })).is_err();
    let shape = |doc: &mut SlideDocument, x: f64, y: f64| {
        id_of(&exec(
            doc,
            "drawing.insert",
            json!({ "kind": "shape", "geometry": {"preset": "rect"}, "frame": {"x": x, "y": y, "width": 100, "height": 60} }),
        ))
    };
    let (a, b, c) = (shape(&mut doc, 60.0, 60.0), shape(&mut doc, 400.0, 60.0), shape(&mut doc, 60.0, 260.0));
    let note = id_of(&exec(
        &mut doc,
        "drawing.insert",
        json!({ "kind": "textBox", "frame": {"x": 400, "y": 260, "width": 200, "height": 40}, "text": {"paragraphs": [{"runs": [{"text": "Draft"}]}]} }),
    ));
    exec(&mut doc, "drawing.transform", json!({ "ids": [b], "frame": {"x": 420, "y": 80, "width": 120, "height": 70} }));
    assert_eq!(object(&mut doc, &b)["frame"], json!({ "x": 420.0, "y": 80.0, "width": 120.0, "height": 70.0 }));
    exec(&mut doc, "drawing.transform", json!({ "ids": [c], "dx": 20, "dy": 10 }));
    assert_eq!((object(&mut doc, &c)["frame"]["x"].clone(), object(&mut doc, &c)["frame"]["y"].clone()), (json!(80.0), json!(270.0)));
    exec(
        &mut doc,
        "drawing.format",
        json!({ "ids": [a], "fill": {"color": {"rgb": "#1F6F54"}}, "stroke": {"color": {"rgb": "#C00000"}, "width": 2} }),
    );
    let formatted = object(&mut doc, &a);
    assert!(formatted["fill"].to_string().to_ascii_uppercase().contains("1F6F54") && formatted["stroke"]["width"] == json!(2.0), "{formatted}");
    exec(&mut doc, "drawing.text", json!({ "ids": [note], "text": {"paragraphs": [{"runs": [{"text": "Final"}]}]} }));
    assert_eq!(object(&mut doc, &note)["text"]["paragraphs"][0]["runs"][0]["text"], json!("Final"));
    exec(&mut doc, "drawing.arrange", json!({ "ids": [a], "order": "front" }));
    let front = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["shapes"].as_array().unwrap().last().unwrap()["toolId"].clone();
    assert_eq!(front, a, "a is in front");

    let line = id_of(&exec(&mut doc, "drawing.connect", json!({ "from": a, "to": b })));
    let ends = |doc: &mut SlideDocument| {
        let line = object(doc, &line);
        (line["connection"]["start"]["id"].clone(), line["connection"]["end"]["id"].clone())
    };
    assert_eq!(ends(&mut doc), (a.clone(), b.clone()));
    // `to` takes the shape's number, as slide.inspect lists it beside its tool id.
    let shapes = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["shapes"].clone();
    let number = shapes.as_array().unwrap().iter().find(|shape| shape["toolId"] == c).unwrap_or_else(|| panic!("{shapes}"))["id"].clone();
    exec(&mut doc, "drawing.reconnect", json!({ "ids": [line], "end": "end", "to": number, "site": 0 }));
    assert_eq!(ends(&mut doc), (a.clone(), c.clone()));

    let (d, e) = (shape(&mut doc, 600.0, 380.0), shape(&mut doc, 760.0, 380.0));
    let group = id_of(&exec(&mut doc, "drawing.group", json!({ "ids": [d, e] })));
    assert_eq!(object(&mut doc, &group)["kind"], json!("group"));
    exec(&mut doc, "drawing.ungroup", json!({ "ids": [group] }));
    assert!(gone(&mut doc, &group) && !gone(&mut doc, &d), "the group is gone, its members stay");
    let on_slide = |doc: &mut SlideDocument| -> Vec<Value> {
        exec(doc, "slide.inspect", json!({ "index": 1 }))["shapes"].as_array().unwrap().iter().map(|shape| shape["toolId"].clone()).collect()
    };
    let mut others = on_slide(&mut doc);
    assert!([&a, &b, &c, &note, &line, &d, &e].iter().all(|id| others.contains(id)) && others.len() == 7, "{others:?}");
    let kept = object(&mut doc, &d);
    exec(&mut doc, "drawing.delete", json!({ "ids": [e] }));
    assert!(gone(&mut doc, &e));
    others.retain(|id| *id != e);
    assert_eq!((on_slide(&mut doc), object(&mut doc, &d)), (others, kept), "nothing else is gone");

    let drawn = exec(
        &mut doc,
        "drawing.ink",
        json!({ "strokes": [
            { "tool": "pen", "color": {"rgb": "#C00000"}, "width": 2, "points": [[420, 420], [620, 420]] },
            { "tool": "highlighter", "points": [[420, 480], [620, 480]] },
        ] }),
    );
    let ink = drawn["ids"][0].clone();
    assert_eq!(object(&mut doc, &ink)["ink"].as_array().map_or(0, Vec::len), 2);
    assert_eq!(exec(&mut doc, "drawing.erase", json!({ "path": [[520, 410], [520, 430]] }))["erased"], json!(1));
    let left = object(&mut doc, &ink);
    assert_eq!((left["ink"].as_array().map_or(0, Vec::len), left["ink"][0]["tool"].clone()), (1, json!("highlighter")), "{left}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn themes_and_slide_design_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "title": "Agenda", "body": "One\nTwo" }));
    let second = slide_at(&mut doc, 1);
    let gallery = exec(&mut doc, "theme.list", json!({}));
    let current = exec(&mut doc, "file.inspect", json!({}))["theme"].clone();
    let theme = gallery["themes"].as_array().unwrap().iter().map(|theme| theme["name"].clone()).find(|name| *name != current).unwrap();
    exec(&mut doc, "theme.set", json!({ "name": theme }));
    assert_eq!(exec(&mut doc, "file.inspect", json!({}))["theme"], theme);
    exec(&mut doc, "theme.colors", json!({ "name": "Ocean" }));
    let colors = exec(&mut doc, "theme.colors", json!({ "colors": {"accent1": {"rgb": "#1F6F54"}} }));
    assert!(
        colors["colors"]["accent1"].to_string().to_ascii_uppercase().contains("1F6F54")
            && colors["colors"]["accent2"].to_string().to_ascii_uppercase().contains("247BA0"),
        "{colors}"
    );
    exec(&mut doc, "theme.fonts", json!({ "major": "Georgia", "minor": "Verdana" }));
    assert_eq!(exec(&mut doc, "file.inspect", json!({}))["fonts"], json!({ "major": "Georgia", "minor": "Verdana" }));
    exec(&mut doc, "slide.background", json!({ "id": second, "color": {"rgb": "#FFF2CC"} }));
    let background = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["background"].clone();
    assert!(background.to_string().to_ascii_uppercase().contains("FFF2CC"), "{background}");
    exec(&mut doc, "slide.hideBackgroundGraphics", json!({ "id": second, "hidden": true }));
    assert_eq!(stored_deck(&mut doc)["showMasterShapes"], json!([true, false]), "{}", stored_deck(&mut doc));
    exec(&mut doc, "slide.size", json!({ "preset": "standard" }));
    assert_eq!(exec(&mut doc, "file.inspect", json!({}))["slideSize"], json!({ "width": 720.0, "height": 540.0 }));
    exec(&mut doc, "slide.headerFooter", json!({ "slideNumber": true, "footerText": "Kition" }));
    let shapes = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["shapes"].clone();
    let roles: Vec<Value> = shapes.as_array().unwrap().iter().map(|shape| shape["placeholder"].clone()).collect();
    assert!(roles.contains(&json!("footer")) && roles.contains(&json!("slideNumber")) && shapes.to_string().contains("Kition"), "{shapes}");
    let footers = |doc: &mut SlideDocument, at: usize| -> Vec<(Value, bool)> {
        let shapes = exec(doc, "slide.inspect", json!({ "index": at }))["shapes"].clone();
        let row = ["footer", "slideNumber"].map(|role| shapes.as_array().unwrap().iter().find(|shape| shape["placeholder"] == json!(role)).cloned());
        row.into_iter().flatten().map(|shape| (shape["placeholder"].clone(), shape.to_string().contains("Kition"))).collect()
    };
    let row = vec![(json!("footer"), true), (json!("slideNumber"), false)];
    assert_eq!((footers(&mut doc, 0), footers(&mut doc, 1)), (row.clone(), row.clone()), "on every slide");
    exec(&mut doc, "slide.headerFooter", json!({ "hideOnTitle": true }));
    assert_eq!((footers(&mut doc, 0), footers(&mut doc, 1)), (vec![], row), "off the title slide");
    assert_eq!(stored_deck(&mut doc)["headerFooter"]["hideOnTitle"], json!(true));
    assert_read_survives(&mut doc, "theme.list", |doc| exec(doc, "theme.list", json!({})));
    assert_read_survives(&mut doc, "the colour scheme", |doc| exec(doc, "theme.colors", json!({})));
    assert_read_survives(&mut doc, "the stored deck settings", stored_deck);
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn a_colour_set_of_ones_own_survives_save_and_reopen() {
    let mut doc = new_deck();
    let own = json!({ "dark1": {"rgb": "#10231C"}, "light2": {"rgb": "#F4EFE6"}, "accent1": {"rgb": "#0B6E4F"}, "accent2": {"rgb": "#FA9F42"} });
    let set = exec(&mut doc, "theme.colors", json!({ "name": "House & Garden", "colors": own }));
    assert_eq!(set["name"], json!("House & Garden"));
    for (slot, colour) in own.as_object().unwrap() {
        assert_eq!(&set["colors"][slot], colour, "{slot}");
    }
    assert_read_survives(&mut doc, "the colour set", |doc| exec(doc, "theme.colors", json!({})));
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn master_layouts_and_placeholders_survive_save_and_reopen() {
    let mut doc = new_deck();
    let layouts = |doc: &mut SlideDocument| -> Vec<Value> {
        exec(doc, "file.inspect", json!({}))["layouts"].as_array().unwrap().iter().map(|layout| layout["name"].clone()).collect()
    };
    let quote = id_of(&exec(&mut doc, "master.insertLayout", json!({ "name": "Quote" })));
    assert_eq!(layouts(&mut doc).last(), Some(&json!("Quote")));
    exec(&mut doc, "master.renameLayout", json!({ "layout": quote, "name": "Big quote" }));
    let made = exec(
        &mut doc,
        "master.insertPlaceholder",
        json!({ "layout": quote, "kind": "picture", "frame": {"x": 120, "y": 140, "width": 300, "height": 200} }),
    );
    assert!(!made["id"].is_null(), "{made}");
    let spare = id_of(&exec(&mut doc, "master.insertLayout", json!({ "name": "Spare" })));
    assert!(layouts(&mut doc).contains(&json!("Spare")));
    exec(&mut doc, "master.deleteLayout", json!({ "layout": spare }));
    let names = layouts(&mut doc);
    assert!(names.contains(&json!("Big quote")) && !names.contains(&json!("Spare")) && !names.contains(&json!("Quote")), "{names:?}");
    // A slide on the new layout takes its placeholders: the picture placeholder sits where the
    // layout puts it, so the comparison below reads the layout's placeholder too.
    exec(&mut doc, "slide.new", json!({ "layout": quote }));
    let slide = exec(&mut doc, "slide.inspect", json!({ "index": 1 }));
    let picture = slide["shapes"].as_array().unwrap().iter().find(|shape| shape["placeholder"] == json!("picture")).cloned();
    let picture = picture.unwrap_or_else(|| panic!("no picture placeholder: {slide}"));
    assert_eq!(picture["frame"], json!({ "x": 120.0, "y": 140.0, "width": 300.0, "height": 200.0 }), "{slide}");
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn slide_show_settings_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "title": "Middle" }));
    exec(&mut doc, "slide.new", json!({ "title": "End" }));
    let settings = exec(
        &mut doc,
        "show.setup",
        json!({ "kind": "browsed", "loop": true, "withoutNarration": true, "withoutAnimation": true, "useTimings": false, "range": {"first": 2, "last": 3} }),
    );
    assert!(settings.to_string().contains("browsed"), "{settings}");
    let (first, second, third) = (slide_at(&mut doc, 0), slide_at(&mut doc, 1), slide_at(&mut doc, 2));
    exec(&mut doc, "show.customShow", json!({ "name": "Short", "slides": [first, third] }));
    exec(&mut doc, "show.customShow", json!({ "name": "Spare", "slides": [second] }));
    let both = json!([{ "name": "Short", "slides": [0, 2] }, { "name": "Spare", "slides": [1] }]);
    assert_eq!(stored_deck(&mut doc)["customShows"], both);
    exec(&mut doc, "show.customShow", json!({ "name": "Spare", "delete": true }));
    let stored = stored_deck(&mut doc);
    assert_eq!(stored["customShows"], json!([{ "name": "Short", "slides": [0, 2] }]), "{stored}");
    assert_eq!(stored["show"]["range"], json!({ "first": 2, "last": 3 }), "{stored}");
    let on = ["loop", "withoutNarration", "withoutAnimation"].map(|option| (option, json!(true)));
    for (option, value) in on.into_iter().chain([("kind", json!("browsed")), ("useTimings", json!(false))]) {
        assert_eq!(stored["show"][option], value, "{option}: {stored}");
    }
    assert_read_survives(&mut doc, "the stored deck settings", stored_deck);
    assert_survives_save_and_reopen(&mut doc);
}

/// A 2 × 2 PNG made here; `seed` sets its colour. Two of them are of one size.
fn png(seed: u8) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let body = [kind, data].concat();
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    }
    // Two rows of two RGB pixels, each row after its filter byte, in one stored deflate block.
    let row = [0, seed, 40, 200, seed, 40, 200];
    let raw = [row, row].concat();
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    let len = raw.len() as u16;
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0, 0, 0]);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The image each picture of the slide at `at` shows, from back to front, by its address: the
/// SHA-256 of its bytes.
fn images_shown(doc: &mut SlideDocument, at: usize) -> Vec<Value> {
    let (objects, root) = stored(doc);
    let object = |id: &Value| objects[id.as_str().unwrap_or_default()].clone();
    let shapes = object(&root["slides"][at])["shapes"].as_array().cloned().unwrap_or_default();
    shapes.iter().map(|id| object(&object(id)["media"])["blob"]["asset"].clone()).collect()
}

/// [`state`] with each picture's media reference replaced by the media it names (its name,
/// content type and size): the reference is an object id, which saving and reopening renumbers in
/// both formats, as it does a shape's id.
fn state_with_pictures(doc: &mut SlideDocument) -> Value {
    fn resolve(value: &mut Value, media: &[Value]) {
        match value {
            Value::Object(object) => {
                if let Some(reference) = object.get_mut("picture").and_then(|picture| picture.get_mut("media")) {
                    let key = reference.as_str().map_or_else(|| reference.to_string(), str::to_owned);
                    let named = media.iter().find(|item| item["id"].as_str().map_or_else(|| item["id"].to_string(), str::to_owned) == key);
                    *reference = named.map_or_else(
                        || json!({ "missing": key }),
                        |item| json!({ "name": item["name"], "contentType": item["contentType"], "bytes": item["bytes"] }),
                    );
                }
                object.values_mut().for_each(|item| resolve(item, media));
            }
            Value::Array(items) => items.iter_mut().for_each(|item| resolve(item, media)),
            _ => {}
        }
    }
    let media = exec(doc, "file.inspect", json!({}))["media"].as_array().cloned().unwrap_or_default();
    let mut state = state(doc);
    resolve(&mut state, &media);
    state
}

#[test]
fn inserted_objects_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let first = slide_at(&mut doc, 0);
    let shape = |doc: &mut SlideDocument, id: &Value| exec(doc, "shape.inspect", json!({ "id": id, "onSlide": 2 }))["shape"].clone();
    let runs = |doc: &mut SlideDocument, id: &Value| shape(doc, id)["text"]["paragraphs"][0]["runs"].clone();
    // A text box typed into at its end: the insertion point is where the next command puts text.
    let typed_into = |doc: &mut SlideDocument, y: f64, text: &str| {
        let id = id_of(&exec(doc, "textBox.insert", json!({ "frame": {"x": 60, "y": y, "width": 300, "height": 40}, "text": text })));
        exec(doc, "text.edit", json!({ "id": id }));
        id
    };

    let note = id_of(&exec(&mut doc, "textBox.insert", json!({ "frame": {"x": 60, "y": 20, "width": 300, "height": 40}, "text": "Agenda" })));
    assert_eq!(runs(&mut doc, &note), json!([{ "text": "Agenda" }]));
    let table = id_of(&exec(
        &mut doc,
        "table.insert",
        json!({ "data": [["Item", "Price"], ["Tea", "3.50"]], "frame": {"x": 420, "y": 20, "width": 400, "height": 80} }),
    ));
    let cells = shape(&mut doc, &table)["table"]["rows"].to_string();
    assert!(["Item", "Price", "Tea", "3.50"].iter().all(|text| cells.contains(text)), "{cells}");
    let art = id_of(&exec(&mut doc, "artText.insert", json!({ "text": "Launch", "style": 2 })));
    let run = runs(&mut doc, &art)[0].clone();
    assert_eq!((run["fontSize"].clone(), run["color"].clone()), (json!(54.0), json!({ "theme": "accent2" })), "{run}");
    assert!(!run["stroke"].is_null(), "{run}");

    let page = typed_into(&mut doc, 300.0, "Page ");
    exec(&mut doc, "field.insertSlideNumber", json!({}));
    let today = typed_into(&mut doc, 340.0, "Today: ");
    exec(&mut doc, "field.insertDateTime", json!({ "format": "MMMM d, yyyy" }));
    let next = typed_into(&mut doc, 380.0, "Next ");
    exec(&mut doc, "symbol.insert", json!({ "text": "→" }));
    let back = typed_into(&mut doc, 420.0, "Back to ");
    exec(&mut doc, "link.insert", json!({ "slide": first }));
    exec(&mut doc, "text.exit", json!({}));
    assert_eq!(runs(&mut doc, &page)[1]["field"], json!("slideNumber"), "{}", runs(&mut doc, &page));
    let date = runs(&mut doc, &today)[1].clone();
    assert_eq!((date["field"].clone(), date["format"].clone()), (json!("dateTime"), json!("MMMM d, yyyy")), "{date}");
    assert_eq!(runs(&mut doc, &next), json!([{ "text": "Next →" }]));
    let link = runs(&mut doc, &back)[1].clone();
    assert_eq!((link["link"]["kind"].clone(), link["link"]["slide"].clone()), (json!("slide"), first.clone()), "{link}");

    let card = id_of(&exec(&mut doc, "shape.insert", json!({ "preset": "rect", "frame": {"x": 420, "y": 300, "width": 120, "height": 60} })));
    exec(&mut doc, "link.insert", json!({ "url": "https://example.com/", "tooltip": "Example", "ids": [card] }));
    assert_eq!(shape(&mut doc, &card)["click"], json!({ "kind": "url", "url": "https://example.com/", "tooltip": "Example" }));
    let graphic = id_of(&exec(
        &mut doc,
        "smartGraphic.insert",
        json!({ "kind": "process", "items": ["Plan", "Build", "Ship"], "frame": {"x": 60, "y": 120, "width": 800, "height": 160} }),
    ));
    let made = shape(&mut doc, &graphic);
    assert!(made["kind"] == json!("group") && ["Plan", "Build", "Ship"].iter().all(|item| made.to_string().contains(item)), "{made}");
    let button =
        id_of(&exec(&mut doc, "actionButton.insert", json!({ "kind": "forward", "frame": {"x": 840, "y": 460, "width": 48, "height": 48} })));
    let made = shape(&mut doc, &button);
    assert_eq!((made["geometry"]["preset"].clone(), made["click"]["kind"].clone()), (json!("actionButtonForwardNext"), json!("nextSlide")), "{made}");

    // With no text being edited, the two fields turn on the slide number and the date for the slides.
    exec(&mut doc, "field.insertSlideNumber", json!({}));
    exec(&mut doc, "field.insertDateTime", json!({}));
    let settings = stored_deck(&mut doc)["headerFooter"].clone();
    assert_eq!((settings["slideNumber"].clone(), settings["date"].clone()), (json!(true), json!(true)), "{settings}");
    // All of it is on the slide together, in the order it came: no insertion took another's place.
    let shapes = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["shapes"].clone();
    let ids: Vec<Value> = shapes.as_array().unwrap().iter().map(|shape| shape["id"].clone()).collect();
    let made = [&note, &table, &art, &page, &today, &next, &back, &card, &graphic, &button];
    assert_eq!(ids.iter().take(made.len()).collect::<Vec<_>>(), made, "{shapes}");
    let mut row: Vec<Value> = shapes.as_array().unwrap().iter().skip(made.len()).map(|shape| shape["placeholder"].clone()).collect();
    row.sort_by_key(Value::to_string);
    assert_eq!(row, [json!("date"), json!("slideNumber")], "{shapes}");
    let holds = [
        (&note, "Agenda"),
        (&table, "3.50"),
        (&art, "Launch"),
        (&page, "slideNumber"),
        (&today, "dateTime"),
        (&next, "Next →"),
        (&back, "Back to "),
        (&card, "https://example.com/"),
        (&graphic, "Ship"),
        (&button, "actionButtonForwardNext"),
    ];
    for (id, word) in holds {
        let object = shape(&mut doc, id).to_string();
        assert!(object.contains(word), "{word}: {object}");
    }
    assert_read_survives(&mut doc, "the stored deck settings", stored_deck);
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn pictures_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let insert = |doc: &mut SlideDocument, x: f64, seed: u8| {
        let name = format!("picture-{seed}.png");
        id_of(&exec(
            doc,
            "image.insert",
            json!({ "name": name, "data": kition_slide_engine::cmd::base64_encode(&png(seed)), "frame": {"x": x, "y": 100, "width": 200, "height": 200} }),
        ))
    };
    let picture = |doc: &mut SlideDocument, id: &Value| exec(doc, "shape.inspect", json!({ "id": id, "onSlide": 2 }))["shape"]["picture"].clone();
    let (cropped, corrected, reset) = (insert(&mut doc, 60.0, 10), insert(&mut doc, 360.0, 120), insert(&mut doc, 660.0, 230));
    let media = exec(&mut doc, "file.inspect", json!({}))["media"].clone();
    let names: Vec<Value> = media.as_array().unwrap().iter().map(|item| item["name"].clone()).collect();
    assert_eq!(names, [json!("picture-10.png"), json!("picture-120.png"), json!("picture-230.png")], "{media}");

    exec(&mut doc, "image.crop", json!({ "ids": [cropped], "left": 0.1, "top": 0.2, "right": 0.05, "bottom": 0.15 }));
    assert_eq!(picture(&mut doc, &cropped)["crop"], json!({ "left": 0.1, "top": 0.2, "right": 0.05, "bottom": 0.15 }));
    exec(&mut doc, "image.adjust", json!({ "ids": [corrected], "brightness": 0.2, "contrast": -0.3, "grayscale": true, "opacity": 0.6 }));
    assert_eq!(picture(&mut doc, &corrected)["adjust"], json!({ "brightness": 0.2, "contrast": -0.3, "grayscale": true, "opacity": 0.6 }));
    exec(&mut doc, "image.crop", json!({ "ids": [reset], "left": 0.25 }));
    exec(&mut doc, "image.adjust", json!({ "ids": [reset], "brightness": -0.4 }));
    assert!(!picture(&mut doc, &reset)["crop"].is_null() && !picture(&mut doc, &reset)["adjust"].is_null(), "{}", picture(&mut doc, &reset));
    exec(&mut doc, "image.reset", json!({ "ids": [reset] }));
    let back = picture(&mut doc, &reset);
    assert!(back["crop"].is_null() && back["adjust"].is_null() && !back["media"].is_null(), "{back}");
    // The three images are of one size, so each picture is held to the bytes it was given, too.
    let given = [10, 120, 230].map(|seed| json!(format!("kition-asset:{}", kition_kit::session::sha256_hex(&png(seed)))));
    assert_eq!(images_shown(&mut doc, 1), given);
    assert_read_survives(&mut doc, "the image each picture shows", |doc| json!(images_shown(doc, 1)));
    // Each picture compared with the media it shows: see `state_with_pictures`.
    assert_read_survives(&mut doc, "the deck, each picture with the media it shows", state_with_pictures);
}

#[test]
fn recoloured_and_changed_images_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let data = |seed: u8| kition_slide_engine::cmd::base64_encode(&png(seed));
    let insert = |doc: &mut SlideDocument, x: f64, seed: u8| {
        let frame = json!({"x": x, "y": 100, "width": 200, "height": 200});
        id_of(&exec(doc, "image.insert", json!({ "name": format!("picture-{seed}.png"), "data": data(seed), "frame": frame })))
    };
    let picture = |doc: &mut SlideDocument, id: &Value| exec(doc, "shape.inspect", json!({ "id": id, "onSlide": 2 }))["shape"]["picture"].clone();
    let (vivid, grey, changed) = (insert(&mut doc, 60.0, 10), insert(&mut doc, 360.0, 120), insert(&mut doc, 660.0, 230));
    exec(&mut doc, "image.adjust", json!({ "ids": [vivid], "saturation": 1.5 }));
    assert_eq!(picture(&mut doc, &vivid)["adjust"], json!({ "saturation": 1.5 }));
    exec(&mut doc, "image.adjust", json!({ "ids": [grey], "saturation": 0, "brightness": 0.25, "opacity": 0.5 }));
    assert_eq!(picture(&mut doc, &grey)["adjust"], json!({ "saturation": 0.0, "brightness": 0.25, "opacity": 0.5 }));
    exec(&mut doc, "image.crop", json!({ "ids": [changed], "left": 0.25 }));
    exec(&mut doc, "image.change", json!({ "ids": [changed], "name": "other.png", "data": data(66) }));
    let given = [10, 120, 66].map(|seed| json!(format!("kition-asset:{}", kition_kit::session::sha256_hex(&png(seed)))));
    assert_eq!(images_shown(&mut doc, 1), given);
    assert_read_survives(&mut doc, "the image each picture shows", |doc| json!(images_shown(doc, 1)));
    // The slides alone: a .pptx holds no image that no picture shows any more, as the changed one's first.
    assert_read_survives(&mut doc, "each picture with the media it shows", |doc| state_with_pictures(doc)["slides"].clone());
}

#[test]
fn media_names_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let mut names = Vec::new();
    for (seed, name) in [(10, "picture 10.png"), (120, "picture 10.png"), (230, "Picture (3), \u{3b1}.png")] {
        let data = kition_slide_engine::cmd::base64_encode(&png(seed));
        let frame = json!({"x": f64::from(seed) * 3.0, "y": 100, "width": 200, "height": 200});
        exec(&mut doc, "image.insert", json!({ "name": name, "data": data, "frame": frame }));
        names.push(json!(name));
    }
    let shown = |doc: &mut SlideDocument| -> Value {
        let slides = state_with_pictures(doc)["slides"].clone();
        slides[1]["shapes"].as_array().into_iter().flatten().map(|shape| shape["shape"]["picture"]["media"]["name"].clone()).collect()
    };
    assert_eq!(shown(&mut doc), json!(names));
    assert_read_survives(&mut doc, "what each picture's image is called", shown);
    // The list of the media has an order of its own in a file, which nothing on a slide shows.
    let deck = |doc: &mut SlideDocument| -> Value {
        let mut state = state_with_pictures(doc);
        if let Some(media) = state["deck"]["media"].as_array_mut() {
            assert_eq!(media.len(), 3);
            media.sort_by_key(Value::to_string);
        }
        state
    };
    assert_read_survives(&mut doc, "the deck, each picture with the media it shows", deck);
}

/// What `chart.insert`, `chart.type`, `chart.data` and `chart.options` set of each chart of the
/// second slide. A `.pptx` writes out what a chart leaves to its type (its axes and its style), so
/// the whole of a chart is not compared: only what the commands set, with the gap and the overlap of
/// the bars of a chart that has none of its own.
fn charts_set(doc: &mut SlideDocument) -> Value {
    fn picked(of: &Value, members: &[&str]) -> serde_json::Map<String, Value> {
        members.iter().filter_map(|key| Some(((*key).to_owned(), of.get(*key)?.clone()))).collect()
    }
    let shapes = exec(doc, "slide.inspect", json!({ "index": 1 }))["shapes"].as_array().cloned().unwrap_or_default();
    let mut charts = Vec::new();
    for shape in shapes {
        let chart = exec(doc, "shape.inspect", json!({ "id": shape["id"], "onSlide": 2 }))["shape"]["chart"].clone();
        let mut set = picked(&chart, &["kind", "grouping", "categories", "title", "legend", "labels", "varyColors", "palette"]);
        set.insert("gapWidth".into(), chart.get("gapWidth").cloned().unwrap_or(json!(2.19)));
        set.insert("overlap".into(), chart.get("overlap").cloned().unwrap_or(json!(-0.27)));
        let value_axis = chart["axes"].as_array().and_then(|axes| axes.iter().find(|axis| axis["kind"] == json!("value")));
        set.insert("gridlines".into(), json!(value_axis.is_none_or(|axis| axis.get("majorGridlines").is_some())));
        let members = ["name", "values", "color", "stroke", "kind", "grouping", "points", "totals"];
        let series: Vec<Value> = chart["series"].as_array().into_iter().flatten().map(|series| Value::Object(picked(series, &members))).collect();
        set.insert("series".into(), json!(series));
        // As an agent reads it, in one call for the slide.
        set.insert("inSlide".into(), shape["chart"].clone());
        charts.push(Value::Object(set));
    }
    Value::Array(charts)
}

#[test]
fn charts_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let insert = |doc: &mut SlideDocument, at: usize, mut chart: Value| {
        let (column, row) = (at % 3, at / 3);
        chart["frame"] = json!({ "x": 20 + column * 310, "y": 40 + row * 250, "width": 290, "height": 230 });
        id_of(&exec(doc, "chart.insert", chart))
    };
    // Columns made bars, with other numbers, other names and every element changed.
    let sales = json!([{ "name": "North", "values": [12, 15.5, null] }, { "name": "South", "values": [9, 11, 14], "color": {"rgb": "#112233"} }]);
    let bars = insert(&mut doc, 0, json!({ "kind": "column", "categories": ["Q1", "Q2", "Q3"], "series": sales, "title": "Sales" }));
    assert_eq!(charts_set(&mut doc)[0]["series"][1]["color"], json!({ "rgb": "#112233" }));
    exec(&mut doc, "chart.type", json!({ "id": bars, "kind": "bar" }));
    let orders = json!([{ "name": "East", "values": [1, 2.5, 3] }, { "name": "West", "values": [4, null, 6.25] }]);
    exec(&mut doc, "chart.data", json!({ "id": bars, "categories": ["A", "B", "C"], "series": orders }));
    let colors = json!([{ "rgb": "#C00000" }, { "theme": "accent3" }]);
    exec(
        &mut doc,
        "chart.options",
        json!({ "id": bars, "title": "Orders", "legend": "right", "dataLabels": true, "gridlines": false, "colors": colors, "gapWidth": 80, "overlap": 20 }),
    );
    let set = charts_set(&mut doc)[0].clone();
    assert_eq!((&set["kind"], &set["categories"], &set["title"]), (&json!("bar"), &json!(["A", "B", "C"]), &json!("Orders")));
    assert_eq!((&set["legend"], &set["labels"], &set["gridlines"]), (&json!("right"), &json!({ "value": true }), &json!(false)));
    assert_eq!((&set["gapWidth"], &set["overlap"]), (&json!(0.8), &json!(0.2)));
    let expected = [
        json!({ "name": "East", "values": [1.0, 2.5, 3.0], "color": {"rgb": "#C00000"} }),
        json!({ "name": "West", "values": [4.0, null, 6.25], "color": {"theme": "accent3"} }),
    ];
    assert_eq!(set["series"], json!(expected));
    // Lines without a legend and a title, a pie coloured by point, and a chart with columns and a line.
    let lines = insert(&mut doc, 1, json!({ "kind": "lineMarkers" }));
    exec(&mut doc, "chart.options", json!({ "id": lines, "legend": null, "title": null, "colors": [{ "rgb": "#123456" }] }));
    let pie = insert(&mut doc, 2, json!({ "kind": "pie", "categories": ["x", "y"], "series": [{ "name": "Share", "values": [40, 60] }] }));
    exec(&mut doc, "chart.options", json!({ "id": pie, "colors": [{ "rgb": "#00B050" }, { "rgb": "#7030A0" }], "legend": "topRight" }));
    let mixed = json!([{ "name": "Bars", "values": [1, 2] }, { "name": "Trend", "values": [3, 4], "kind": "line" }]);
    insert(&mut doc, 3, json!({ "kind": "combo", "categories": ["a", "b"], "series": mixed }));
    // A type a .pptx has no elements for, in a palette of its own.
    let cash = json!([{ "name": "Cash", "values": [10, 5, -3, 12], "totals": [0, 3] }]);
    let waterfall = insert(&mut doc, 4, json!({ "kind": "column", "categories": ["Start", "In", "Out", "End"], "series": cash }));
    exec(&mut doc, "chart.type", json!({ "id": waterfall, "kind": "waterfall" }));
    exec(&mut doc, "chart.options", json!({ "id": waterfall, "palette": "monochrome4" }));
    let set = charts_set(&mut doc);
    assert_eq!((set[1].get("legend"), set[1].get("title"), &set[1]["series"][0]["color"]), (None, None, &json!({ "rgb": "#123456" })));
    assert_eq!((&set[2]["legend"], set[2]["series"][0]["points"].as_array().map(Vec::len)), (&json!("topRight"), Some(2)));
    assert_eq!((&set[3]["inSlide"]["kind"], &set[4]["inSlide"]["kind"]), (&json!("combo"), &json!("waterfall")));
    assert_eq!((&set[4]["palette"], &set[4]["series"][0]["totals"]), (&json!("monochrome4"), &json!([0, 3])));
    assert_read_survives(&mut doc, "what was set of each chart", charts_set);
}

/// Half a second of silence, as a WAV file.
fn wav() -> Vec<u8> {
    let samples = vec![0u8; 8000];
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    // One channel of 8000 samples of 16 bits a second.
    for value in [1u16, 1, 8000, 0, 16000, 0, 2, 16] {
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

/// What `media.info` answers of each clip of the second slide, without its object's id and what the
/// player is doing.
fn clips(doc: &mut SlideDocument) -> Value {
    let shapes = exec(doc, "slide.inspect", json!({ "index": 1 }))["shapes"].as_array().cloned().unwrap_or_default();
    let mut clips = Vec::new();
    for shape in shapes {
        let mut clip = exec(doc, "media.info", json!({ "id": shape["id"] }));
        for session in ["id", "status"] {
            clip.as_object_mut().map(|clip| clip.remove(session));
        }
        clips.push(clip);
    }
    Value::Array(clips)
}

/// The slides of [`state`] with the media each clip plays and shows (its name, content type and size)
/// in place of its reference, as [`state_with_pictures`] has a picture's.
fn slides_with_clips(doc: &mut SlideDocument) -> Value {
    let media = exec(doc, "file.inspect", json!({}))["media"].as_array().cloned().unwrap_or_default();
    let key = |id: &Value| id.as_str().map_or_else(|| id.to_string(), str::to_owned);
    let mut slides = state(doc)["slides"].clone();
    for slide in slides.as_array_mut().into_iter().flatten() {
        for shape in slide["shapes"].as_array_mut().into_iter().flatten() {
            let Some(clip) = shape["shape"].get_mut("clip") else { continue };
            for member in ["media", "poster"] {
                let Some(reference) = clip.get_mut(member) else { continue };
                let wanted = key(reference);
                let named = media.iter().find(|item| key(&item["id"]) == wanted);
                *reference = named.map_or_else(
                    || json!({ "missing": wanted }),
                    |item| json!({ "name": item["name"], "contentType": item["contentType"], "bytes": item["bytes"] }),
                );
            }
        }
    }
    slides
}

#[test]
fn media_clips_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let film = kition_slide_engine::cmd::base64_encode(include_bytes!("../../../crates/media/media/tests/fixtures/clip-h264.mp4"));
    let frame = |x: u32| json!({ "x": x, "y": 100, "width": 160, "height": 120 });
    let sound = kition_slide_engine::cmd::base64_encode(&wav());
    let sound = id_of(&exec(&mut doc, "audio.insert", json!({ "name": "our voices.wav", "data": sound, "frame": frame(40) })));
    let video = id_of(&exec(&mut doc, "video.insert", json!({ "name": "the opening.mp4", "data": film, "frame": frame(240) })));
    // The same film again, which nothing is changed of.
    exec(&mut doc, "video.insert", json!({ "name": "the opening.mp4", "data": film, "frame": frame(440) }));
    let inserted = clips(&mut doc);
    assert_eq!((&inserted[0]["name"], &inserted[0]["duration"]), (&json!("our voices.wav"), &json!(500)));
    assert_eq!((&inserted[1]["pixelWidth"], &inserted[1]["pixelHeight"], &inserted[1]["poster"]), (&json!(64), &json!(48), &json!(true)));

    let heard =
        json!({ "autoplay": true, "acrossSlides": true, "hide": true, "volume": 0.25, "trimStart": 100, "trimEnd": 50, "fadeIn": 40, "fadeOut": 60 });
    let seen = json!({ "loop": true, "rewind": true, "fullScreen": true, "volume": 0.5 });
    for (id, options, at) in [(&sound, &heard, 0_usize), (&video, &seen, 1)] {
        let mut params = options.clone();
        params["ids"] = json!([id]);
        exec(&mut doc, "media.options", params);
        let set = clips(&mut doc)[at]["options"].clone();
        for (option, value) in options.as_object().into_iter().flatten() {
            assert_eq!(&set[option], value, "{option}: {set}");
        }
    }
    // Another moment of the film for its picture; the second film keeps the first one.
    let shown = |doc: &mut SlideDocument, at: usize| slides_with_clips(doc)[1]["shapes"][at]["shape"]["clip"]["poster"].clone();
    let first = shown(&mut doc, 1);
    exec(&mut doc, "media.posterFrame", json!({ "id": video, "time": 300 }));
    assert_ne!(shown(&mut doc, 1), first);
    assert_eq!(shown(&mut doc, 2), first);
    assert_read_survives(&mut doc, "what is known of each clip", clips);
    assert_read_survives(&mut doc, "the slides, each clip with the media it plays and shows", slides_with_clips);
}

#[test]
fn a_pencil_survives_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    for (y, tool) in [(200, "ink.pencil"), (300, "ink.pen"), (400, "ink.pencil")] {
        exec(&mut doc, tool, json!({ "color": {"rgb": "#5A5A5A"}, "width": 2 }));
        exec(&mut doc, "drawing.ink", json!({ "strokes": [{ "points": [[100, y], [300, y]] }] }));
    }
    let tools = |doc: &mut SlideDocument| -> Value {
        let layer = exec(doc, "slide.inspect", json!({ "index": 1 }))["shapes"][0]["id"].clone();
        let strokes = exec(doc, "shape.inspect", json!({ "id": layer, "onSlide": 2 }))["shape"]["strokes"].clone();
        strokes.as_array().into_iter().flatten().map(|stroke| stroke["tool"].clone()).collect()
    };
    assert_eq!(tools(&mut doc), json!(["pencil", "pen", "pencil"]));
    assert_read_survives(&mut doc, "what each stroke was drawn with", tools);
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn draw_tab_pens_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    // Strokes drawn without their own tool, colour or width take the pen picked up last.
    let pen = exec(&mut doc, "ink.pen", json!({ "color": {"rgb": "#C00000"}, "width": 3 }));
    assert_eq!(pen, json!({ "tool": "pen", "color": {"rgb": "#C00000"}, "width": 3.0 }));
    exec(&mut doc, "drawing.ink", json!({ "strokes": [{ "points": [[100, 400], [300, 400]] }] }));
    let highlighter = exec(&mut doc, "ink.highlighter", json!({ "color": {"rgb": "#00B050"}, "width": 10 }));
    assert_eq!(highlighter, json!({ "tool": "highlighter", "color": {"rgb": "#00B050"}, "width": 10.0 }));
    exec(&mut doc, "drawing.ink", json!({ "strokes": [{ "points": [[100, 450], [300, 450]] }] }));
    let layer = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["shapes"][0]["id"].clone();
    let strokes = exec(&mut doc, "shape.inspect", json!({ "id": layer, "onSlide": 2 }))["shape"]["strokes"].clone();
    let drawn: Vec<(Value, Value, Value)> =
        strokes.as_array().unwrap().iter().map(|stroke| (stroke["tool"].clone(), stroke["color"].clone(), stroke["width"].clone())).collect();
    assert_eq!(
        drawn,
        [(json!("pen"), json!({ "rgb": "#C00000" }), json!(3.0)), (json!("highlighter"), json!({ "rgb": "#00B050" }), json!(10.0)),],
        "{strokes}"
    );
    assert_survives_save_and_reopen(&mut doc);
}

#[test]
fn picture_names_and_pencils_survive_save_and_reopen() {
    let mut doc = new_deck();
    exec(&mut doc, "slide.new", json!({ "layout": "blank" }));
    exec(&mut doc, "drawing.ink", json!({ "strokes": [{ "tool": "pencil", "points": [[30, 40], [90, 80]] }] }));
    let layer = exec(&mut doc, "slide.inspect", json!({ "index": 1 }))["shapes"][0]["id"].clone();
    let name = "Site café 1.png";
    exec(&mut doc, "image.insert", json!({ "name": name, "data": kition_slide_engine::cmd::base64_encode(&png(30)) }));
    let read = |doc: &mut SlideDocument| {
        let media = exec(doc, "file.inspect", json!({}))["media"].clone();
        let ink = exec(doc, "shape.inspect", json!({ "id": layer, "onSlide": 2 }))["shape"]["strokes"].clone();
        json!([media[0]["name"], ink[0]["tool"]])
    };
    assert_eq!(read(&mut doc), json!([name, "pencil"]));
    assert_read_survives(&mut doc, "picture name and pencil", read);
}
