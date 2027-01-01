//! A host's own write (`origin: "system"`) into a closed presentation: `slide_run` takes and answers
//! the same ids as an agent's (agent-interface R16).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::{CallOptions, SystemOrigin};
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Report.pptx";

fn is_shape_id(value: &Value) -> bool {
    value.as_str().is_some_and(|id| id.strip_prefix("shape:").is_some_and(|rest| rest.len() == 32))
}

// regressions/issue-host-steps-refused
#[tokio::test(flavor = "multi_thread")]
async fn a_hosts_run_on_a_closed_file_takes_and_answers_an_agents_ids() {
    for system in [None, Some(SystemOrigin::new("sync").unwrap())] {
        let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
        doc.execute("slide.layout", json!({ "layout": "blank" })).unwrap();
        doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
        let number = doc.execute("shape.insert", json!({ "preset": "rect", "frame": { "x": 40, "y": 40, "width": 72, "height": 36 } })).unwrap();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(NAME), doc.save(Some(NAME)).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        let root = workspace.path();
        let run = async |steps: Value| -> Result<Value, String> {
            let options = CallOptions { system, ..CallOptions::default() };
            let input = json!({ "path": NAME, "target": { "slide": 2 }, "steps": steps });
            let answer = parts::call_as(&kits, root, "slide_run", &input, options, "caller").await.unwrap();
            answer.map(|answer| answer.output).map_err(|error| error.structured().to_string())
        };
        let read = run(json!([{ "command": "drawing.describe", "params": {} }])).await.unwrap_or_else(|error| panic!("{system:?}: {error}"));
        let read = &read["completed"][0]["result"];
        let shape = read["objects"][0]["id"].clone();
        assert!(is_shape_id(&shape), "{system:?}: {read}");
        assert_eq!(read["slide"], parts::slide_ids(&root.join(NAME))[1], "{system:?}: the slide read is named");
        let copied =
            run(json!([{ "command": "edit.duplicate", "params": { "ids": [shape] } }])).await.unwrap_or_else(|error| panic!("{system:?}: {error}"));
        assert!(is_shape_id(&copied["completed"][0]["result"]["ids"][0]), "{system:?}: {copied}");
        let refused = run(json!([{ "command": "drawing.format", "params": { "ids": [number["id"]], "fill": { "none": true } } }])).await.unwrap_err();
        assert!(refused.contains("ids"), "{system:?}: {refused}");
        kits.shutdown().await;
    }
}
