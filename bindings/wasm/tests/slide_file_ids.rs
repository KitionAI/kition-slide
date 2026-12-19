//! A slide keeps the id its file gave it (`p:sldId/@id`) through open and save, also when a shape
//! of the file has the same number and the slide takes another id in the model (ids name one
//! thing each).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::io::Read;
use std::sync::Arc;

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use kition_slide_model::{Shape, ShapeId, SlideId, defaults};
use serde_json::json;

fn presentation(package: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut text = String::new();
    zip.by_name("ppt/presentation.xml").unwrap().read_to_string(&mut text).unwrap();
    text
}

/// The `p:sldId` ids of a package, in order.
fn slide_ids(package: &[u8]) -> Vec<u32> {
    let xml = presentation(package);
    xml.split("<p:sldId ").skip(1).filter_map(|rest| rest.split("id=\"").nth(1)?.split('"').next()?.parse().ok()).collect()
}

/// A presentation another program wrote: its first slide's file id, 400, is also the id of a shape
/// on that slide; its second slide's file id, 300, is no shape's.
fn package() -> Vec<u8> {
    let mut deck = defaults::new_slide_file(None);
    deck.slides.clear();
    let layout = defaults::layout_of_kind(&deck, kition_slide_model::LayoutType::Blank).unwrap_or_default();
    let mut first = defaults::new_slide(&mut deck, layout);
    first.id = SlideId(400);
    first.shapes.push(Shape {
        id: ShapeId(400),
        name: "Box".into(),
        xfrm: Some(kition_slide_geom::Xfrm::new(10.0, 10.0, 100.0, 50.0)),
        ..Default::default()
    });
    let mut second = defaults::new_slide(&mut deck, layout);
    second.id = SlideId(300);
    deck.slides = vec![Arc::new(first), Arc::new(second)];
    let bytes = kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap();
    assert_eq!(slide_ids(&bytes), vec![400, 300], "the input names its slides 400 and 300");
    bytes
}

#[test]
fn a_slide_keeps_its_file_id_that_a_shape_also_has_through_open_and_save() {
    let bytes = package();
    // Read: the slide takes another id in the model, as the shape has 400.
    let deck = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &bytes).unwrap();
    assert_ne!(deck.slides[0].id.0, 400, "a slide's id is no shape's");
    assert_eq!(deck.slides[1].id.0, 300);
    // Saved without a change, and saved after an edit through the KDM state: the file's ids stay.
    let untouched = SlideDocument::open("Deck.pptx", &bytes).unwrap().save(Some("Deck.pptx")).unwrap();
    assert_eq!(slide_ids(&untouched), vec![400, 300]);
    let mut doc = SlideDocument::open("Deck.pptx", &untouched).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    doc.version().unwrap();
    let edited = doc.save(Some("Deck.pptx")).unwrap();
    // The new slide goes after the current one, the first.
    let ids = slide_ids(&edited);
    assert_eq!((ids.len(), ids[0], ids[2]), (3, 400, 300), "{ids:?}");
    assert!(ids[1] != 400 && ids[1] != 300, "{ids:?}");
    // Opened again, it is still written with them.
    let again = slide_ids(&SlideDocument::open("Deck.pptx", &edited).unwrap().save(Some("Deck.pptx")).unwrap());
    assert_eq!(again, ids);
}

/// A copy of such a slide is written with an id of its own; the slide keeps the file's.
#[test]
fn a_duplicate_of_that_slide_takes_an_id_of_its_own() {
    let mut doc = SlideDocument::open("Deck.pptx", &package()).unwrap();
    doc.execute("slide.go", json!({ "index": 0 })).unwrap();
    doc.execute("slide.duplicate", json!({})).unwrap();
    let saved = doc.save(Some("Deck.pptx")).unwrap();
    let ids = slide_ids(&saved);
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert_eq!((ids[0], ids[2]), (400, 300), "{ids:?}");
    assert!(ids[1] != 400 && ids[1] != 300, "{ids:?}");
}
