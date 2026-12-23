//! `slide_check` against its catalogue (`agent/checks.json`, KHP A38): the catalogue file is the
//! check's own (`check::CATALOGUE`), errors first, one sentence each; every fixture in
//! `conformance/` reports its code and only catalogued codes; `basic.kslide` is clean; checking
//! never changes the slides; and every `fix` the check offers clears its own code. The fixtures
//! are written by the crate's `conformance` test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use kition_kit::KitDocument;
use kition_kit::diagnostics::{Severity, check_diagnostics};
use kition_slide_kit::SlideDocument;
use kition_slide_kit::check::{CATALOGUE, UNCATALOGUED, catalogue_json};
use serde_json::{Value, json};

fn repo() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn open(name: &str) -> SlideDocument {
    let bytes = std::fs::read(repo().join("conformance").join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
    SlideDocument::open(name, &bytes).unwrap()
}

fn fixture(code: &str) -> String {
    format!("check-{}.kslide", code.trim_start_matches("slide."))
}

#[test]
fn the_catalogue_file_is_the_checks_own() {
    let file: Value = serde_json::from_str(&std::fs::read_to_string(repo().join("agent/checks.json")).unwrap()).unwrap();
    assert_eq!(file, catalogue_json(), "regenerate with KITION_WRITE_CONFORMANCE=1 cargo test -p kition-slide-kit conformance");
    let mut previous = Severity::Error;
    for entry in CATALOGUE {
        assert!(kition_kit::diagnostics::valid_code(entry.code) && entry.code.starts_with("slide."), "{}", entry.code);
        assert!(entry.severity >= previous, "errors first: {}", entry.code);
        previous = entry.severity;
        assert!(entry.summary.ends_with('.') && !entry.summary.contains('\n'), "{}: one sentence", entry.code);
        assert!(!UNCATALOGUED.contains(&entry.code), "{}", entry.code);
    }
}

#[test]
fn every_fixture_reports_its_code_and_only_catalogued_codes() {
    let known: Vec<&str> = CATALOGUE.iter().map(|entry| entry.code).collect();
    for entry in CATALOGUE {
        let name = fixture(entry.code);
        let slides = open(&name);
        let found = slides.check();
        check_diagnostics(&found).unwrap();
        assert!(found.iter().any(|diagnostic| diagnostic.code == entry.code), "{name}: {found:?}");
        for diagnostic in &found {
            assert!(known.contains(&diagnostic.code.as_str()), "{name}: {} is not catalogued", diagnostic.code);
        }
    }
}

#[test]
fn basic_is_clean_and_checking_changes_nothing() {
    let slides = open("basic.kslide");
    let before = slides.inspect().unwrap();
    assert_eq!(slides.check(), Vec::new());
    assert_eq!(slides.inspect().unwrap(), before);
    assert!(!slides.dirty());
}

/// Every fix a fixture's diagnostics carry runs as an engine command and takes its code away.
#[test]
fn every_fix_clears_its_code() {
    for entry in CATALOGUE {
        let name = fixture(entry.code);
        let mut slides = open(&name);
        let fixes: Vec<_> =
            slides.check().into_iter().filter(|diagnostic| diagnostic.code == entry.code).filter_map(|diagnostic| diagnostic.fix).collect();
        if fixes.is_empty() {
            continue;
        }
        for fix in fixes {
            let params = fix.params.unwrap_or(Value::Object(serde_json::Map::new()));
            slides.execute(&fix.command, params).unwrap_or_else(|error| panic!("{name}: {}: {error}", fix.command));
        }
        let left: Vec<_> = slides.check().into_iter().filter(|diagnostic| diagnostic.code == entry.code).collect();
        assert!(left.is_empty(), "{name}: after its fixes: {left:?}");
    }
}

#[test]
fn check_composition() {
    use serde_json::json;
    let mut doc = SlideDocument::create("Check.pptx", 960, 540).unwrap();
    for _ in 0..3 {
        doc.execute("slide.new", json!({"layout":"blank"})).unwrap();
        for (y, text) in [(40, "Findings".into()), (100, "阅读".repeat(150))] {
            doc.execute(
                "drawing.insert",
                json!({"kind":"textBox","frame":{"x":50,"y":y,"width":800,"height":60},
                "text": {"paragraphs":[{"runs":[{"text":text,"fontSize":12,"color":{"rgb": "#EEEEEE"}}]}]}}),
            )
            .unwrap();
        }
    }
    let findings = doc.check();
    let second = doc.execute("file.inspect", serde_json::json!({})).unwrap()["slides"][1]["id"].as_str().map(str::to_owned);
    for code in ["small-text", "low-contrast", "empty-space", "overcrowded", "repeated-layout"] {
        let d = findings.iter().find(|d| d.code == format!("slide.{code}") && d.target.part == second).expect(code);
        assert!(!d.message.is_empty());
        if matches!(code, "small-text" | "low-contrast") {
            assert!(d.target.path.is_some());
        }
    }
    doc.execute("drawing.insert", json!({"kind":"chart","frame":{"x":300,"y":220,"width":500,"height":250}})).unwrap();
    assert!(doc.check().iter().all(|d| d.code != "slide.repeated-layout"));
}

/// A picture put on a slide without a description has none, and the check asks for one
/// (problems-1223): it was given its file's name, which says nothing of the picture and kept the
/// check quiet. One given a description is not reported.
#[test]
fn a_picture_inserted_without_a_description_is_asked_for_one() {
    const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";
    let dir = std::env::temp_dir().join(format!("slide-alt-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("IMG_2041.png");
    std::fs::write(&path, kition_slide_engine::cmd::base64_decode(RED).unwrap()).unwrap();
    let missing = |slides: &SlideDocument| slides.check().iter().filter(|diagnostic| diagnostic.code == "slide.missing-alt-text").count();
    let mut slides = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    slides.execute("slide.layout", json!({ "layout": "blank" })).unwrap();
    let frame = json!({ "x": 60, "y": 100, "width": 200, "height": 100 });
    let given = json!({ "path": path, "description": "A red square" });
    slides.execute("drawing.insert", json!({ "kind": "picture", "frame": frame, "picture": given })).unwrap();
    assert_eq!(missing(&slides), 0);
    slides.execute("drawing.insert", json!({ "kind": "picture", "frame": frame, "picture": { "path": path } })).unwrap();
    assert_eq!(missing(&slides), 1);
    slides.execute("image.insert", json!({ "name": "IMG_2041.png", "data": RED })).unwrap();
    assert_eq!(missing(&slides), 2);
    // So has a sound or a video, which the accessibility list asks for.
    let clip = kition_slide_engine::cmd::base64_encode(include_bytes!("../../../crates/media/media/tests/fixtures/clip-h264.mp4"));
    let clip = slides.execute("video.insert", json!({ "name": "MOV_0007.mp4", "data": clip })).unwrap()["id"].clone();
    let asked = slides.execute("accessibility.check", json!({})).unwrap();
    assert!(asked.as_array().unwrap().iter().any(|entry| entry["shape"] == clip), "{asked}");
    let _ = std::fs::remove_dir_all(dir);
}
