//! A new presentation is a `.pptx` file (owner, 2026-12-04: new documents use the standard format)
//! unless the person asks for a `.kslide` by name: the manifest's first `creates` entry is `pptx`
//! (what Desktop's New makes, and what `slide_create`'s description, the agent tools' example path
//! and a host's "use a .pptx file" guidance name), and `slide_create` of a `.pptx` path makes a real
//! `.pptx` that the kit then edits and saves as `.pptx`, through the real `kition-slide` process. A
//! `.kslide` is made when its path names one.
//!
//! Case: `slide.file.presentations/create-pptx`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::{Path, PathBuf};

use kition_kit::session::sha256_hex;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

fn kits(workspace: &Path) -> KitManager {
    let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    KitManager::new(Some(workspace.to_owned()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))])
}

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    match tools::call_as(kits, tool, &input, CallOptions::default(), "creator").await.unwrap() {
        Ok(answer) => answer.output,
        Err(error) => panic!("{tool}: {}", error.message),
    }
}

/// Whether `bytes` is a `.pptx` package: a zip holding `ppt/presentation.xml`.
fn is_pptx(bytes: &[u8]) -> bool {
    let name = b"ppt/presentation.xml";
    bytes.starts_with(b"PK\x03\x04") && bytes.windows(name.len()).any(|window| window == name)
}

#[tokio::test]
async fn the_first_new_presentation_format_is_pptx() {
    let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let extensions: Vec<&str> = manifest["creates"].as_array().unwrap().iter().filter_map(|entry| entry["extension"].as_str()).collect();
    assert_eq!(extensions, ["pptx", "kslide"], ".pptx first, Kition's own format when asked for");
    let workspace = tempfile::tempdir().unwrap();
    let kits = kits(workspace.path());
    let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    assert_eq!(definition.guidance().map(|text| text.starts_with("Use a `.pptx` file")), definition.agent.use_for.map(|_| true));
    let create = tools::specs().into_iter().find(|spec| spec.name == "slide_create").expect("slide_create is a tool");
    assert!(create.description.contains("(.pptx, .kslide)"), "{}", create.description);
    assert_eq!(
        create.input_schema["properties"]["path"]["description"],
        "Workspace-relative path of the new file, for example `Untitled slide.pptx`."
    );
    kits.shutdown().await;
}

#[tokio::test]
async fn slide_create_makes_a_pptx_the_kit_edits_and_saves_as_pptx() {
    let workspace = tempfile::tempdir().unwrap();
    let kits = kits(workspace.path());
    let created = call(&kits, "slide_create", json!({ "path": "Kition 简介.pptx", "size": { "width": 960, "height": 540 } })).await;
    let file = workspace.path().join("Kition 简介.pptx");
    let version = sha256_hex(&std::fs::read(&file).unwrap());
    assert_eq!(created["files"], json!([{ "path": "Kition 简介.pptx", "created": true, "version": version }]), "{created}");
    assert!(is_pptx(&std::fs::read(&file).unwrap()), "the new file is a .pptx package");

    let seen = call(&kits, "slide_inspect", json!({ "path": "Kition 简介.pptx" })).await;
    let steps: Vec<Value> = ["Kition 是什么", "一个入口，多种内容"]
        .iter()
        .map(|title| json!({ "command": "slide.new", "params": { "layout": "titleAndContent", "title": title, "body": "第一行\n第二行" } }))
        .collect();
    let ran = call(&kits, "slide_run", json!({ "path": "Kition 简介.pptx", "basis": seen["revision"], "steps": steps })).await;
    assert_eq!(ran["saved"], true, "{ran}");
    kits.shutdown().await;

    let bytes = std::fs::read(&file).unwrap();
    assert!(is_pptx(&bytes), "saved as .pptx, not as .kslide");
    let again = kits_again(workspace.path()).await;
    assert!(again["summary"].as_str().is_some_and(|summary| summary.starts_with("3 slides")), "{again}");
    assert!(again.to_string().contains("一个入口，多种内容"), "the Chinese titles were saved: {again}");
}

/// The file read again by a new kit process: its document and slides.
async fn kits_again(workspace: &Path) -> Value {
    let kits = kits(workspace);
    let third = parts::slide_ids(&workspace.join("Kition 简介.pptx"))[2].clone();
    let answer = call(&kits, "slide_inspect", json!({ "path": "Kition 简介.pptx", "target": { "id": third } })).await;
    kits.shutdown().await;
    answer
}

