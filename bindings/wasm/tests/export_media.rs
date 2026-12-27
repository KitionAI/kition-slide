//! A deck names its pictures; their bytes come from the host's store, a moment later or never. A
//! copy, an export or a printout made without one it shows would lack it for good, so none is made;
//! the document's own file is always written.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::tools::{KitTools, PointerAction, PointerButton, ToolMods, ToolPointer};
use kition_slide_kit::SlideDocument;
use serde_json::json;

/// One-pixel PNGs, one for each test: a picture any session of the process holds is not missing.
const BLUE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGOwmngEAAKYAZCDCPrdAAAAAElFTkSuQmCC";
const BROWN: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGOoDtIDAAJHAPwaznIYAAAAAElFTkSuQmCC";
const GREEN: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mPgWhAFAAG8AQVrkNgOAAAAAElFTkSuQmCC";
const PURPLE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mOoEFkAAAI0AS3//0sBAAAAAElFTkSuQmCC";
const OLIVE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mNoauICAAKYAQ8QEJqgAAAAAElFTkSuQmCC";
const TEAL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mNgbWoCAAGZAQp56aRiAAAAAElFTkSuQmCC";
const RUST: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM46asIAAMaATgTs5QLAAAAAElFTkSuQmCC";
const AQUA: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgOb4VAAJrAYlhNkUCAAAAAElFTkSuQmCC";
const ROSE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4YVMBAANMAX2NdMgPAAAAAElFTkSuQmCC";

/// A deck that names a picture, opened where the picture's bytes are not, its reference and bytes.
fn without_its_picture(picture: &str) -> (SlideDocument, String, Vec<u8>) {
    let mut made = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    made.execute("image.insert", json!({ "name": "dot.png", "data": picture })).unwrap();
    let kslide = made.save(Some("Deck.kslide")).unwrap();
    drop(made);
    let bytes = kition_slide_engine::cmd::base64_decode(picture).unwrap();
    let deck = SlideDocument::open("Deck.kslide", &kslide).unwrap();
    let wanted = deck.wanted_assets();
    assert_eq!(wanted.len(), 1);
    (deck, wanted[0].clone(), bytes)
}

#[test]
fn an_export_without_a_pictures_bytes_is_refused_and_says_how_many() {
    let (mut deck, reference, bytes) = without_its_picture(BLUE);
    let refused = |error: String| assert!(error.contains("missing-media: 1 picture"), "{error}");
    refused(deck.save(Some("Deck.pptx")).unwrap_err().to_string());
    for format in ["pdf", "png", "jpg"] {
        refused(deck.execute("file.export", json!({ "format": format })).unwrap_err().to_string());
    }
    refused(deck.execute("file.print", json!({})).unwrap_err().to_string());
    // The text of the deck needs no picture.
    deck.execute("file.export", json!({ "format": "txt" })).unwrap();

    assert!(deck.add_asset(&reference, &bytes).unwrap());
    deck.save(Some("Deck.pptx")).unwrap();
    for format in ["pdf", "png", "jpg"] {
        deck.execute("file.export", json!({ "format": format })).unwrap();
    }
    deck.execute("file.print", json!({})).unwrap();
}

/// A PowerPoint file holds its pictures: none is made while one is not here.
#[test]
fn a_powerpoint_file_without_a_pictures_bytes_is_refused() {
    let (mut deck, reference, bytes) = without_its_picture(ROSE);
    let refused = deck.execute("file.export", json!({ "format": "pptx" })).unwrap_err().to_string();
    assert!(refused.contains("missing-media: 1 picture"), "{refused}");
    assert!(deck.add_asset(&reference, &bytes).unwrap());
    let answer = deck.execute("file.export", json!({ "format": "pptx" })).unwrap();
    let file = kition_slide_engine::cmd::base64_decode(answer["data"].as_str().unwrap()).unwrap();
    assert_eq!(SlideDocument::open("Deck.pptx", &file).unwrap().lacking_assets(), Vec::<String>::new());
}

/// A copy as a .kslide names the picture as the deck does, whether its bytes are here or not.
#[test]
fn a_kslide_copy_names_the_picture_that_is_not_here() {
    let (mut deck, reference, _) = without_its_picture(BROWN);
    for (what, copy) in [
        ("saved", deck.save(Some("Copy.kslide")).unwrap()),
        ("file.saveCopy", {
            let answer = deck.execute("file.saveCopy", json!({})).unwrap();
            let data = answer["data"].as_str().unwrap_or_else(|| panic!("{answer}")).to_owned();
            kition_slide_engine::cmd::base64_decode(&data).unwrap()
        }),
    ] {
        let again = SlideDocument::open("Copy.kslide", &copy).unwrap();
        assert_eq!(again.wanted_assets(), vec![reference.clone()], "{what}");
    }
}

/// A picture on another slide than those written, or on none any more, holds nothing back.
#[test]
fn only_the_pictures_of_the_slides_written_hold_an_export_back() {
    let (mut deck, _, _) = without_its_picture(GREEN);
    deck.execute("slide.new", json!({})).unwrap();
    for format in ["pdf", "png"] {
        deck.execute("file.export", json!({ "format": format, "pages": "2" })).unwrap();
        let refused = deck.execute("file.export", json!({ "format": format, "pages": "1-2" })).unwrap_err().to_string();
        assert!(refused.contains("missing-media: 1 picture"), "{refused}");
    }
    deck.execute("file.print", json!({ "pages": "2" })).unwrap();
    assert!(deck.execute("file.print", json!({})).is_err());

    // The slide with it deleted, the picture stays with the document for Undo alone.
    deck.execute("slide.go", json!({ "index": 0 })).unwrap();
    deck.execute("slide.delete", json!({})).unwrap();
    assert_eq!(deck.lacking_assets(), Vec::<String>::new());
    deck.save(Some("Deck.pptx")).unwrap();
    deck.execute("file.export", json!({ "format": "pdf" })).unwrap();
    deck.execute("file.print", json!({})).unwrap();

    deck.execute("edit.undo", json!({})).unwrap();
    assert!(deck.save(Some("Deck.pptx")).is_err(), "it is on a slide again");
}

