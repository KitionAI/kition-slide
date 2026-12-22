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
    assert!(read["details"]["slides"].to_string().len() < kition_slide_engine::cmd::inspect::OUTLINE_LIMIT + 4_000);
}