#[tokio::test]
async fn a_kslide_is_made_when_its_path_names_one() {
    let workspace = tempfile::tempdir().unwrap();
    let kits = kits(workspace.path());
    let created = call(&kits, "slide_create", json!({ "path": "Deck.kslide" })).await;
    let bytes = std::fs::read(workspace.path().join("Deck.kslide")).unwrap();
    assert_eq!(created["files"], json!([{ "path": "Deck.kslide", "created": true, "version": sha256_hex(&bytes) }]), "{created}");
    assert!(bytes.starts_with(b"PK\x03\x04") && !is_pptx(&bytes), "Kition's own format");
    kits.shutdown().await;
}

#[tokio::test]
async fn kit_export_writes_the_deck() {
    let workspace = tempfile::tempdir().unwrap();
    let kits = kits(workspace.path());
    call(&kits, "kit_create", json!({ "path": "Deck.pptx" })).await;
    for (name, signature) in [("Deck.pdf", &b"%PDF-"[..]), ("Slide.png", &b"\x89PNG\r\n\x1a\n"[..]), ("Copy.pptx", &b"PK\x03\x04"[..])] {
        let result = call(&kits, "kit_export", json!({ "path": "Deck.pptx", "to": name })).await;
        assert_eq!(result["files"][0]["path"], name);
        assert!(std::fs::read(workspace.path().join(name)).unwrap().starts_with(signature));
    }
    assert_eq!(std::fs::read(workspace.path().join("Copy.pptx")).unwrap(), std::fs::read(workspace.path().join("Deck.pptx")).unwrap());
    kits.shutdown().await;
}

/// An agent hands a `.kslide` to someone without Kition: `slide_export` writes a `.pptx` that opens as
/// the same slides, and says what it does not hold of them.
#[tokio::test]
async fn an_agent_turns_a_kslide_into_a_pptx() {
    let workspace = tempfile::tempdir().unwrap();
    let kits = kits(workspace.path());
    call(&kits, "slide_create", json!({ "path": "Plan.kslide" })).await;
    let source = workspace.path().join("Plan.kslide");
    let first = parts::slide_ids(&source)[0].clone();
    let steps = json!([
        { "command": "slide.new", "params": { "layout": "titleAndContent", "title": "The quay wall", "body": "Repaired by May" } },
        { "command": "comment.add", "params": { "anchor": { "page": first }, "body": "Which one?" } },
    ]);
    let seen = call(&kits, "slide_inspect", json!({ "path": "Plan.kslide" })).await;
    call(&kits, "slide_run", json!({ "path": "Plan.kslide", "basis": seen["revision"], "steps": steps })).await;
    let before = std::fs::read(&source).unwrap();

    let answer = call(&kits, "slide_export", json!({ "path": "Plan.kslide", "to": "Plan.pptx" })).await;
    assert_eq!(answer["files"][0]["path"], "Plan.pptx", "{answer}");
    // An agent nobody named signs with its account, which the file holds whole.
    assert_eq!(answer.get("note"), None, "nothing is left out: {answer}");
    assert_eq!(std::fs::read(&source).unwrap(), before, "the .kslide is as it was");
    let file = std::fs::read(workspace.path().join("Plan.pptx")).unwrap();
    assert!(is_pptx(&file));
    let deck = kition_slide_engine::cmd::file::open_slide_file("Plan.pptx", &file).unwrap();
    assert_eq!(deck.slides.len(), 2);
    assert_eq!(deck.slides[1].title(), "The quay wall");
    assert_eq!(deck.slides[0].comments.iter().map(|thread| thread.text.as_str()).collect::<Vec<_>>(), ["Which one?"]);
    assert!(deck.slides[0].comments[0].author.starts_with("agent"), "{}", deck.slides[0].comments[0].author);
    kits.shutdown().await;
}

#[tokio::test]
async fn kit_export_writes_one_movie_and_preserves_the_source() {
    let workspace = tempfile::tempdir().unwrap();
    let kits = kits(workspace.path());
    for path in ["Show.pptx", "Show.kslide"] {
        call(&kits, "kit_create", json!({"path":path})).await;
        let source = std::fs::read(workspace.path().join(path)).unwrap();
        let to = format!("{path}.mp4");
        let result = call(&kits, "kit_export", json!({"path":path,"to":to,"options":{"fps":5,"secondsPerSlide":0.4,"scale":0.1}})).await;
        assert_eq!(result["files"][0]["path"], to);
        let movie = std::fs::read(workspace.path().join(to)).unwrap();
        assert_eq!(&movie[4..8], b"ftyp");
        assert!(movie.windows(4).any(|w| w == b"avc1"));
        assert_eq!(std::fs::read(workspace.path().join(path)).unwrap(), source);
    }
    kits.shutdown().await;
}
