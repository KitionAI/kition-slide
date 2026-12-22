//! A check's target previews as the check gives it (task strict-1216): `slide_check` names a
//! finding's slide by its id (`target.part`, `agent.partIds`) and the object on it (`objectId`,
//! `path`), and the agent's preview (`file.render`, the kit's `agent.render`) draws what that target
//! names when it is handed over unchanged: the object (KHP A24), or the slide when it names no object
//! on it, `{part}` alone too. A target that names nothing drawable is refused, naming the member.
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
    render_at(doc, target, 0.25)
}

fn render_at(doc: &mut SlideDocument, target: Value, scale: f64) -> Result<Value, String> {
    doc.execute_as("file.render", json!({ "target": target, "scale": scale }), &Origin::agent("agent"))
}

/// Every conformance fixture with a finding: each target the check reports, rendered as it is, is
/// on the slide its `part` names; one that names an object draws that object and not the slide, the
/// same with the object alone, and one that names the slide itself, or `part` alone, draws the slide
/// (the same bytes as that slide's own id).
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
    let (mut rendered, mut objects) = (0, 0);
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
            let object = target.get("objectId").and_then(Value::as_str);
            if object.is_some_and(|object| object.starts_with("shape:")) {
                assert_ne!(drawn["png"], by_id["png"], "{name} {}: {target} draws the whole slide", diagnostic.code);
                objects += 1;
            } else {
                assert_eq!(drawn["png"], by_id["png"], "{name} {}: {target}", diagnostic.code);
            }
            assert_eq!(render(&mut doc, json!({ "part": part })).unwrap()["png"], by_id["png"], "{name}: {{part}} alone");
            if let Some(object) = object {
                assert_eq!(render(&mut doc, json!({ "objectId": object })).unwrap()["png"], drawn["png"], "{name}: {{objectId}} alone");
            }
            rendered += 1;
        }
    }
    assert!(rendered >= 10, "only {rendered} targets were rendered");
    assert!(objects >= 5, "only {objects} targets named an object");
}

/// The first finding of `code` in the fixture `name`, as `file.render` draws it at scale 1, with the
/// frame of its object.
fn finding(name: &str, code: &str) -> (image::RgbaImage, [f64; 4], image::RgbaImage) {
    let mut doc = open(name);
    let found = doc.check().into_iter().find(|diagnostic| diagnostic.code == code).unwrap_or_else(|| panic!("{name} has no {code}"));
    let target = serde_json::to_value(&found.target).unwrap();
    let mut picture = |target: Value| {
        let answer = render_at(&mut doc, target, 1.0).unwrap();
        let picture = image::load_from_memory(&base64(answer["png"].as_str().unwrap())).unwrap().to_rgba8();
        assert_eq!(answer["pixelWidth"], picture.width(), "{name}");
        assert_eq!(answer["pixelHeight"], picture.height(), "{name}");
        picture
    };
    let (object, slide) = (picture(target.clone()), picture(json!({ "part": target["part"] })));
    let described = doc.execute_as("drawing.describe", json!({ "ids": [target["objectId"]] }), &Origin::agent("agent")).unwrap();
    let frame = &described["objects"][0]["frame"];
    (object, ["x", "y", "width", "height"].map(|side| frame[side].as_f64().unwrap_or_else(|| panic!("{described}"))), slide)
}

fn base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    for group in text.trim_end_matches('=').as_bytes().chunks(4) {
        let bits = group.iter().fold(0u32, |bits, byte| (bits << 6) | ALPHABET.iter().position(|c| c == byte).unwrap() as u32);
        let bits = bits << (6 * (4 - group.len()));
        out.extend_from_slice(&bits.to_be_bytes()[1..group.len()]);
    }
    out
}

/// KHP A24, A39: an object's target draws the part of the slide it covers, as the person sees it
/// there (its text on the slide's own ground), with 8 points around it.
#[test]
fn an_objects_target_draws_its_part_of_the_slide() {
    let (object, [x, y, width, height], slide) = finding("check-low-contrast.kslide", "slide.low-contrast");
    assert_eq!((f64::from(object.width()), f64::from(object.height())), (width + 16.0, height + 16.0));
    let part = image::imageops::crop_imm(&slide, x as u32 - 8, y as u32 - 8, object.width(), object.height()).to_image();
    let furthest = object.pixels().zip(part.pixels()).flat_map(|(a, b)| a.0.into_iter().zip(b.0).map(|(a, b)| a.abs_diff(b))).max();
    assert!(furthest <= Some(2), "a channel differs by {furthest:?} from the slide's own picture");
}

/// What a check reports is in the picture of its target: the text that runs past its box, and an
/// object no slide's picture shows because it lies outside the slide.
#[test]
fn an_objects_target_shows_what_the_check_reports() {
    let (object, [_, _, _, height], _) = finding("check-text-overflow.kslide", "slide.text-overflow");
    assert!(f64::from(object.height()) > height + 16.0 + 1.0, "the text past a box {height} high is cut off a picture {} high", object.height());

    let (object, [_, _, width, height], _) = finding("check-off-slide.kslide", "slide.off-slide");
    assert_eq!((f64::from(object.width()), f64::from(object.height())), (width + 16.0, height + 16.0));
    let beside = object.get_pixel(0, 0);
    assert!(object.pixels().any(|pixel| pixel != beside), "the object outside the slide is not drawn");
}

/// `maxSize` caps the object's own picture, and a picture of an object is never over the largest
/// side a render has.
#[test]
fn an_objects_picture_keeps_to_max_size() {
    let mut doc = open("check-low-contrast.kslide");
    let target =
        doc.check().into_iter().map(|found| serde_json::to_value(&found.target).unwrap()).find(|target| target["objectId"].is_string()).unwrap();
    let small = doc.execute_as("file.render", json!({ "target": target, "maxSize": 64 }), &Origin::agent("agent")).unwrap();
    assert_eq!(small["pixelWidth"].as_u64().unwrap().max(small["pixelHeight"].as_u64().unwrap()), 64, "{small}");
    let large = render_at(&mut doc, target, 16.0).unwrap();
    assert!(large["pixelWidth"].as_u64().unwrap() <= 8192, "{}", large["pixelWidth"]);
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