/// A document whose own file is a .pptx is saved with a blank for a picture nobody has; a copy of
/// it is refused.
#[test]
fn the_documents_own_file_is_saved_without_a_picture_nobody_has() {
    let (mut named, reference, bytes) = without_its_picture(PURPLE);
    let mut deck = SlideDocument::open_with_kdm_state("Deck.pptx", &[], &named.snapshot().unwrap(), &[]).unwrap();
    assert_eq!(deck.lacking_assets(), vec![reference.clone()]);
    let own = deck.save(Some("Deck.pptx")).unwrap();
    assert!(SlideDocument::open("Deck.pptx", &own).is_ok());
    for copy in ["Copy.pptx", "Copy.potx"] {
        let refused = deck.copy_as(copy).unwrap_err();
        assert!(refused.contains("missing-media: 1 picture"), "{refused}");
    }

    assert!(deck.add_asset(&reference, &bytes).unwrap());
    assert_eq!(deck.lacking_assets(), Vec::<String>::new());
    deck.copy_as("Copy.pptx").unwrap();
    assert_ne!(deck.save(Some("Deck.pptx")).unwrap(), own, "the next save holds it");
}

/// A .pptx changed outside Kition wins over the state kept with it: a picture that state still
/// named and the file has no more is not waited for, and holds nothing back.
#[test]
fn a_picture_the_reopened_file_has_no_more_is_not_missed() {
    let (mut named, _, _) = without_its_picture(OLIVE);
    let file = SlideDocument::create("Deck.pptx", 960, 540).unwrap().save(Some("Deck.pptx")).unwrap();
    let mut deck = SlideDocument::open_with_kdm_state("Deck.pptx", &file, &named.snapshot().unwrap(), &[]).unwrap();
    assert_eq!(deck.wanted_assets(), Vec::<String>::new());
    deck.copy_as("Copy.pptx").unwrap();
    deck.execute("file.export", json!({ "format": "pdf" })).unwrap();
}

/// A .kslide written while a shape is dragged holds the drag so far, and names the picture that is
/// not here as before.
#[test]
fn a_kslide_saved_during_a_drag_names_the_picture_that_is_not_here() {
    let (mut deck, reference, _) = without_its_picture(TEAL);
    let shape = deck.execute("shape.insert", json!({ "preset": "rect", "frame": { "x": 100, "y": 300, "width": 200, "height": 100 } })).unwrap();
    let before = deck.save(Some("Deck.kslide")).unwrap();
    // The canvas shows the first slide from (40, 40).
    let pointer =
        |action, x, y| ToolPointer { action, x, y, mods: ToolMods::default(), pressure: 1.0, zoom: 1.0, button: PointerButton::default(), clicks: 1 };
    deck.pointer(&pointer(PointerAction::Down, 240.0, 390.0)).unwrap();
    deck.pointer(&pointer(PointerAction::Drag, 340.0, 420.0)).unwrap();
    let during = deck.save(Some("Deck.kslide")).unwrap();
    let mut again = SlideDocument::open("Deck.kslide", &during).unwrap();
    assert_eq!(again.wanted_assets(), vec![reference], "{shape}");
    let frame = |deck: &mut SlideDocument| {
        let slide = deck.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap();
        slide["shapes"].as_array().unwrap().last().unwrap()["frame"].clone()
    };
    assert_ne!(frame(&mut again), frame(&mut SlideDocument::open("Deck.kslide", &before).unwrap()), "the drag so far");
}

/// After a save the editor asks what the file written lacks: the file, not the deck as it is by then.
#[test]
fn what_the_own_file_lacks_is_told_as_it_was_written() {
    let named = |deck: &SlideDocument| {
        let unheld = deck.unheld_assets();
        unheld.as_array().unwrap().iter().map(|item| item["asset"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let (mut kslide, reference, bytes) = without_its_picture(RUST);
    assert_eq!(named(&kslide), Vec::<String>::new(), "nothing is written yet");

    // A .pptx holds its pictures: it lacks the one that was not here, though it came right after.
    let mut pptx = SlideDocument::open_with_kdm_state("Deck.pptx", &[], &kslide.snapshot().unwrap(), &[]).unwrap();
    pptx.execute("image.insert", json!({ "name": "dot.png", "data": AQUA })).unwrap();
    pptx.save(Some("Deck.pptx")).unwrap();
    assert_eq!(named(&pptx), vec![reference.clone()]);
    assert!(pptx.add_asset(&reference, &bytes).unwrap());
    assert_eq!(named(&pptx), vec![reference.clone()], "the file is as it was written");
    pptx.save(Some("Deck.pptx")).unwrap();
    assert_eq!(named(&pptx), Vec::<String>::new());

    // A .kslide names them all, here or not, and holds only those packed with it.
    kslide.execute("image.insert", json!({ "name": "dot.png", "data": AQUA })).unwrap();
    let written = kslide.save(Some("Deck.kslide")).unwrap();
    let all = named(&kslide);
    assert!(all.contains(&reference) && all.len() == 2, "{all:?}");
    let packed = kdm_model::kslide::with_packed_media(&written, &[&bytes]).unwrap();
    let deck = SlideDocument::open("Deck.kslide", &packed).unwrap();
    deck.save(Some("Deck.kslide")).unwrap();
    assert_eq!(named(&deck), all.into_iter().filter(|asset| *asset != reference).collect::<Vec<_>>());
}
