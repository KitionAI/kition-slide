//! A host's steps through the tools (`origin: "system"`) are in the form `slide_commands` lists, as
//! an agent's are, on a closed presentation and on an open one (agent-interface R16); a host's own
//! call in the page is in the editor's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::dispatch::in_page;
use kition_kit::testing::check_host_steps;
use kition_kit::{CallContext, KitDocument};
use kition_slide_engine::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn deck() -> SlideDocument {
    SlideDocument::create("Review.pptx", 960, 540).unwrap()
}

/// Runs `step` as the kit's tools do: the slide it works on is set first.
fn step(doc: &mut SlideDocument, step: &Value, origin: &Origin) -> Result<Value, String> {
    let context: CallContext = serde_json::from_value(step.get("at").cloned().unwrap_or_else(|| json!({}))).unwrap();
    doc.set_context(&context)?;
    doc.execute_as(step["command"].as_str().unwrap(), step["params"].clone(), origin)
}

/// The steps of the guide's first `slide_run`, on the slide it names.
fn guide() -> Value {
    let guide = include_str!("../../../agent/guide.md").split("\nslide_run ").nth(1).unwrap();
    let run = serde_json::Deserializer::from_str(guide).into_iter::<Value>().next().unwrap().unwrap();
    let mut steps = run["steps"].clone();
    steps[0]["at"] = json!({ "part": { "slide": 1 } });
    steps
}

fn shape(x: i32) -> Value {
    json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": x, "y": 40, "width": 72, "height": 36 } })
}

fn is_shape_id(value: &Value) -> bool {
    value.as_str().is_some_and(|id| id.strip_prefix("shape:").is_some_and(|rest| rest.len() == 32))
}

#[test]
fn a_hosts_steps_run_as_an_agents_do() {
    let mut doc = check_host_steps(&guide(), deck, step).unwrap();
    // Of the whole slide: the host's last shape is selected.
    doc.set_context(&serde_json::from_value(json!({ "part": { "slide": 1 } })).unwrap()).unwrap();
    let drawn = doc.execute("drawing.describe", json!({})).unwrap();
    let kinds: Vec<&str> = drawn["objects"].as_array().unwrap().iter().filter_map(|object| object["kind"].as_str()).collect();
    assert!(["textBox", "table", "chart"].iter().all(|kind| kinds.contains(kind)), "{kinds:?}");
}

/// What the answers name: shapes, a table, a slide, animations, a comment and its reply.
#[test]
fn a_hosts_answers_name_objects_as_an_agents_do() {
    let steps = json!([
        { "command": "slide.new", "as": "slide", "params": { "layout": "blank" } },
        { "command": "drawing.insert", "as": "first", "params": shape(40) },
        { "command": "drawing.insert", "as": "second", "params": shape(200) },
        { "command": "edit.duplicate", "params": { "ids": ["$first"] } },
        { "command": "drawing.format", "params": { "ids": ["$second"], "fill": { "color": { "rgb": "#1F6F54" } } } },
        { "command": "animation.add", "params": { "ids": ["$first"], "effect": "fade" } },
        { "command": "animation.get", "params": { "id": "$slide" } },
        { "command": "drawing.describe", "params": { "ids": ["$first", "$second"] } },
        { "command": "drawing.insert", "as": "table", "params": { "kind": "table", "frame": { "x": 40, "y": 150, "width": 288, "height": 90 },
            "table": { "cells": [["Region", "Sales"], ["East", "10"]] } } },
        { "command": "table.insertRowBelow", "params": { "id": "$table", "row": 1, "cells": [["West", "12"]] } },
        { "command": "comment.add", "as": "asked", "params": { "anchor": { "ids": ["$first"] }, "body": "This one?" } },
        { "command": "comment.reply", "params": { "id": "$asked", "body": "Yes." } },
    ]);
    check_host_steps(&steps, deck, step).unwrap();
}

/// The one form: what it refuses to an agent, it refuses to a host, in the same words, and nothing
/// changes.
#[test]
fn a_hosts_step_is_refused_what_an_agents_is() {
    let mut doc = deck();
    let host = Origin::system("sync");
    let number = doc.execute("shape.insert", json!({ "preset": "rect", "frame": shape(40)["frame"] })).unwrap()["id"].clone();
    assert!(number.is_u64(), "the editor's own form: {number}");
    let before = (doc.revision(), doc.editor_state());
    let calls = [
        ("drawing.format", json!({ "ids": [number], "fill": { "none": true } })),
        ("drawing.describe", json!({ "ids": [number], "onSlide": 1 })),
        ("table.deleteRow", json!({ "row": 0 })),
        ("animation.get", json!({ "id": 1 })),
    ];
    for (command, params) in calls {
        let agents = doc.execute_as(command, params.clone(), &Origin::agent("agent")).unwrap_err();
        let hosts = in_page(host.kind, true, || doc.execute_as(command, params.clone(), &host)).unwrap_err();
        assert_eq!(hosts, agents, "{command} {params}");
    }
    assert_eq!((doc.revision(), doc.editor_state()), before);
}

/// A host's own call in the page, and a command the tools do not list whoever calls it, are in the
/// editor's form: objects by their numbers.
#[test]
fn a_hosts_own_call_in_the_page_is_in_the_editors_form() {
    let mut doc = deck();
    let host = Origin::system("sync");
    let made = doc.execute("shape.insert", json!({ "preset": "rect", "frame": shape(40)["frame"] })).unwrap()["id"].clone();
    let first = doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap();
    let listed = first["shapes"].as_array().unwrap().iter().find(|shape| shape["id"] == made).unwrap()["toolId"].clone();
    let copy = |ids: Value| json!({ "ids": [ids] });
    let through = in_page(host.kind, true, || doc.execute_as("edit.duplicate", copy(listed), &host)).unwrap();
    assert!(is_shape_id(&through["ids"][0]), "{through}");
    let own = in_page(host.kind, false, || doc.execute_as("edit.duplicate", copy(made.clone()), &host)).unwrap();
    assert!(own["ids"][0].is_u64(), "{own}");
    let persons = doc.execute("edit.duplicate", copy(made)).unwrap();
    assert!(persons["ids"][0].is_u64(), "{persons}");
    let read = in_page(host.kind, true, || doc.execute_as("slide.inspect", json!({ "index": 0, "select": false }), &host)).unwrap();
    assert!(read["shapes"][0]["toolId"].is_string() && read["shapes"][0]["id"].is_u64(), "{read}");
}
