//! A command with a parameter schema refuses a key the schema does not name, and says which
//! (platform rule E7a, kit requirement AX15): an agent that misspells a parameter is told instead
//! of the command running without it.
#![allow(clippy::unwrap_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;

fn doc() -> SlideDocument {
    SlideDocument::create("Deck.kslide", 960, 540).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn every_command_refuses_an_unknown_parameter() {
    if let Err(problems) = kition_kit::testing::check_unknown_params(doc, &[]) {
        panic!("{} problems:\n{}", problems.len(), problems.join("\n"));
    }
}

/// With `KITION_COMMANDS_DUMP` set to a file, writes the catalogue there: what callers are checked
/// against when auditing the keys commands take.
#[test]
fn dump_commands() {
    if let Ok(path) = std::env::var("KITION_COMMANDS_DUMP") {
        std::fs::write(path, serde_json::to_string(&doc().commands()).unwrap()).unwrap();
    }
}

#[test]
fn keys_commands_read_are_in_their_schemas() {
    // Keys the commands read (crates/engine/engine/src/cmd), so a call with them is not refused.
    let read: &[(&str, &[&str])] = &[
        ("edit.cut", &["ids", "id"]),
        ("edit.delete", &["id"]),
        ("edit.select", &["id"]),
        ("shape.delete", &["id"]),
        ("media.gifPlay", &["ids"]),
        ("format.paragraph", &["lineSpacing"]),
        ("slide.background", &["pattern"]),
        ("slide.size", &["width", "height"]),
        ("show.setup", &["range"]),
        ("shape.insert", &["adjust"]),
        ("table.insert", &["data"]),
        ("chart.insert", &["title"]),
        ("animation.set", &["start", "duration", "delay"]),
        ("file.saveAs", &["format"]),
        // drawing.* hand their parameters to kition-office-core's DrawingOp::parse.
        ("drawing.insert", &["placement", "warp"]),
        ("drawing.format", &["effects"]),
        ("drawing.chart", &["axes", "labels", "grouping"]),
        ("drawing.erase", &["path", "x", "y", "radius"]),
    ];
    let commands = doc().commands();
    let mut missing = Vec::new();
    for (id, keys) in read {
        let schema = commands.iter().find(|command| command.id == *id).and_then(|command| command.schema.clone()).unwrap();
        missing.extend(keys.iter().filter(|key| schema.get(**key).is_none()).map(|key| format!("{id} {key}")));
    }
    assert!(missing.is_empty(), "keys the commands read that their schemas do not name: {missing:?}");
}

/// regressions/issue-erased-ink-layer: the eraser at a point is a call the schema takes: `x` stood
/// in the words about `path`, so a call that gave it was refused, and `y` was listed alone.
#[test]
fn the_eraser_takes_a_point_as_it_says() {
    let mut doc = doc();
    let strokes = serde_json::json!({ "strokes": [{ "points": [[100, 100], [200, 100]] }] });
    doc.execute("drawing.ink", strokes).unwrap();
    let schema = doc.commands().into_iter().find(|command| command.id == "drawing.erase").and_then(|command| command.schema).unwrap();
    for key in ["path", "x", "y", "radius"] {
        assert!(schema.get(key).is_some_and(|param| param.get("required").is_none()), "{key}: {schema:?}");
    }
    assert_eq!(doc.execute("drawing.erase", serde_json::json!({ "x": 150, "y": 103, "radius": 5 })).unwrap()["erased"], 1);
}
