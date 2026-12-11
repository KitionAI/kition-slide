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
use kition_slide_engine::cmd::drawing::{FILL_MEMBERS, GRADIENT_MEMBERS, PARAGRAPH_MEMBERS, RUN_MEMBERS, STROKE_MEMBERS, TEXT_MEMBERS};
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

/// The members at the first level of a type's line as `slide_commands` states it (`{a?: …, b: …}`).
fn line_members(line: &str) -> BTreeSet<String> {
    let mut depth = 0usize;
    let mut found = BTreeSet::new();
    let mut word: Option<String> = None;
    for c in line.chars() {
        match c {
            '{' | '[' | '(' => {
                depth += 1;
                word = (depth == 1).then(String::new);
            }
            '}' | ']' | ')' => {
                depth = depth.saturating_sub(1);
                word = None;
            }
            ',' if depth == 1 => word = Some(String::new()),
            ' ' if word.as_ref().is_some_and(String::is_empty) => {}
            ':' | '?' if depth == 1 => {
                if let Some(name) = word.take().filter(|name| !name.is_empty()) {
                    found.insert(name);
                }
            }
            c if c.is_ascii_alphanumeric() => {
                if let Some(name) = word.as_mut() {
                    name.push(c);
                }
            }
            _ => word = None,
        }
    }
    found
}

/// A value for each member of a text object, a paragraph and a run that `drawing.text` takes, to
/// show it is taken.
fn text_sample(member: &str) -> Value {
    match member {
        "verticalAlign" => json!("center"),
        "insets" => json!({ "left": 6, "top": 3, "right": 6, "bottom": 3 }),
        "wrap" | "bold" | "italic" | "rightToLeft" => json!(true),
        "autofit" => json!({ "kind": "shrink" }),
        "warp" => json!({ "preset": "textArchUp" }),
        "textDirection" => json!("vertical"),
        "columns" => json!(2),
        "columnSpacing" | "indentLeft" | "indentRight" | "spacing" => json!(6),
        "align" => json!("center"),
        "alignLast" => json!("center"),
        "justifyBy" => json!("character"),
        "indentFirstLine" => json!(-6),
        "lineSpacing" => json!(1.2),
        "spaceBefore" | "spaceAfter" => json!({ "points": 6 }),
        "bullet" => json!({ "kind": "character", "character": "•" }),
        "bulletColor" | "color" | "highlight" => json!({ "rgb": "#1E3A8A" }),
        "bulletSize" => json!(0.8),
        "level" => json!(1),
        "fontFamily" => json!("Inter"),
        "fontFamilyEastAsian" => json!("Noto Sans SC"),
        "fontFamilyComplexScript" => json!("Noto Naskh Arabic"),
        "themeFont" | "themeFontEastAsian" | "themeFontComplexScript" => json!("minor"),
        "fontSize" => json!(20),
        "underline" => json!("single"),
        "strikethrough" => json!("single"),
        "baseline" => json!(0.3),
        "caps" => json!("small"),
        "stroke" => json!({ "width": 0.5 }),
        "effects" => json!({ "glow": { "color": { "rgb": "#FFD700" }, "size": 4 } }),
        "link" => json!({ "kind": "url", "url": "https://example.com" }),
        other => panic!("no sample for {other}"),
    }
}

