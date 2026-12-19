//! `kition-slide` refuses an agent's call whose params do not match the command's schema (KHP A5,
//! A18) before the engine runs it, and leaves the file as it was: `shape.insert` once took any
//! `preset` and `rect` and drew a default rectangle.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_headless::{Headless, HostFolder, KitInfo};
use kition_kit::KitDocument;
use kition_kit_server::protocol::Origin;
use kition_kit_server::{ErrorReason, KitBackend, OpenRequest};
use kition_slide_kit::SlideDocument;
use serde_json::{Map, Value, json};

fn params(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[test]
fn ill_typed_params_are_refused_and_change_nothing() {
    let root = std::env::temp_dir().join(format!("kition-slide-params-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::write(root.join("Deck.kslide"), SlideDocument::create("Deck.kslide", 960, 540).unwrap().save(None).unwrap()).unwrap();

    let mut kit = Headless::<SlideDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_slide_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file("Deck.kslide").unwrap(), read_only: false, create: None }).unwrap().id;
    let before = kit.describe(&id).unwrap().state;
    for bad in [
        json!({ "kind": "shape", "geometry": { "preset": { "khp-check": "not a valid value" } }, "frame": {"x": 10, "y": 10, "width": 50, "height": 50} }),
        json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": "10" } }),
    ] {
        let error = kit.execute(&id, "drawing.insert", params(bad.clone()), Origin::Agent).unwrap_err();
        assert_eq!(error.code, ErrorReason::InvalidParams.code(), "{bad}: {}", error.message);
    }
    assert_eq!(kit.describe(&id).unwrap().state, before, "nothing ran");
    kit.execute(
        &id,
        "drawing.insert",
        params(json!({ "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": {"x": 360, "y": 200, "width": 120, "height": 120} })),
        Origin::Agent,
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(root);
}

/// A command that cannot run says why by a typed reason (`kition_kit::failure`),
/// not by wording the host would have to read: a picture command with no picture
/// selected is `command_disabled`, and the message the agent reads carries no reason marker.
#[test]
fn a_command_that_cannot_run_says_why_by_a_typed_reason() {
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let message = doc.execute("image.reset", json!({})).unwrap_err();
    assert_eq!(
        kition_kit::failure::parse_failure(&message).map(|(_, reason)| reason),
        Some(kition_kit::failure::CommandFailure::Disabled),
        "{message}"
    );

    let root = std::env::temp_dir().join(format!("kition-slide-failure-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::write(root.join("Deck.kslide"), doc.save(None).unwrap()).unwrap();
    let mut kit = Headless::<SlideDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_slide_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file("Deck.kslide").unwrap(), read_only: false, create: None }).unwrap().id;
    let error = kit.execute(&id, "image.reset", params(json!({})), Origin::Agent).unwrap_err();
    assert_eq!(error.code, ErrorReason::CommandDisabled.code(), "{}", error.message);
    assert!(!error.message.contains(kition_kit::failure::FAILURE_SEPARATOR), "{:?}", error.message);
    let _ = std::fs::remove_dir_all(root);
}

/// Case `regressions/issue-part-named-by-params`: `onSlide` and the shape and slide tool ids name
/// the slide a step acts on, and the kit says so (`"x-khp-part"`), so in the file's open editor a
/// step that names its slide either way is not refused for a change of the person's editor state.
#[test]
fn on_slide_and_tool_ids_are_declared_to_name_the_slide() {
    let root = std::env::temp_dir().join(format!("kition-slide-part-params-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::write(root.join("Deck.kslide"), SlideDocument::create("Deck.kslide", 960, 540).unwrap().save(None).unwrap()).unwrap();
    let mut kit = Headless::<SlideDocument>::with_kdm_state_port(
        KitInfo::from_manifest(include_str!("../../../kit.json"), &[], kition_slide_kit::EDITOR_STATE).unwrap(),
    );
    let folder = HostFolder::new(&root).unwrap();
    kit.set_host(folder.host());
    let id = kit.open(OpenRequest { file: &folder.file("Deck.kslide").unwrap(), read_only: false, create: None }).unwrap().id;
    let commands = kit.commands(Some(&id)).unwrap();
    let schema = |command: &str| commands.iter().find(|listed| listed.id == command).unwrap_or_else(|| panic!("{command}")).params.clone();
    for command in ["format.color", "format.fontSize", "format.bold", "shape.fill", "text.set", "shape.delete"] {
        let params = schema(command);
        assert_eq!(params["properties"]["onSlide"]["x-khp-part"], "value", "{command}: {params}");
        assert_eq!(params["properties"]["onSlide"]["x-khp-role"], "place", "{command}: onSlide stays a place");
        let target = params.get("properties").and_then(|properties| properties.get("ids").or_else(|| properties.get("id"))).unwrap();
        assert_eq!(target["x-khp-part"], "ids", "{command}: {params}");
    }
    assert_eq!(schema("slide.delete")["properties"]["ids"]["x-khp-part"], "ids", "slide tool ids name their slide");
    let comment = schema("comment.reply");
    assert!(
        comment["properties"].as_object().unwrap().values().all(|property| property.get("x-khp-part").is_none()),
        "a thread id names no slide: {comment}"
    );
    let _ = std::fs::remove_dir_all(root);
}
