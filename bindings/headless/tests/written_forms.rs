//! What an agent is shown for a fill and a stroke it writes is what the drawing commands take: the
//! `fill` and `stroke` of `drawing.insert`, `drawing.format` and `drawing.connect`, as the kits'
//! MCP server lists them (`slide_commands`), name exactly the members the commands take, and not
//! the stored `office.Fill` and `office.Stroke`, which hold more (a stroke's `fill`, `compound`,
//! `penAlign` and `miterLimit`, a fill's `picture` and `group`, a gradient's `focus`): every listed
//! member is taken, and every member a command refuses is not listed (one way per thing).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::collections::BTreeSet;
use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_engine::cmd::drawing::{FILL_MEMBERS, GRADIENT_MEMBERS, STROKE_MEMBERS};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// The members a listed parameter's schema names.
fn members(schema: &Value) -> BTreeSet<String> {
    schema["properties"].as_object().map(|properties| properties.keys().cloned().collect()).unwrap_or_default()
}

/// A value for each member a command takes, to show it is taken.
fn sample(member: &str) -> Value {
    match member {
        "color" => json!({ "rgb": "#1E3A8A" }),
        "width" => json!(2),
        "dash" => json!("dash"),
        "cap" => json!("round"),
        "join" => json!("bevel"),
        "head" => json!({ "kind": "triangle" }),
        "tail" => json!({ "kind": "arrow" }),
        "none" | "background" => json!(true),
        "gradient" => json!({ "stops": [{ "position": 0, "color": { "rgb": "#FFFFFF" } }, { "position": 1, "color": { "rgb": "#1E3A8A" } }] }),
        "pattern" => json!({ "preset": "percent50", "fg": { "rgb": "#000000" }, "bg": { "rgb": "#FFFFFF" } }),
        "stops" => json!([{ "position": 0, "color": { "rgb": "#FFFFFF" } }, { "position": 1, "color": { "rgb": "#1E3A8A" } }]),
        "angle" => json!(90),
        "path" => json!("circle"),
        other => panic!("no sample for {other}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fill_and_a_stroke_are_listed_in_the_members_the_drawing_commands_take() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("Deck.kslide"), SlideDocument::create("Deck.kslide", 960, 540).unwrap().save(None).unwrap()).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
    let mut listed = std::collections::HashMap::new();
    for id in ["drawing.insert", "drawing.format", "drawing.connect"] {
        let input = json!({ "path": "Deck.kslide", "query": id });
        let answer = match parts::call_as(&kits, workspace.path(), "slide_commands", &input, CallOptions::default(), "agent").await {
            Some(Ok(output)) => output.output,
            Some(Err(error)) => panic!("slide_commands {id}: {}", error.structured()),
            None => panic!("slide_commands is no tool"),
        };
        let params = answer["commands"][0]["params"].clone();
        assert_eq!(answer["commands"][0]["id"], id, "{answer}");
        let stroke = &params["properties"]["stroke"];
        assert_eq!(members(stroke), names(STROKE_MEMBERS), "{id}: the stroke lists what the command takes: {stroke}");
        assert!(stroke.get("$ref").is_none(), "{id}: {stroke}");
        if id != "drawing.connect" {
            let fill = &params["properties"]["fill"];
            assert_eq!(members(fill), names(FILL_MEMBERS), "{id}: the fill lists what the command takes: {fill}");
            assert_eq!(members(&fill["properties"]["gradient"]), names(GRADIENT_MEMBERS), "{id}: {fill}");
        }
        listed.insert(id, params);
    }
    kits.shutdown().await;

    // Every listed member is taken by drawing.format (and by drawing.insert, which takes the same).
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let made = doc
        .execute(
            "drawing.insert",
            json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": 40, "y": 40, "width": 200, "height": 100 } }),
        )
        .unwrap()["id"]
        .clone();
    for member in STROKE_MEMBERS {
        let stroke = if *member == "none" { json!({ "none": true }) } else { json!({ *member: sample(member) }) };
        doc.execute("drawing.format", json!({ "ids": [made], "stroke": stroke })).unwrap_or_else(|e| panic!("stroke.{member}: {e}"));
    }
    for member in FILL_MEMBERS {
        doc.execute("drawing.format", json!({ "ids": [made], "fill": { *member: sample(member) } })).unwrap_or_else(|e| panic!("fill.{member}: {e}"));
    }
    let mut gradient = serde_json::Map::new();
    for member in GRADIENT_MEMBERS {
        gradient.insert((*member).to_owned(), sample(member));
    }
    doc.execute("drawing.format", json!({ "ids": [made], "fill": { "gradient": gradient } })).unwrap_or_else(|e| panic!("fill.gradient: {e}"));

    // What the stored types hold besides is refused, and none of it is listed.
    let refused = [
        ("stroke", json!({ "fill": { "color": { "rgb": "#000000" } } }), "fill"),
        ("stroke", json!({ "compound": "double" }), "compound"),
        ("stroke", json!({ "penAlign": "inset" }), "penAlign"),
        ("stroke", json!({ "miterLimit": 8 }), "miterLimit"),
        ("fill", json!({ "group": true }), "group"),
        ("fill", json!({ "picture": { "media": "x" } }), "picture"),
    ];
    for (parameter, value, member) in refused {
        let error = doc.execute("drawing.format", json!({ "ids": [made], parameter: value })).unwrap_err();
        assert!(error.contains(member), "{parameter}.{member}: {error}");
        for (id, params) in &listed {
            assert!(!members(&params["properties"][parameter]).contains(member), "{id}: {parameter} lists `{member}`, which is refused");
        }
    }
    for member in ["focus", "scaled", "tileRect", "rotateWithShape"] {
        let error = doc.execute("drawing.format", json!({ "ids": [made], "fill": { "gradient": { member: true } } })).unwrap_err();
        assert!(error.contains(member), "fill.gradient.{member}: {error}");
        for (id, params) in &listed {
            assert!(!members(&params["properties"]["fill"]["properties"]["gradient"]).contains(member), "{id}: the gradient lists `{member}`");
        }
    }
}
