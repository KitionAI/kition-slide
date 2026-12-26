//! `slide_inspect` without a `target` answers what the deck says (KHP A52): each slide's objects with
//! their ids, kinds and text, as an agent reads it from the headless kit and through the person's
//! editor. A deck too long for one answer gives the slides that do not fit by their object count.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::path::{Path, PathBuf};

use kition_kit::KitDocument;
use kition_kits::{KitDefinition, KitManager, tools};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    tools::call(kits, tool, &input).await.unwrap().unwrap_or_else(|error| panic!("{tool} {input}: {error:?}")).output
}

fn kits(dir: &Path) -> KitManager {
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    KitManager::new(Some(dir.to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))])
}

fn table(rows: &Value) -> Value {
    json!({ "command": "drawing.insert", "params": { "kind": "table", "frame": { "x": 60, "y": 300, "width": 400, "height": 100 }, "table": { "cells": rows } } })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_whole_deck_answers_each_slides_objects_and_text() {
    let basic = include_bytes!("../../../conformance/basic.kslide");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Deck.kslide"), basic).unwrap();
    let kits = kits(dir.path());
    let read = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await;
    let slide = &read["details"]["slides"][0];
    let one = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide", "target": { "id": slide["id"] } })).await;
    let listed = |shapes: &Value| -> Vec<Value> {
        shapes.as_array().unwrap().iter().map(|shape| json!([shape["id"], shape["kind"], shape["name"], shape["text"]])).collect()
    };
    assert_eq!(listed(&slide["shapes"]), listed(&one["part"]["shapes"]), "the objects the slide's own read lists: {read}");
    assert!(slide["shapes"].to_string().contains("Quarterly review"), "{read}");

    // An edit shows, a table with its cells' text.
    let id = slide["shapes"][0]["id"].clone();
    let text =
        json!({ "command": "drawing.text", "params": { "ids": [id], "text": { "paragraphs": [{ "runs": [{ "text": "Harbour report" }] }] } } });
    call(
        &kits,
        "slide_run",
        json!({ "path": "Deck.kslide", "target": { "id": slide["id"] }, "steps": [text, table(&json!([["Berth", "Boats"], ["North", "12"]]))] }),
    )
    .await;
    let read = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await;
    let shapes = &read["details"]["slides"][0]["shapes"];
    assert_eq!(shapes[0]["text"], "Harbour report", "{read}");
    assert!(shapes.as_array().unwrap().iter().any(|shape| shape["cells"] == json!([["Berth", "Boats"], ["North", "12"]])), "{read}");
    kits.shutdown().await;

    // The same through the person's editor, whose own reads stay as they were.
    let doc = SlideDocument::open("Deck.kslide", basic).unwrap();
    assert!(doc.inspect().unwrap()["slides"][0].get("shapes").is_none());
    assert_eq!(doc.agent_inspect().unwrap()["slides"][0]["shapes"], slide["shapes"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_deck_is_listed_from_its_start_within_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Deck.kslide"), include_bytes!("../../../conformance/basic.kslide")).unwrap();
    let kits = kits(dir.path());
    let read = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await;
    let first = read["details"]["slides"][0].clone();
    let text = json!({ "command": "drawing.text", "params": { "ids": [first["shapes"][0]["id"]], "text": { "paragraphs": [{ "runs": [{ "text": "word ".repeat(1_000) }] }] } } });
    let copies = vec![json!({ "command": "slide.duplicate", "params": {} }); 9];
    let steps: Vec<Value> = std::iter::once(text).chain(copies).collect();
    call(&kits, "slide_run", json!({ "path": "Deck.kslide", "target": { "id": first["id"] }, "steps": steps })).await;
    let read = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await;
    kits.shutdown().await;
    let slides = read["details"]["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 10);
    let listed = slides.iter().take_while(|slide| slide["shapes"].is_array()).count();
    assert!((2..10).contains(&listed), "{listed} slides are listed");
    assert!(slides[listed..].iter().all(|slide| slide.get("shapes").is_none() && slide["shapeCount"] == 2), "{read}");
    assert!(read["details"].to_string().len() < kition_slide_engine::cmd::inspect::OUTLINE_LIMIT + 4_000);
}

/// The formats of a deck cut at the limit are those its listed slides name, all of them and no other.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_deck_lists_the_formats_its_listed_slides_name() {
    fn named(value: &Value, out: &mut std::collections::BTreeSet<String>) {
        match value {
            Value::Object(members) => members.iter().for_each(|(name, value)| match (name.as_str(), value) {
                ("format", Value::String(format)) => drop(out.insert(format.clone())),
                _ => named(value, out),
            }),
            Value::Array(items) => items.iter().for_each(|item| named(item, out)),
            _ => {}
        }
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Deck.kslide"), include_bytes!("../../../conformance/basic.kslide")).unwrap();
    let kits = kits(dir.path());
    let first = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await["details"]["slides"][0]["id"].clone();
    let copies = vec![json!({ "command": "slide.duplicate", "params": {} }); 17];
    call(&kits, "slide_run", json!({ "path": "Deck.kslide", "target": { "id": first }, "steps": copies })).await;
    let read = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await;
    let slides = read["details"]["slides"].as_array().unwrap();
    let steps: Vec<Value> = slides
        .iter()
        .enumerate()
        .map(|(number, slide)| {
            let run = json!({ "text": "word ".repeat(550), "fontSize": 10 + number });
            let text = json!({ "paragraphs": [{ "runs": [run] }] });
            json!({ "command": "drawing.text", "at": { "part": { "id": slide["id"] } }, "params": { "ids": [slide["shapes"][0]["id"]], "text": text } })
        })
        .collect();
    call(&kits, "slide_run", json!({ "path": "Deck.kslide", "steps": steps })).await;
    let details = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await["details"].clone();
    kits.shutdown().await;
    let listed = details["slides"].as_array().unwrap().iter().filter(|slide| slide["shapes"].is_array()).count();
    assert!((11..18).contains(&listed), "{listed} slides are listed: enough for ten formats, and not all");
    let mut names = std::collections::BTreeSet::new();
    named(&details["slides"], &mut names);
    let formats: std::collections::BTreeSet<String> = details["formats"].as_object().unwrap().keys().cloned().collect();
    assert!(names.len() > 10, "{names:?}");
    assert_eq!(names, formats);
}

/// An agent fills in a deck after one read: the look of every text is named there, in the members
/// `drawing.text` takes, with a table's cells and the placeholders a new slide of each layout has.
#[tokio::test(flavor = "multi_thread")]
async fn the_deck_says_how_its_words_look_and_what_its_layouts_hold() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Deck.kslide"), include_bytes!("../../../conformance/basic.kslide")).unwrap();
    let kits = kits(dir.path());
    let slide = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await["details"]["slides"][0]["id"].clone();
    let frame = |y: u32| json!({ "x": 60, "y": y, "width": 400, "height": 60 });
    let look = json!({ "fontSize": 21, "bold": true, "color": { "theme": "accent2", "mods": [{ "kind": "luminanceMultiply", "amount": 0.75 }] } });
    let run = |text: &str, look: &Value| {
        let mut run = look.clone();
        run["text"] = json!(text);
        run
    };
    let plain = json!({ "paragraphs": [{ "align": "center", "runs": [run("Sample title", &look)] }] });
    let mixed =
        json!({ "paragraphs": [{ "runs": [run("Up ", &look), run("31%", &json!({ "fontSize": 40 }))] }, { "runs": [run("this year", &look)] }] });
    let boxed = |y: u32, text: &Value| json!({ "command": "drawing.insert", "params": { "kind": "textBox", "frame": frame(y), "text": text } });
    let steps = json!([boxed(20, &plain), boxed(120, &mixed), table(&json!([["Berth", "Boats"], ["North", "12"]]))]);
    let made = call(&kits, "slide_run", json!({ "path": "Deck.kslide", "target": { "id": slide }, "steps": steps })).await;
    let id = |step: usize| made["completed"][step]["result"]["id"].clone();
    let read = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide" })).await;
    let one = call(&kits, "slide_inspect", json!({ "path": "Deck.kslide", "target": { "id": slide } })).await;
    for (shapes, formats) in
        [(&read["details"]["slides"][0]["shapes"], &read["details"]["formats"]), (&one["part"]["shapes"], &one["part"]["formats"])]
    {
        let shape = |at: usize| shapes.as_array().unwrap().iter().find(|shape| shape["id"] == id(at)).unwrap_or_else(|| panic!("{read}"));
        let format = |named: &Value| &formats[named.as_str().unwrap_or_else(|| panic!("{named}: {read}"))];
        let title = format(&shape(0)["format"]);
        assert_eq!((&title["text"]["fontSize"], &title["text"]["bold"], &title["text"]["color"]), (&json!(21.0), &json!(true), &look["color"]));
        assert_eq!(title["paragraph"], json!({ "align": "center" }), "what is at rest is left out");
        let words = &shape(1)["paragraphs"];
        assert_eq!(
            (&words[0]["runs"][0]["text"], &words[0]["runs"][1]["text"], &words[1]["text"]),
            (&json!("Up "), &json!("31%"), &json!("this year"))
        );
        assert_eq!(format(&words[0]["runs"][1]["format"])["text"]["fontSize"], 40.0);
        assert_eq!(words[0]["runs"][0]["format"], words[1]["format"], "one look has one name");
        // A header is bold by the table's style.
        let cells = &shape(2)["cellFormats"];
        assert_eq!((&format(&cells[0][0])["text"]["bold"], &format(&cells[1][0])["text"]["bold"]), (&json!(true), &Value::Null), "{cells}");
    }
    let shapes = read["details"]["slides"][0]["shapes"].as_array().unwrap();
    assert_eq!(shapes.iter().find(|shape| shape["id"] == id(0)).unwrap()["frame"]["y"], 20.0);
    // Every look is written back as it was read.
    let steps: Vec<Value> = read["details"]["formats"]
        .as_object()
        .unwrap()
        .values()
        .map(|format| {
            let mut paragraph = format.get("paragraph").cloned().unwrap_or_else(|| json!({}));
            paragraph["runs"] = json!([run("Again", format.get("text").unwrap_or(&json!({})))]);
            json!({ "command": "drawing.text", "params": { "ids": [id(0)], "text": { "paragraphs": [paragraph] } } })
        })
        .collect();
    call(&kits, "slide_run", json!({ "path": "Deck.kslide", "steps": steps })).await;

    // What a new slide of a layout has to write in, and the colours the theme's names stand for.
    let master = &read["details"]["masters"][0];
    assert!(master["colors"]["accent1"].as_str().is_some_and(|color| color.starts_with('#')), "{master}");
    let layout = master["layouts"].as_array().unwrap().iter().find(|layout| layout["id"] == "titleAndContent").unwrap();
    let holds: Vec<&Value> = layout["placeholders"].as_array().unwrap().iter().map(|holds| &holds["placeholder"]).collect();
    assert!(holds.contains(&&json!("title")) && holds.len() == 2, "{layout}");
    assert!(layout["placeholders"][0]["frame"]["width"].as_f64().is_some_and(|width| width > 0.0), "{layout}");
    kits.shutdown().await;
}