/// A text object, its paragraphs and its runs are listed for the write commands with exactly the
/// members `drawing.text` and `drawing.insert` take (one way per thing, 2026-12-10), as a fill and a
/// stroke are: every member the lines of `office.TextBody`, `office.Paragraph` and `office.Run`
/// name is taken, and what the stored types hold besides (a text body's `rotation`, `upright`,
/// `horizontalCenter`, `rightToLeftColumns`, `listStyle`, `rawScene3d` and `rawText3d`, a
/// paragraph's `tabs`, a run's `kerningFrom`) is refused and not listed. A run takes the fonts of
/// every script that `slide_query` reads in the stored run. A paragraph's line spacing is stated
/// in its three forms where paragraphs are listed, and `{percent}` is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_text_object_paragraph_and_run_are_listed_in_the_members_the_commands_take() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("Deck.kslide"), SlideDocument::create("Deck.kslide", 960, 540).unwrap().save(None).unwrap()).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
    let mut lines = std::collections::HashMap::new();
    for id in ["drawing.text", "drawing.insert"] {
        let input = json!({ "path": "Deck.kslide", "query": id });
        let answer = match parts::call_as(&kits, workspace.path(), "slide_commands", &input, CallOptions::default(), "agent").await {
            Some(Ok(output)) => output.output,
            Some(Err(error)) => panic!("slide_commands {id}: {}", error.structured()),
            None => panic!("slide_commands is no tool"),
        };
        for ty in ["office.TextBody", "office.Paragraph", "office.Run"] {
            let line = answer["types"][ty]["is"].as_str().unwrap_or_else(|| panic!("{id} states {ty}: {}", answer["types"])).to_owned();
            lines.insert((id, ty), line);
        }
    }
    kits.shutdown().await;
    let text_members = names(TEXT_MEMBERS);
    let paragraph_members = names(PARAGRAPH_MEMBERS);
    let run_members = names(RUN_MEMBERS);
    for ((id, ty), line) in &lines {
        let want = match *ty {
            "office.TextBody" => &text_members,
            "office.Paragraph" => &paragraph_members,
            _ => &run_members,
        };
        assert_eq!(&line_members(line), want, "{id}: {ty} lists what the commands take: {line}");
    }
    let paragraph = &lines[&("drawing.text", "office.Paragraph")];
    assert!(
        paragraph.contains("lineSpacing?: office.Paragraph.Spacing: a number of lines (1.2; 1 is single) | {points: number (pt)} (exactly) | {atLeast: number (pt)} (at least)"),
        "the three forms where paragraphs are listed: {paragraph}"
    );
    assert!(lines[&("drawing.text", "office.TextBody")].contains("verticalAlign?: top|center|bottom,"), "{:?}", lines);

    // Every listed member is taken.
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let made = doc
        .execute("drawing.insert", json!({ "kind": "textBox", "frame": { "x": 40, "y": 40, "width": 300, "height": 120 }, "text": { "paragraphs": [{ "runs": [{ "text": "a" }] }] } }))
        .unwrap()["id"]
        .clone();
    for member in &text_members {
        let value = if member == "paragraphs" { json!([{ "runs": [{ "text": "b" }] }]) } else { text_sample(member) };
        doc.execute("drawing.text", json!({ "ids": [made], "text": { member.as_str(): value } })).unwrap_or_else(|e| panic!("text.{member}: {e}"));
    }
    for member in paragraph_members.iter().filter(|member| *member != "runs") {
        let paragraph = json!({ "runs": [{ "text": "c" }], member.as_str(): text_sample(member) });
        doc.execute("drawing.text", json!({ "ids": [made], "text": { "paragraphs": [paragraph] } }))
            .unwrap_or_else(|e| panic!("paragraph.{member}: {e}"));
    }
    for member in run_members.iter().filter(|member| *member != "text") {
        // A family and a theme font of one script are not given together.
        let run = json!({ "text": "d", member.as_str(): text_sample(member) });
        doc.execute("drawing.text", json!({ "ids": [made], "text": { "paragraphs": [{ "runs": [run] }] } }))
            .unwrap_or_else(|e| panic!("run.{member}: {e}"));
    }
    // A run's fonts of every script read back as written.
    let run = json!({ "text": "季度", "fontFamily": "Inter", "fontFamilyEastAsian": "Noto Sans SC", "themeFontComplexScript": "minorEastAsian" });
    doc.execute("drawing.text", json!({ "ids": [made], "text": { "paragraphs": [{ "runs": [run.clone()] }] } })).unwrap();
    let described = doc.execute("drawing.describe", json!({ "ids": [made] })).unwrap();
    let back = &described["objects"][0]["text"]["paragraphs"][0]["runs"][0];
    for member in ["fontFamily", "fontFamilyEastAsian", "themeFontComplexScript"] {
        assert_eq!(back[member], run[member], "{member}: {described}");
    }

    // What the stored types hold besides is refused, and none of it is listed.
    let refused = [
        ("office.TextBody", json!({ "rotation": 90 }), "rotation"),
        ("office.TextBody", json!({ "upright": true }), "upright"),
        ("office.TextBody", json!({ "horizontalCenter": true }), "horizontalCenter"),
        ("office.TextBody", json!({ "rightToLeftColumns": true }), "rightToLeftColumns"),
        ("office.TextBody", json!({ "listStyle": {} }), "listStyle"),
        ("office.TextBody", json!({ "rawScene3d": "x" }), "rawScene3d"),
        ("office.TextBody", json!({ "rawText3d": "x" }), "rawText3d"),
        ("office.Paragraph", json!({ "paragraphs": [{ "runs": [{ "text": "e" }], "tabs": [] }] }), "tabs"),
        ("office.Run", json!({ "paragraphs": [{ "runs": [{ "text": "e", "kerningFrom": 12 }] }] }), "kerningFrom"),
    ];
    for (ty, text, member) in refused {
        let error = doc.execute("drawing.text", json!({ "ids": [made], "text": text })).unwrap_err();
        assert!(error.contains(member), "{ty}.{member}: {error}");
        for ((id, listed_ty), line) in &lines {
            if *listed_ty == ty {
                assert!(!line_members(line).contains(member), "{id}: {ty} lists `{member}`, which is refused: {line}");
            }
        }
    }
    let error = doc
        .execute(
            "drawing.text",
            json!({ "ids": [made], "text": { "paragraphs": [{ "runs": [{ "text": "f" }], "lineSpacing": { "percent": 1.3 } }] } }),
        )
        .unwrap_err();
    assert!(error.contains("a number of lines (1.25; 1 is single)") && error.contains("atLeast"), "{error}");
}

