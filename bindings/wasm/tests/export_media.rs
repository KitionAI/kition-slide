//! A deck names its pictures; their bytes come from the host's store, a moment later or never. A
//! file made without them would lack them for good, so none is made.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::json;

/// One-pixel PNGs, one for each test: a picture any session of the process holds is not missing.
const BLUE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGOwmngEAAKYAZCDCPrdAAAAAElFTkSuQmCC";
const BROWN: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGOoDtIDAAJHAPwaznIYAAAAAElFTkSuQmCC";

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
