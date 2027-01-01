//! What an agent reads with `animation.get` through Kition's tools is of the slide its run names
//! or made, with and without `basis`; a run that names no slide of several is refused.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Read.pptx";

/// Three slides, each with one text box; answers the file, and the last slide's id and its box's.
fn deck() -> (Vec<u8>, Value, Value) {
    let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
    for i in 0..3 {
        if i > 0 {
            doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
        }
        doc.execute("textBox.insert", json!({ "frame": { "x": 10, "y": 300, "width": 200, "height": 50 }, "text": format!("S{i}") })).unwrap();
    }
    let bytes = doc.save(Some(NAME)).unwrap();
    let mut saved = SlideDocument::open(NAME, &bytes).unwrap();
    let last = saved.execute("slide.inspect", json!({ "index": 2, "select": false })).unwrap();
    (bytes, last["id"].clone(), last["shapes"][0]["toolId"].clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_reads_the_animations_of_the_slide_it_names_or_made() {
    let (bytes, last, shape) = deck();
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join(NAME), &bytes).unwrap();
    let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
    let root = workspace.path();
    let run = async |mut input: Value| -> Result<Value, Value> {
        input["path"] = json!(NAME);
        let answer = parts::call_as(&kits, root, "slide_run", &input, CallOptions::default(), "reader").await.unwrap();
        answer.map(|answer| answer.output).map_err(|error| error.structured())
    };
    let add = json!({ "command": "animation.add", "params": { "ids": [shape], "effect": "fade", "duration": 600, "start": "onClick" } });
    let get = json!({ "command": "animation.get", "params": {} });
    let named = json!({ "command": "animation.get", "params": { "id": last } });

    let mut revision = run(json!({ "steps": [add] })).await.unwrap()["revision"].clone();
    for guarded in [false, true] {
        let with_basis = |mut input: Value, revision: &Value| {
            if guarded {
                input["basis"] = revision.clone();
            }
            input
        };
        // By `id`, and by the run's `target`.
        for input in [json!({ "steps": [named] }), json!({ "target": { "id": last }, "steps": [get] })] {
            let answer = run(with_basis(input.clone(), &revision)).await.unwrap_or_else(|error| panic!("{input}: {error}"));
            let read = &answer["completed"][0]["result"];
            assert_eq!((&read[0]["shape"], &read[0]["effect"], &read[0]["duration"]), (&shape, &json!("fade"), &json!(600)), "{input}: {answer}");
            assert_eq!(read[0]["start"], "onClick", "{answer}");
        }
        // The first slide, which the run does not name, has none: that is not the answer.
        for steps in [json!([get]), json!([named, get])] {
            let refused = run(with_basis(json!({ "steps": steps }), &revision)).await.expect_err("no slide is named").to_string();
            assert!(refused.contains("has not named a slide") && refused.contains("slide:257"), "{refused}");
        }
        // A step that names no slide reads the one the step before it named, and the next run names its own.
        let steps = json!([{ "command": "animation.get", "params": {}, "at": { "part": { "id": last } } }, get]);
        let answer = run(with_basis(json!({ "steps": steps }), &revision)).await.unwrap_or_else(|error| panic!("the next step: {error}"));
        assert_eq!(answer["completed"][1]["result"][0]["shape"], shape, "{answer}");
        let failing = json!([{ "command": "animation.get", "params": {}, "at": { "part": { "id": last } } }, { "command": "slide.delete", "params": { "ids": ["slide:9"] } }]);
        run(with_basis(json!({ "steps": failing }), &revision)).await.expect_err("there is no such slide");
        assert!(run(with_basis(json!({ "steps": [get] }), &revision)).await.is_err(), "the run before it is over");
        // A slide the run made is the one its next steps act on.
        let drawn = json!({ "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": { "x": 10, "y": 10, "width": 90, "height": 50 } });
        let steps = json!([
            { "command": "slide.new", "params": { "layout": "blank" } },
            { "command": "drawing.insert", "params": drawn, "as": "drawn" },
            { "command": "animation.add", "params": { "ids": ["$drawn"], "effect": "wipe" } },
            get
        ]);
        let answer = run(with_basis(json!({ "steps": steps }), &revision)).await.unwrap_or_else(|error| panic!("the slide made: {error}"));
        assert_eq!(answer["completed"][3]["result"][0]["effect"], "wipe", "{answer}");
        revision = answer["revision"].clone();
    }
    kits.shutdown().await;
}
