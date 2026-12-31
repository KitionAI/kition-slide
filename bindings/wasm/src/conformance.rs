//! The KHP conformance fixtures (`conformance/`) and the check catalogue (`agent/checks.json`,
//! from [`crate::check::CATALOGUE`]): `basic.kslide` (no diagnostics), `edit.json` (steps that
//! change it), one `check-<code>.kslide` per catalogue code, `overflow.kslide` (text that overflows
//! its box, for the layout phase of KHP A40) and `expected/` previews of `basic`.
//! Each fixture starts from a new slide file made with the engine's own commands; the broken
//! references a file can hold but the commands never make (a picture whose bytes are gone or are
//! not a picture, effects too large to draw) are made by editing the document, as a file damaged
//! elsewhere would be.
//!
//! `KITION_WRITE_CONFORMANCE=1 cargo test -p kition-slide-kit conformance` writes them; without
//! the variable the test only checks that every fixture it would write reports its code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kition_kit::KitDocument;
use kition_slide_engine::cmd::base64_decode;
use kition_slide_model::SlideFile;
use serde_json::{Value, json};

use crate::SlideDocument;
use crate::check::{CATALOGUE, catalogue_json};

/// A 1 × 1 PNG, for the pictures the fixtures insert.
const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(slides: &mut SlideDocument, command: &str, params: Value) -> Value {
    slides.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn id(answer: &Value) -> u64 {
    answer["id"].as_u64().or_else(|| answer["ids"][0].as_u64()).unwrap_or_else(|| panic!("an id in {answer}"))
}

fn file_mut(slides: &mut SlideDocument) -> &mut SlideFile {
    Arc::make_mut(&mut slides.session.doc_mut().expect("open").doc)
}

/// The slide file every fixture starts from: one slide with a title text box and a rectangle,
/// in a font this machine has.
fn basic() -> SlideDocument {
    let mut slides = SlideDocument::create("Deck.kslide", 960, 540).expect("slides");
    run(&mut slides, "edit.selectAll", json!({}));
    run(&mut slides, "edit.delete", json!({}));
    let title =
        id(&run(&mut slides, "textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 600, "height": 80}, "text": "Quarterly review" })));
    let rect = id(&run(&mut slides, "shape.insert", json!({ "preset": "rect", "frame": {"x": 60, "y": 180, "width": 240, "height": 140} })));
    run(&mut slides, "format.fontName", json!({ "ids": [title, rect], "fontFamily": "Inter" }));
    slides
}

fn edit() -> Value {
    json!({ "steps": [{ "command": "drawing.insert", "params": { "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": {"x": 360, "y": 200, "width": 120, "height": 120} } }] })
}

fn picture(slides: &mut SlideDocument, alt: Option<&str>) -> u64 {
    let picture = id(&run(
        slides,
        "image.insert",
        json!({ "data": PNG_BASE64, "name": "chart.png", "frame": {"x": 400, "y": 60, "width": 160, "height": 120} }),
    ));
    if let Some(text) = alt {
        run(slides, "shape.altText", json!({ "ids": [picture], "altText": text }));
    }
    picture
}

fn fixture(code: &str) -> SlideDocument {
    let mut slides = basic();
    match code {
        "slide.missing-media" => {
            picture(&mut slides, Some("A red square"));
            file_mut(&mut slides).media.clear();
        }
        "slide.unreadable-picture" => {
            picture(&mut slides, Some("A red square"));
            for item in &mut file_mut(&mut slides).media {
                item.data = Arc::new(b"not a picture".to_vec());
            }
        }
        "slide.text-overflow" => {
            let text = "This sentence is far too long for the small box it was typed into, so it runs past the bottom edge of its box. ".repeat(6);
            let tiny = id(&run(&mut slides, "textBox.insert", json!({ "frame": {"x": 60, "y": 360, "width": 160, "height": 30}, "text": text })));
            run(&mut slides, "format.fontName", json!({ "ids": [tiny], "fontFamily": "Inter" }));
            run(&mut slides, "format.autofit", json!({ "ids": [tiny], "kind": "none" }));
            // A text box grows to fit what is typed into it; a file made elsewhere keeps the small box.
            let file = file_mut(&mut slides);
            let slide = Arc::make_mut(&mut file.slides[0]);
            for shape in &mut slide.shapes {
                if u64::from(shape.id.0) == tiny {
                    shape.xfrm = shape.xfrm.map(|xfrm| kition_slide_geom::Xfrm { height: 30.0, ..xfrm });
                }
            }
        }
        "slide.text-overlap" => {
            // A heading that wrapped to two lines runs into the line set under it.
            let heading = "Quarterly results across every region and product line this year";
            run(&mut slides, "textBox.insert", json!({ "frame": {"x": 60, "y": 330, "width": 420, "height": 40}, "text": heading }));
            run(
                &mut slides,
                "textBox.insert",
                json!({ "frame": {"x": 60, "y": 352, "width": 420, "height": 40}, "text": "Revenue grew in every market" }),
            );
        }
        "slide.effects-dropped" => {
            let halo = id(&run(&mut slides, "shape.insert", json!({ "preset": "rect", "frame": {"x": 500, "y": 300, "width": 120, "height": 80} })));
            let file = file_mut(&mut slides);
            let slide = Arc::make_mut(&mut file.slides[0]);
            for shape in &mut slide.shapes {
                if u64::from(shape.id.0) == halo {
                    shape.effects = Some(kition_slide_model::Effects {
                        glow: Some(kition_slide_model::style::Glow {
                            color: kition_slide_model::Color::from(kition_slide_color::Rgba::rgb(255, 0, 0)),
                            size: 1.0e6,
                        }),
                        ..Default::default()
                    });
                }
            }
        }
        "slide.font-substituted" => {
            let note =
                id(&run(&mut slides, "textBox.insert", json!({ "frame": {"x": 60, "y": 360, "width": 400, "height": 40}, "text": "Speaker note" })));
            run(&mut slides, "format.fontName", json!({ "ids": [note], "fontFamily": "Nowhere Sans Pro" }));
        }
        "slide.missing-glyph" => {
            let note = id(&run(
                &mut slides,
                "textBox.insert",
                json!({ "frame": {"x": 60, "y": 360, "width": 400, "height": 40}, "text": "Speaker \u{378}" }),
            ));
            run(&mut slides, "format.fontName", json!({ "ids": [note], "fontFamily": "Inter" }));
        }
        "slide.off-slide" => {
            run(&mut slides, "shape.insert", json!({ "preset": "rect", "frame": {"x": 2000, "y": 60, "width": 80, "height": 80} }));
        }
        "slide.text-off-slide" => {
            // A text box set near the right edge: its text runs past the slide's edge.
            run(
                &mut slides,
                "textBox.insert",
                json!({ "frame": {"x": 900, "y": 360, "width": 200, "height": 40}, "text": "Text off the right edge" }),
            );
        }
        "slide.partly-off-slide" => {
            run(&mut slides, "shape.insert", json!({ "preset": "ellipse", "frame": {"x": 850, "y": 400, "width": 300, "height": 300} }));
        }
        "slide.empty-placeholder" => {
            run(&mut slides, "slide.new", json!({}));
        }
        "slide.missing-alt-text" => {
            // A picture inserted without a description has no alt text.
            picture(&mut slides, None);
        }
        "slide.card-empty-fill" | "slide.card-centered-body" => {
            run(
                &mut slides,
                "drawing.insert",
                json!({"kind":"shape","fill":{"color": {"rgb": "#EEEEEE"}},"frame":{"x":48,"y":125,"width":360,"height":260},
                "text": {"paragraphs":[{"align":"center","runs":[{"text":"Review question","fontSize":22}]},{"align":"center","runs":[{"text":"Read the evidence.","fontSize":18}]}]}}),
            );
        }
        "slide.footer-position" => {
            run(&mut slides, "textBox.insert", json!({"frame":{"x": 400, "y": 490, "width": 60, "height": 26},"text":"01"}));
        }
        "slide.background-change" => {
            run(&mut slides, "slide.new", json!({"layout":"blank"}));
            run(&mut slides, "slide.background", json!({"color":{"rgb": "#14262E"}}));
        }
        "slide.repeated-layout" => {
            for _ in 0..3 {
                run(&mut slides, "slide.new", json!({"layout":"titleAndContent","title":"Findings","body":"Key result"}));
            }
        }
        "slide.body-underuse" => {
            run(&mut slides, "slide.new", json!({"layout":"blank"}));
            run(&mut slides, "textBox.insert", json!({"frame":{"x": 48, "y": 30, "width": 840, "height": 50},"text":"Comparison"}));
            for x in [48, 490] {
                run(&mut slides, "shape.insert", json!({"preset":"rect","frame":{"x": x, "y": 120, "width": 400, "height": 160}}));
            }
            run(&mut slides, "shape.insert", json!({"preset":"rect","frame":{"x": 48, "y": 480, "width": 864, "height": 2}}));
        }
        "slide.empty-space" => {
            run(&mut slides, "slide.new", json!({"layout":"blank"}));
            for y in [40, 100] {
                run(&mut slides, "textBox.insert", json!({"frame":{"x": 50, "y": y, "width": 600, "height": 50},"text":"Key result"}));
            }
        }
        "slide.small-text" | "slide.low-contrast" | "slide.overcrowded" => {
            run(
                &mut slides,
                "drawing.insert",
                json!({"kind":"textBox","frame":{"x":60,"y":340,"width":840,"height":120},
                "text": {"paragraphs":[{"runs":[{"text":if code == "slide.overcrowded" {"Detailed findings ".repeat(35)} else {"Source".into()},
                "fontSize":if code == "slide.small-text" {10} else {18},"color":{"rgb": if code == "slide.low-contrast" {"#FFFFFF"} else {"#112233"}}}]}]}}),
            );
        }
        other => panic!("no fixture for {other}"),
    }
    slides
}

fn render(slides: &mut SlideDocument, scale: f64) -> Vec<u8> {
    let answer = run(slides, "file.render", json!({ "target": { "slide": 1 }, "scale": scale }));
    base64_decode(answer["png"].as_str().expect("png")).expect("base64")
}

/// `bytes` (`slides` saved) with the slides' media packed beside the content (`assets/<sha256>`):
/// a fixture is opened by a process that holds no assets, and a picture's check needs its bytes.
fn packed(slides: &SlideDocument, bytes: Vec<u8>) -> Vec<u8> {
    let doc = &slides.session.doc().expect("open").doc;
    let media: Vec<&[u8]> = doc.media.iter().map(|item| item.data.as_slice()).collect();
    kdm_model::kslide::with_packed_media(&bytes, &media).expect("pack media")
}

fn codes(slides: &SlideDocument) -> Vec<String> {
    slides.check().into_iter().map(|diagnostic| diagnostic.code).collect()
}

#[test]
fn every_fixture_reports_its_code_and_basic_is_clean() {
    let write = std::env::var_os("KITION_WRITE_CONFORMANCE").is_some();
    let out = repo().join("conformance");
    let mut basic = basic();
    let reopened = SlideDocument::open("basic.kslide", &basic.save(None).expect("save")).expect("reopen");
    assert_eq!(codes(&reopened), Vec::<String>::new(), "basic.kslide is clean");
    if write {
        std::fs::create_dir_all(out.join("expected")).expect("conformance/expected");
        std::fs::create_dir_all(repo().join("agent")).expect("agent");
        std::fs::write(out.join("basic.kslide"), basic.save(None).expect("save")).expect("basic");
        std::fs::write(out.join("edit.json"), format!("{:#}\n", edit())).expect("edit.json");
        std::fs::write(out.join("expected/basic.png"), render(&mut basic, 1.0)).expect("expected preview");
        std::fs::write(out.join("expected/basic-scale-2.png"), render(&mut basic, 2.0)).expect("expected preview scale 2");
        let tolerance = json!({
            "maxChannelDelta": 2,
            "maxDifferentPixels": 2600,
            "note": "The engine's own renderer draws the preview; anti-aliased text edges may differ by a step between platforms, on at most 0.5% of the slide's pixels."
        });
        std::fs::write(out.join("expected/tolerance.json"), format!("{tolerance:#}\n")).expect("tolerance");
        std::fs::write(repo().join("agent/checks.json"), format!("{:#}\n", catalogue_json())).expect("checks.json");
    }
    // The layout kit's overflow fixture (KHP A40): text that overflows its box.
    let overflowing = fixture("slide.text-overflow");
    let bytes = packed(&overflowing, overflowing.save(None).expect("save"));
    assert!(codes(&SlideDocument::open("overflow.kslide", &bytes).expect("reopen")).iter().any(|code| code == "slide.text-overflow"));
    if write {
        std::fs::write(out.join("overflow.kslide"), &bytes).expect("overflow.kslide");
    }
    for entry in CATALOGUE {
        let slides = fixture(entry.code);
        let bytes = packed(&slides, slides.save(None).expect("save"));
        let reopened = SlideDocument::open("fixture.kslide", &bytes).expect("reopen");
        assert!(codes(&reopened).iter().any(|code| code == entry.code), "{}: {:?}", entry.code, codes(&reopened));
        if write {
            std::fs::write(out.join(format!("check-{}.kslide", entry.code.trim_start_matches("slide."))), bytes).expect("fixture");
        }
    }
}

/// The ids of slide `index`'s (from 0) shapes, in order.
fn shape_ids(slides: &mut SlideDocument, index: usize) -> Vec<u64> {
    run(slides, "slide.inspect", json!({ "index": index }))["shapes"].as_array().expect("shapes").iter().map(id).collect()
}

/// The deck of `slide.agent.context/two-slides-one-run`: a new deck's title slide, then two
/// "Title and Content" slides titled "Draft" (bodies "First points" and "More points"), the third
/// given the second's shape ids (261 and 262), as decks from other programs have them.
fn two_slides_one_run() -> Vec<u8> {
    let mut slides = SlideDocument::create("deck.kslide", 960, 540).expect("slides");
    for (slide, body) in [(2, "First points"), (3, "More points")] {
        run(&mut slides, "slide.new", json!({ "layout": "titleAndContent" }));
        let ids = shape_ids(&mut slides, slide - 1);
        run(&mut slides, "text.set", json!({ "id": ids[0], "text": "Draft", "onSlide": slide }));
        run(&mut slides, "text.set", json!({ "id": ids[1], "text": body, "onSlide": slide }));
    }
    assert_eq!(shape_ids(&mut slides, 1), [261, 262]);
    assert_eq!(shape_ids(&mut slides, 2), [264, 265]);
    let mut file = kition_slide_engine::cmd::file::open_slide_file("deck.kslide", &slides.save(None).expect("save")).expect("read back");
    let third = Arc::make_mut(&mut file.slides[2]);
    for (shape, number) in third.shapes.iter_mut().zip([261, 262]) {
        shape.id = kition_slide_model::ShapeId(number);
    }
    kition_slide_engine::cmd::file::save_bytes(&file, "kslide").expect("save")
}

/// The `.kslide` inputs of the `slide.agent.*` eval cases, each its own document: three copies of
/// `basic.kslide`, one of `check-text-overflow.kslide`, and the deck of
/// `slide.agent.context/two-slides-one-run`. `KITION_WRITE_CASE_INPUTS=1 cargo test -p
/// kition-slide-kit conformance` writes them; without the variable the test only checks that
/// each opens as the case describes it.
#[test]
fn eval_case_inputs_are_the_decks_their_cases_describe() {
    let write = std::env::var_os("KITION_WRITE_CASE_INPUTS").is_some();
    let decks = [
        ("slide.agent.act/next-steps/input/deck.kslide", basic().save(None).expect("save")),
        ("slide.agent.draft/closing-slide/input/deck.kslide", basic().save(None).expect("save")),
        ("slide.agent.observe/echo-title/input/deck.kslide", basic().save(None).expect("save")),
        ("slide.agent.recover/text-overflow/input/overflow.kslide", fixture("slide.text-overflow").save(None).expect("save")),
        ("slide.agent.context/two-slides-one-run/input/deck.kslide", two_slides_one_run()),
    ];
    for (path, bytes) in &decks {
        let mut opened = SlideDocument::open("deck.kslide", bytes).unwrap_or_else(|error| panic!("{path}: {error}"));
        if path.starts_with("slide.agent.context/") {
            for (index, body) in [(1, "First points"), (2, "More points")] {
                let shapes = run(&mut opened, "slide.inspect", json!({ "index": index }))["shapes"].clone();
                assert_eq!(shapes.as_array().expect("shapes").iter().map(id).collect::<Vec<_>>(), [261, 262], "{path}");
                assert_eq!((shapes[0]["text"].as_str(), shapes[1]["text"].as_str()), (Some("Draft"), Some(body)), "{path}");
            }
        } else if path.starts_with("slide.agent.recover/") {
            assert!(codes(&opened).iter().any(|code| code == "slide.text-overflow"), "{path}");
        } else {
            assert_eq!(codes(&opened), Vec::<String>::new(), "{path}");
        }
        if write {
            std::fs::write(repo().join("cases").join(path), bytes).expect("case input");
        }
    }
}
