//! `kition-slide` draws with the fonts the kit brings (KHP A39), wherever it runs and with no environment
//! variable naming a font folder: they are files the kit's lock lists, beside the executable or in the
//! machine's folder for all kits, and the executable holds none of them. Chinese and Arabic text that names
//! no font of its own is written in the kit's.
//!
//! Case: `regressions/issue-package-fonts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod parts;

use std::path::{Path, PathBuf};

use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const PROGRAM: &str = env!("CARGO_BIN_EXE_kition-slide");

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    let answer = tools::call_as(kits, tool, &input, CallOptions::default(), "agent-fonts").await.unwrap_or_else(|| panic!("{tool} is no tool"));
    answer.map(|output| output.output).unwrap_or_else(|error| panic!("{tool} {input}: {}", error.structured()))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_writes_latin_chinese_and_arabic() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    // A kit's process is started with an empty environment.
    let kits = KitManager::new(Some(root.clone()), vec![(kit, Some(PathBuf::from(PROGRAM)))]);
    call(&kits, "slide_create", json!({ "path": "plan.pptx" })).await;
    let seen = call(&kits, "slide_inspect", json!({ "path": "plan.pptx" })).await;
    let slide = parts::slide_ids(&root.join("plan.pptx"))[0].clone();
    let steps: Vec<Value> = ["Quarterly plan", "季度计划", "مرحبا"]
        .iter()
        .enumerate()
        .map(|(at, text)| {
            let frame = json!({ "x": 60, "y": 60 + 100 * at, "width": 600, "height": 80 });
            json!({ "command": "drawing.insert", "params": { "kind": "textBox", "frame": frame, "text": { "paragraphs": [{ "runs": [{ "text": text }] }] } } })
        })
        .collect();
    call(&kits, "slide_run", json!({ "path": "plan.pptx", "basis": seen["revision"], "target": { "id": slide }, "steps": steps })).await;
    call(&kits, "kit_export", json!({ "path": "plan.pptx", "to": "plan.pdf" })).await;
    kits.shutdown().await;
    let pdf = std::fs::read(root.join("plan.pdf")).unwrap();
    for name in ["Inter", "DroidSansFallback", "NotoSansArabic"] {
        assert!(pdf.windows(name.len()).any(|window| window == name.as_bytes()), "no text in {name}");
    }
}

#[test]
fn the_executable_holds_no_font() {
    let program = std::fs::read(PROGRAM).unwrap();
    let files = kition_resources::RepositoryFiles::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    for path in files.paths() {
        let font = files.read(path).unwrap();
        // A stretch from its middle, where outlines are: no other file has the same.
        let part = &font[font.len() / 2..font.len() / 2 + 64];
        assert!(!program.windows(part.len()).any(|window| window == part), "{path} is compiled in");
    }
}