/// `drawing.transform` states its one form for a frame where the command is listed, in its one-line
/// description: `{ids: [one id], frame}`, one call per object; a frame with several ids is
/// refused, and several objects move by `dx`/`dy` (one way per thing, 2026-12-10).
#[tokio::test(flavor = "multi_thread")]
async fn drawing_transform_states_one_id_for_a_frame_where_it_is_listed() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("Deck.kslide"), SlideDocument::create("Deck.kslide", 960, 540).unwrap().save(None).unwrap()).unwrap();
    let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
    for query in ["drawing.transform", "transform"] {
        let input = json!({ "path": "Deck.kslide", "query": query });
        let answer = match parts::call_as(&kits, workspace.path(), "slide_commands", &input, CallOptions::default(), "agent").await {
            Some(Ok(output)) => output.output,
            Some(Err(error)) => panic!("slide_commands {query}: {}", error.structured()),
            None => panic!("slide_commands is no tool"),
        };
        let listed = answer["commands"].as_array().unwrap().iter().find(|c| c["id"] == "drawing.transform").cloned();
        let listed = listed.unwrap_or_else(|| panic!("{query}: {answer}"));
        let description = listed["description"].as_str().unwrap_or_default();
        assert!(description.contains("{ids: [one id], frame}"), "{query}: {description}");
    }
    kits.shutdown().await;
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    let box_at = |doc: &mut SlideDocument, x: f64| {
        doc.execute(
            "drawing.insert",
            json!({ "kind": "shape", "geometry": { "preset": "rect" }, "frame": { "x": x, "y": 40, "width": 100, "height": 60 } }),
        )
        .unwrap()["id"]
            .clone()
    };
    let (a, b) = (box_at(&mut doc, 40.0), box_at(&mut doc, 200.0));
    let error = doc.execute("drawing.transform", json!({ "ids": [a, b], "frame": { "x": 0, "y": 0, "width": 50, "height": 50 } })).unwrap_err();
    assert!(error.contains("exactly one id") && error.contains("`dx`/`dy`"), "{error}");
    doc.execute("drawing.transform", json!({ "ids": [a, b], "dy": 10 })).unwrap();
}
