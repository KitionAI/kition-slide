//! Positional input never silently follows a relocated shape.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};
use std::path::PathBuf;

async fn call(kits: &KitManager, action: &str, mut input: Value) -> Result<Value, Value> {
    input["path"] = json!("Identity.pptx");
    tools::call_as(kits, &format!("slide_{action}"), &input, CallOptions::default(), "held-agent")
        .await
        .unwrap()
        .map(|v| v.output)
        .map_err(|e| e.structured())
}

#[tokio::test(flavor = "multi_thread")]
async fn moved_shapes_keep_handles_but_old_addresses_refuse_relocated() {
    for spelling in ["identity", "scoped", "number"] {
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("Identity.pptx");
        let mut doc = SlideDocument::create("Identity.pptx", 960, 540).unwrap();
        doc.execute("textBox.insert", json!({"text": "Held", "frame": {"x": 10, "y": 10, "width": 100, "height": 50}})).unwrap();
        doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
        let second = doc.execute("slide.inspect", json!({"index": 1})).unwrap()["id"].clone();
        std::fs::write(&path, doc.save(Some("Identity.pptx")).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        let seen = call(&kits, "inspect", json!({"target": {"id": parts::slide_ids(&path)[0]}})).await.unwrap();
        let shape = seen["part"]["shapes"].as_array().unwrap().iter().find(|s| s["text"] == "Held").unwrap();
        // The slide's and the shape's numbers, as the saved file has them.
        let listed = doc.execute("slide.inspect", json!({"index": 0})).unwrap();
        let number = listed["shapes"].as_array().unwrap().iter().find(|s| s["text"] == "Held").unwrap()["id"].clone();
        let scoped = format!("shape:{}/{number}", listed["id"]);
        let id = match spelling {
            "scoped" => json!(scoped),
            "number" => number.clone(),
            _ => shape["id"].clone(),
        };
        let mut other = SlideDocument::open("Identity.pptx", &std::fs::read(&path).unwrap()).unwrap();
        other.execute("shape.move", json!({"ids": [shape["id"]], "toSlide": second})).unwrap();
        std::fs::write(&path, other.save(Some("Identity.pptx")).unwrap()).unwrap();
        let mut params = json!({"ids": [id], "text": {"paragraphs": [{"runs": [{"text": "After move"}]}]}});
        if spelling == "number" {
            params["onSlide"] = json!(1);
        }
        let result = call(&kits, "run", json!({"basis": seen["revision"], "steps": [{"command": "drawing.text", "params": params}]})).await;
        kits.shutdown().await;
        if spelling == "identity" {
            assert!(result.is_ok(), "persistent identity follows the shape: {result:?}");
        } else {
            // A positional address (a slide-and-number id, or a number with `onSlide`) is no way
            // to name a shape: refused before anything runs, so it cannot write a relocated shape.
            let error = result.expect_err("the old address must not write a relocated shape");
            // Refused by the parameter's schema or by the kit, which names the id form.
            assert!(matches!(error["error"]["code"].as_str(), Some("invalid-params" | "command-failed")), "{spelling}: {error}");
            assert!(spelling == "number" || error["error"]["message"].as_str().unwrap().contains("a shape's id"), "{spelling}: {error}");
        }
    }
}

/// A positional address (a slide-and-number id, or a number with `onSlide`) is refused before
/// anything runs, so a renumbering by another program can never make it name another shape.
#[tokio::test(flavor = "multi_thread")]
async fn renumbered_positional_addresses_refuse_relocated() {
    for spelling in ["number", "scoped"] {
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("Identity.pptx");
        let mut doc = SlideDocument::create("Identity.pptx", 960, 540).unwrap();
        for text in ["Held", "Other"] {
            doc.execute("textBox.insert", json!({"text": text, "frame": {"x": 10, "y": 10, "width": 100, "height": 50}})).unwrap();
        }
        let listed = doc.execute("slide.inspect", json!({"index": 0})).unwrap();
        let number = |text: &str| listed["shapes"].as_array().unwrap().iter().find(|s| s["text"] == text).unwrap()["id"].as_u64().unwrap() as u32;
        let (a, b) = (number("Held"), number("Other"));
        std::fs::write(&path, doc.save(Some("Identity.pptx")).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        let seen = call(&kits, "inspect", json!({"target": {"id": parts::slide_ids(&path)[0]}})).await.unwrap();
        let mut file = kition_slide_engine::cmd::file::open_slide_file("Identity.pptx", &std::fs::read(&path).unwrap()).unwrap();
        for shape in &mut std::sync::Arc::make_mut(&mut file.slides[0]).shapes {
            if shape.id.0 == a {
                shape.id.0 = b;
            } else if shape.id.0 == b {
                shape.id.0 = a;
            }
        }
        std::fs::write(&path, kition_slide_engine::cmd::file::save_bytes(&file, "pptx").unwrap()).unwrap();
        let before = std::fs::read(&path).unwrap();
        let params = match spelling {
            "scoped" => json!({"ids": [format!("shape:{}/{a}", listed["id"])], "text": {"paragraphs": [{"runs": [{"text": "Wrong target"}]}]}}),
            _ => json!({"ids": [a], "onSlide": 1, "text": {"paragraphs": [{"runs": [{"text": "Wrong target"}]}]}}),
        };
        let result = call(&kits, "run", json!({"basis": seen["revision"], "steps": [{"command": "drawing.text", "params": params}]})).await;
        kits.shutdown().await;
        let error = result.expect_err("a positional address must not write");
        // Refused before it runs: by the form check, or by the guard when the address now names
        // another shape (`relocated`).
        assert!(matches!(error["error"]["code"].as_str(), Some("invalid-params" | "command-failed" | "conflict")), "{spelling}: {error}");
        assert_eq!(std::fs::read(&path).unwrap(), before, "{spelling}: nothing written");
    }
}
