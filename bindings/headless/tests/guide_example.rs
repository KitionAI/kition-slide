//! The start section of the agent guide (`agent/guide.md`, between its `agent-start` markers) is
//! what a model reads first: its `slide_run` example runs as written, through the kits' MCP
//! server's tools on the `kition-slide` executable, on a presentation `slide_create` made; and its
//! `slide.headerFooter` step puts the footer and the slide number on every slide, slides added
//! later too. The start section stays within its 3,500 characters.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;

use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_model::{PhType, SlideFile};
use serde_json::{Value, json};

const GUIDE: &str = include_str!("../../../agent/guide.md");

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

/// The start section, trimmed.
fn start() -> &'static str {
    let from = GUIDE.find("<!-- agent-start -->").unwrap() + "<!-- agent-start -->".len();
    let to = GUIDE.find("<!-- /agent-start -->").unwrap();
    GUIDE[from..to].trim()
}

/// The start section's `slide_run` example: its input.
fn example() -> Value {
    let block = start().split("```json").nth(1).and_then(|rest| rest.split("```").next()).unwrap();
    let input = block.trim().strip_prefix("slide_run").unwrap().trim();
    serde_json::from_str(input).unwrap_or_else(|e| panic!("the example is JSON: {e}\n{input}"))
}

async fn call(kits: &KitManager, workspace: &std::path::Path, tool: &str, input: &Value) -> Value {
    match parts::call_as(kits, workspace, tool, input, CallOptions::default(), "agent").await {
        Some(Ok(output)) => output.output,
        Some(Err(error)) => panic!("{tool} {input}: {}", error.structured()),
        None => panic!("{tool} is no tool"),
    }
}

fn slide_file(path: &std::path::Path) -> SlideFile {
    kition_slide_engine::cmd::file::open_slide_file("Review.pptx", &std::fs::read(path).unwrap()).unwrap()
}

/// Whether every slide of `deck` shows the footer `text` and the slide number.
fn footed(deck: &SlideFile, text: &str) -> Result<(), String> {
    for (n, slide) in deck.slides.iter().enumerate() {
        let number = slide.shapes.iter().any(|shape| shape.ph_type() == Some(PhType::SlideNum));
        let footer =
            slide.shapes.iter().any(|shape| shape.ph_type() == Some(PhType::Footer) && shape.text.as_ref().is_some_and(|t| t.text() == text));
        if !(number && footer) {
            return Err(format!("slide {}: slide number {number}, footer {footer}", n + 1));
        }
    }
    Ok(())
}

#[test]
fn the_start_section_stays_within_its_budget() {
    let length = start().chars().count();
    assert!(length <= 3_500, "the start section is {length} characters");
    assert!(start().contains("slide.headerFooter"), "the start section names the footer's call");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_sections_example_runs_as_written_and_numbers_every_slide() {
    let workspace = tempfile::tempdir().unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
    let mut input = example();
    let path = input["path"].as_str().unwrap().to_owned();
    call(&kits, workspace.path(), "slide_create", &json!({ "path": path })).await;
    let listed = call(&kits, workspace.path(), "slide_inspect", &json!({ "path": path })).await;
    let first = listed["details"]["slides"][0]["id"].clone();
    assert!(first.as_str().is_some_and(|id| id.starts_with("slide:")), "{listed}");
    // The example as written, on the slide the new presentation has.
    input["target"]["id"] = first;
    let ran = call(&kits, workspace.path(), "slide_run", &input).await;
    let step = example()["steps"].as_array().unwrap().iter().find(|step| step["command"] == "slide.headerFooter").cloned().unwrap();
    let text = step["params"]["footerText"].as_str().unwrap().to_owned();
    // A slide added later has them too.
    call(&kits, workspace.path(), "slide_run", &json!({ "path": path, "steps": [{ "command": "slide.new", "params": { "layout": "blank" } }] }))
        .await;
    kits.shutdown().await;
    let deck = slide_file(&workspace.path().join(&path));
    assert_eq!(deck.slides.len(), 2, "{ran}");
    footed(&deck, &text).unwrap_or_else(|e| panic!("{e}: {ran}"));
    let shapes = deck.slides[0].shapes.iter().filter(|shape| shape.ph_type().is_none()).count();
    assert!(shapes >= 3, "the title, table and chart are on the slide: {ran}");
}
