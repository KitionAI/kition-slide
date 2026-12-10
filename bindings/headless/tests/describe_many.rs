//! Through the kits' MCP server's tools on the `kition-slide` executable, as an agent calls it:
//! one `drawing.describe` step names shapes of two slides by the ids `slide_inspect` listed, and
//! its answer holds both, each by its id; a step that changes shapes of two slides is refused, and
//! nothing changes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{CallOptions, KitToolResult};
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

async fn call(kits: &KitManager, workspace: &std::path::Path, tool: &str, input: &Value) -> Option<KitToolResult> {
    parts::call_as(kits, workspace, tool, input, CallOptions::default(), "agent").await
}

/// The id of the shape whose text is `text` on a slide as `slide_inspect` lists it.
fn id_of(listed: &Value, text: &str) -> Value {
    let shapes = listed["part"]["shapes"].as_array().or_else(|| listed["shapes"].as_array()).unwrap_or_else(|| panic!("{listed}"));
    shapes.iter().find(|shape| shape["text"] == text).map(|shape| shape["id"].clone()).unwrap_or_else(|| panic!("no {text}: {listed}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn one_describe_step_reads_shapes_of_two_slides() {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    doc.execute("slide.layout", json!({ "layout": "blank" })).unwrap();
    doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 400, "height": 80}, "text": "Alpha" })).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 400, "height": 80}, "text": "Beta" })).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("Deck.pptx"), doc.save(Some("Deck.pptx")).unwrap()).unwrap();
    let before = std::fs::read(workspace.path().join("Deck.pptx")).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
    let inspect = |n: u64| json!({ "path": "Deck.pptx", "target": { "slide": n } });
    let first = call(&kits, workspace.path(), "slide_inspect", &inspect(1)).await.unwrap().unwrap().output;
    let second = call(&kits, workspace.path(), "slide_inspect", &inspect(2)).await.unwrap().unwrap().output;
    let (alpha, beta) = (id_of(&first, "Alpha"), id_of(&second, "Beta"));
    let read = json!({ "path": "Deck.pptx", "steps": [{ "command": "drawing.describe", "params": { "ids": [beta, alpha] } }] });
    let ran = match call(&kits, workspace.path(), "slide_run", &read).await.unwrap() {
        Ok(output) => output.output,
        Err(error) => panic!("describe of two slides' shapes: {}", error.structured()),
    };
    let text = ran.to_string();
    let (at_beta, at_alpha) = (text.find("\"Beta\"").unwrap_or_else(|| panic!("{ran}")), text.find("\"Alpha\"").unwrap_or_else(|| panic!("{ran}")));
    assert!(at_beta < at_alpha, "in the order given: {ran}");
    for id in [&alpha, &beta] {
        assert!(text.contains(&id.to_string()), "{id}: {ran}");
    }
    // Deleting them in one step is refused: a change acts on one slide's shapes.
    let delete = json!({ "path": "Deck.pptx", "steps": [{ "command": "drawing.delete", "params": { "ids": [alpha, beta] } }] });
    let refused = call(&kits, workspace.path(), "slide_run", &delete).await.unwrap();
    let error = refused.err().map(|error| error.structured().to_string()).unwrap_or_else(|| panic!("deleting shapes of two slides ran"));
    assert!(error.contains("two slides"), "{error}");
    kits.shutdown().await;
    assert_eq!(std::fs::read(workspace.path().join("Deck.pptx")).unwrap(), before, "nothing written");
}
