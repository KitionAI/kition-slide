//! A `.pptx` with no slides takes new slides through the agent tools, in the real `kition-slide`
//! process: `slide.new`, `slide.fromOutline` and an object-model batch that creates a slide, each
//! on the presentation as opened, then every read works and the file saves with the slides. The first slide
//! added to such a presentation had an id below 256, which its KDM state refused; from then on every call on
//! the file failed with "the slide has no KDM state and none could be made".
//!
//! Case: `regressions/issue-empty-presentation-new-slide`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const NAME: &str = "Empty.pptx";

fn kits(workspace: &Path) -> KitManager {
    let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    KitManager::new(Some(workspace.to_owned()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))])
}

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    // The kit offers agents no `slide_batch`: object-model operations are the environment's.
    let answer = if tool == "slide_batch" {
        tools::call_as_environment(kits, tool, &input, CallOptions::default(), "empty-presentation").await
    } else {
        tools::call_as(kits, tool, &input, CallOptions::default(), "empty-presentation").await
    };
    match answer.unwrap() {
        Ok(answer) => answer.output,
        Err(error) => panic!("{tool}: {}", error.message),
    }
}

/// A workspace holding a `.pptx` with no slides (a presentation whose slides were all deleted, saved).
fn workspace() -> tempfile::TempDir {
    let mut presentation = kition_slide_engine::Session::with_new();
    let first = kition_slide_engine::cmd::inspect::slide_tool_id(presentation.doc().unwrap().doc.slides[0].id);
    presentation.execute("slide.delete", &json!({"ids": [first]})).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join(NAME), presentation.document_bytes("pptx").unwrap()).unwrap();
    workspace
}

/// What `slide_inspect` says of the presentation, and that `slide_check` and `slide_query` answer.
async fn reads(kits: &KitManager) -> Value {
    call(kits, "slide_check", json!({ "path": NAME })).await;
    call(kits, "slide_query", json!({ "path": NAME, "follow": "slides", "fields": [] })).await;
    call(kits, "slide_inspect", json!({ "path": NAME })).await
}

fn starts_with(seen: &Value, summary: &str) -> bool {
    seen["summary"].as_str().is_some_and(|text| text.starts_with(summary))
}

async fn adds(steps: Value, slides: &str) {
    let workspace = workspace();
    let kits = kits(workspace.path());
    let seen = call(&kits, "slide_inspect", json!({ "path": NAME })).await;
    assert!(starts_with(&seen, "0 slides"), "{seen}");
    let ran = call(&kits, "slide_run", json!({ "path": NAME, "steps": steps })).await;
    assert_eq!(ran["saved"], true, "{ran}");
    let seen = reads(&kits).await;
    assert!(starts_with(&seen, slides), "{seen}");
    // A second edit, and the file read again by a new process.
    call(&kits, "slide_run", json!({ "path": NAME, "steps": [{ "command": "slide.new", "params": {} }] })).await;
    kits.shutdown().await;
    let kits = self::kits(workspace.path());
    let seen = reads(&kits).await;
    assert!(seen["summary"].as_str().is_some_and(|text| !text.starts_with("0 slides")), "{seen}");
    kits.shutdown().await;
}

#[tokio::test]
async fn slide_new_adds_the_first_slide_to_a_pptx_with_no_slides() {
    adds(json!([{ "command": "slide.new", "params": {} }]), "1 slide").await;
}

#[tokio::test]
async fn slides_from_an_outline_go_into_a_pptx_with_no_slides() {
    adds(json!([{ "command": "slide.fromOutline", "params": { "text": "One\nTwo" } }]), "2 slides").await;
}

#[tokio::test]
async fn a_batch_creates_the_first_slide_of_a_pptx_with_no_slides() {
    let workspace = workspace();
    let kits = kits(workspace.path());
    call(&kits, "slide_inspect", json!({ "path": NAME })).await;
    call(
        &kits,
        "slide_batch",
        json!({ "path": NAME, "ops": [{ "op": "create", "type": "Slide", "in": "slide-file.slides", "at": 0, "fields": {} }] }),
    )
    .await;
    let seen = reads(&kits).await;
    assert!(starts_with(&seen, "1 slide"), "{seen}");
    call(&kits, "slide_run", json!({ "path": NAME, "steps": [{ "command": "slide.new", "params": {} }] })).await;
    let seen = reads(&kits).await;
    assert!(starts_with(&seen, "2 slides"), "{seen}");
    kits.shutdown().await;
}
