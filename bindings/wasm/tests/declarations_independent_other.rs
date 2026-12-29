//! The media read set is asserted independently of the file-change journal's SDK limits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::session::model::Exchange;
use kition_slide_kit::SlideDocument;
use serde_json::json;

#[test]
fn poster_holds_referenced_blob_for_explicit_and_discovered_targets() {
    let mut doc = SlideDocument::create("Poster.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
    let bytes = include_bytes!("../../../crates/media/media/tests/fixtures/clip-h264.mp4");
    doc.execute("video.insert", json!({"name": "clip.mp4", "data": kition_slide_engine::cmd::base64_encode(bytes)})).unwrap();
    doc.execute("slide.go", json!({"index": 1})).unwrap();
    let state = Exchange::new().kdm_state(&mut doc).unwrap().state_json().unwrap();
    let shape = state["objects"].as_object().unwrap().values().find(|object| object["$type"] == "Shape" && object["kind"] == "media").unwrap();
    let media = shape["media"].as_str().unwrap();
    let target = format!("shape:{}", shape["id"].as_str().unwrap());
    for params in [json!({"id": target, "time": 0}), json!({"time": 0})] {
        let under = doc.under("media.posterFrame", &params).unwrap().unwrap();
        assert!(
            under.premises.iter().any(|premise| premise.id == json!(media)
                && premise.fields.as_deref() == Some(&["blob".to_owned()])
                && premise.positions.as_ref().is_some_and(Vec::is_empty)),
            "missing referenced video bytes: {under:?}"
        );
        assert!(under.premises.iter().any(|premise| premise.id == json!(target)), "missing resolved media shape: {under:?}");
    }
}

/// A new slide shows the footers the deck shows, so it is made of what the deck says about them: a
/// change of that between the reading and the writing went unnoticed.
#[test]
fn a_new_slide_holds_the_footers_the_deck_shows() {
    let mut doc = SlideDocument::create("Footers.pptx", 960, 540).unwrap();
    doc.execute("slide.headerFooter", json!({"footer": true, "footerText": "Draft", "slideNumber": true})).unwrap();
    for (command, params) in [("slide.new", json!({"layout": "titleAndContent"})), ("slide.fromOutline", json!({"text": "One\n\tTwo"}))] {
        let under = doc.under(command, &params).unwrap().unwrap();
        let held = |field: &str| under.premises.iter().any(|premise| premise.fields.iter().flatten().any(|name| name == field));
        assert!(held("headerFooter"), "{command}: {under:?}");
    }
}

/// Title slides can be left without the footers: a new one is not made of its layout's footer places.
#[test]
fn a_new_title_slide_without_footers_holds_none_of_their_places() {
    let mut doc = SlideDocument::create("Title.pptx", 960, 540).unwrap();
    doc.execute("slide.headerFooter", json!({"footer": true, "footerText": "Draft", "hideOnTitle": true})).unwrap();
    let state = Exchange::new().kdm_state(&mut doc).unwrap().state_json().unwrap();
    let objects = state["objects"].as_object().unwrap();
    for (key, name, held) in [("title", "Title Slide", false), ("twoContent", "Two Content", true)] {
        let layout = objects.values().find(|object| object["$type"] == "Layout" && object["props"]["name"] == name).unwrap();
        let shapes = layout["shapes"].as_array().unwrap();
        let footer = shapes.iter().position(|id| objects[id.as_str().unwrap()]["placeholder"]["kind"] == "footer").unwrap();
        let layout = format!("layout:{}", layout["id"].as_str().unwrap());
        let under = doc.under("slide.new", &json!({"layout": key})).unwrap().unwrap();
        let fields = under.premises.iter().filter(|premise| premise.id == json!(layout)).flat_map(|premise| premise.fields.iter().flatten());
        let of_its_name: Vec<_> = fields.filter(|field| **field == format!("shapes.{footer}.name")).collect();
        assert_eq!(!of_its_name.is_empty(), held, "{key}: {under:?}");
    }
}

/// An empty place goes when the new layout has none for it, and one that shows a picture stays: a picture
/// put there between the reading and the writing went unnoticed.
#[test]
fn a_new_layout_holds_that_an_empty_place_is_empty() {
    let mut doc = SlideDocument::create("Columns.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({"layout": "twoContent", "title": "T"})).unwrap();
    let slide = doc.execute("slide.inspect", json!({"select": false})).unwrap();
    let shapes = slide["shapes"].as_array().unwrap();
    let under = doc.under("slide.layout", &json!({"layout": "titleAndContent"})).unwrap().unwrap();
    for (kind, held) in [("object", true), ("title", false)] {
        for shape in shapes.iter().filter(|shape| shape["placeholder"] == kind) {
            let premise = under.premises.iter().find(|premise| premise.id == shape["toolId"]).unwrap();
            let fields: Vec<_> = premise.fields.iter().flatten().collect();
            // One that goes is held whole.
            let of = |name: &str| fields.is_empty() || fields.iter().any(|field| *field == name);
            assert_eq!((of("fill"), of("kind")), (held, held), "{kind}: {premise:?}");
        }
    }
}

/// A text a layout has no place for stays where the slide's layout before has it: a move of that
/// placeholder between the reading and the writing went unnoticed.
#[test]
fn a_text_that_stays_holds_the_place_it_had() {
    let mut doc = SlideDocument::create("Columns.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({"layout": "twoContent", "title": "T"})).unwrap();
    let slide = doc.execute("slide.inspect", json!({"select": false})).unwrap();
    let columns: Vec<_> = slide["shapes"].as_array().unwrap().iter().filter(|shape| shape["placeholder"] == "object").collect();
    assert_eq!(columns.len(), 2);
    for (column, text) in columns.iter().zip(["Left", "Right"]) {
        // Typed, so that the placeholder keeps the frame it inherits.
        doc.execute("text.edit", json!({"id": column["id"]})).unwrap();
        doc.execute("text.insert", json!({"text": text})).unwrap();
        doc.execute("text.exit", json!({})).unwrap();
    }
    let state = Exchange::new().kdm_state(&mut doc).unwrap().state_json().unwrap();
    let objects = state["objects"].as_object().unwrap();
    let layout = objects.values().find(|object| object["$type"] == "Layout" && object["props"]["name"] == "Two Content").unwrap();
    let shapes = layout["shapes"].as_array().unwrap().iter().enumerate();
    let columns: Vec<_> = shapes.filter(|(_, id)| objects[id.as_str().unwrap()]["placeholder"]["kind"] == "object").map(|(at, _)| at).collect();
    let layout = format!("layout:{}", layout["id"].as_str().unwrap());
    let under = doc.under("slide.layout", &json!({"layout": "titleAndContent"})).unwrap().unwrap();
    let premise = under.premises.iter().find(|premise| premise.id == json!(layout)).unwrap();
    let held = |at: usize| premise.fields.iter().flatten().any(|name| *name == format!("shapes.{at}.frame"));
    assert!(held(columns[1]), "the right column's: {premise:?}");
    assert!(!held(columns[0]), "the left one has a place in the new layout: {premise:?}");
}
