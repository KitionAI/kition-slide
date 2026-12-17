//! A check's target previews as the check gives it (task strict-1216): `slide_check` names a
//! finding's slide by its id (`target.part`, `agent.partIds`) and the object on it (`objectId`,
//! `path`), and the agent's preview (`file.render`, the kit's `agent.render`) draws the slide that
//! target names when it is handed over unchanged, `{part}` alone too. A target that names nothing
//! drawable is refused, naming the member.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use kition_kit::KitDocument;
use kition_slide_engine::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn open(name: &str) -> SlideDocument {
    let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance")).join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    SlideDocument::open(name, &bytes).unwrap()
}

fn render(doc: &mut SlideDocument, target: Value) -> Result<Value, String> {
    doc.execute_as("file.render", json!({ "target": target, "scale": 0.25 }), &Origin::agent("agent"))
}

/// Every conformance fixture with a finding: each target the check reports, rendered as it is,
/// draws the slide its `part` names (the same bytes as that slide's own id), and one with only an
/// object draws the slide the object is on.
#[test]
fn a_checks_target_draws_the_slide_it_names() {
    let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance"));
    let mut fixtures: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("check-") && name.ends_with(".kslide"))
        .collect();
    fixtures.sort();
    assert!(fixtures.len() >= 10, "{fixtures:?}");
    let mut rendered = 0;
    for name in fixtures {
        let mut doc = open(&name);
        for diagnostic in doc.check() {
            let target = serde_json::to_value(&diagnostic.target).unwrap();
            if target.as_object().is_none_or(serde_json::Map::is_empty) {
                continue;
            }
            let drawn = render(&mut doc, target.clone()).unwrap_or_else(|error| panic!("{name} {}: {target}: {error}", diagnostic.code));
            let part = target["part"].as_str().unwrap_or_else(|| panic!("{name} {}: a slide's finding names its part: {target}", diagnostic.code));
            let by_id = render(&mut doc, json!({ "id": part })).unwrap();
            assert_eq!(drawn["slideId"], by_id["slideId"], "{name} {}: {target}", diagnostic.code);
            assert_eq!(drawn["png"], by_id["png"], "{name} {}: {target}", diagnostic.code);
            // The part alone, and the object alone, name the same slide.
            assert_eq!(render(&mut doc, json!({ "part": part })).unwrap()["png"], by_id["png"], "{name}: {{part}} alone");
            if let Some(object) = target.get("objectId") {
                assert_eq!(render(&mut doc, json!({ "objectId": object })).unwrap()["png"], by_id["png"], "{name}: {{objectId}} alone");
            }
            rendered += 1;
        }
    }
    assert!(rendered >= 10, "only {rendered} targets were rendered");
}

/// A target that names nothing drawable, or two different slides, is refused with the member it
/// got wrong; a check's target and the render's own `id` are not mixed.
#[test]
fn a_target_that_names_nothing_drawable_is_refused() {
    let mut doc = open("check-background-change.kslide");
    let file = kition_slide_engine::cmd::file::open_slide_file("Deck.kslide", &doc.save(None).unwrap()).unwrap();
    let slides: Vec<String> = file.slides.iter().map(|slide| kition_slide_engine::cmd::inspect::slide_tool_id(slide.id)).collect();
    assert!(slides.len() >= 2, "{slides:?}");
    let shape_on_second = doc
        .check()
        .into_iter()
        .find_map(|diagnostic| {
            let target = serde_json::to_value(&diagnostic.target).ok()?;
            (target["part"].as_str() == Some(slides[1].as_str())).then(|| target["objectId"].as_str().map(str::to_owned)).flatten()
        })
        .unwrap_or_else(|| format!("{}.background", slides[1]));
    let shape_on_second = shape_on_second.split('.').next().unwrap().to_owned();
    for (target, member) in [
        (json!({ "part": "slide:999999" }), "`target.part`"),
        (json!({ "part": 3 }), "`target.part`"),
        (json!({ "objectId": "shape:00000000000000000000000000000000" }), "`target.objectId`"),
        (json!({ "path": "shape:00000000000000000000000000000000.frame" }), "`target.path`"),
        (json!({ "part": slides[0], "objectId": shape_on_second }), "`target.objectId`"),
        (json!({ "objectId": slides[0], "path": format!("{}.background", slides[1]) }), "`target.path`"),
        (json!({ "id": slides[0], "part": slides[0] }), "twice"),
        (json!({ "slide": 1, "path": format!("{}.background", slides[0]) }), "twice"),
        (json!({ "page": 1 }), "`target.page`"),
    ] {
        let error = render(&mut doc, target.clone()).expect_err(&target.to_string());
        assert!(error.contains(member), "{target}: {error}");
    }
}

/// The render command declares the members of a check's target, so a host's gate lets them
/// through: `part`, `objectId` and `path` beside its own `id`, `slide` and `slideId`.
#[test]
fn the_render_command_declares_a_checks_target() {
    let doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    for commands in [doc.commands(), doc.agent_commands()] {
        let render = commands.into_iter().find(|command| command.id == "file.render").unwrap();
        let schema = render.schema.unwrap();
        let view = &schema["target"];
        assert_eq!(view["additionalProperties"], false, "{schema}");
        for member in ["part", "objectId", "path"] {
            assert_eq!(view["properties"][member]["type"], "string", "{member}: {schema}");
        }
        kition_kit::schema::validate(&schema).unwrap();
    }
}
