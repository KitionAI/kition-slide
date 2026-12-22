//! Media is a reference to the host's assets (S4, owner 2026-12-03): a change carries the
//! reference, never the bytes; the editor hands the engine the bytes from the host's store.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::io::Read;

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::json;

/// A one-pixel PNG of its own (not one any other test inserts, so no other session holds it).
const PICTURE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGMQmuUDAAG6APnwv4qoAAAAAElFTkSuQmCC";

fn bytes_of(base64: &str) -> Vec<u8> {
    kition_slide_engine::cmd::base64_decode(base64).unwrap()
}

#[test]
fn a_picture_is_a_reference_and_changes_carry_no_bytes() {
    let mut a = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    a.version().unwrap();
    let mut b = SlideDocument::open_with_kdm_state("Deck.pptx", &[], &a.snapshot().unwrap(), &[]).unwrap();
    assert!(b.has_kdm_state());
    let since = b.version().unwrap();

    a.execute("image.insert", json!({ "name": "dot.png", "data": PICTURE })).unwrap();
    let picture = bytes_of(PICTURE);
    let reference = format!("kition-asset:{}", kition_kit::session::sha256_hex(&picture));
    let changes = a.export_changes(&since).unwrap();
    assert!(!changes.windows(picture.len()).any(|window| window == picture.as_slice()), "the change carries no bytes");
    assert!(a.blobs().unwrap().is_empty() && a.blobs_since(&since).unwrap().is_empty(), "the blob bundles are empty");
    let assets = a.assets();
    assert!(assets.as_array().unwrap().iter().any(|asset| asset["asset"] == json!(reference) && asset["mime"] == json!("image/png")), "{assets}");
    assert_eq!(a.asset_bytes(&reference), picture);

    // The peer takes the reference and wants the bytes until the host's store hands them over.
    b.import_changes(&changes).unwrap();
    assert_eq!(b.wanted_assets(), vec![reference.clone()]);
    assert!(b.add_asset(&reference, b"not the picture").is_err(), "bytes that do not hash to the reference");
    assert!(b.add_asset(&reference, &picture).unwrap(), "the picture shows");
    assert!(b.wanted_assets().is_empty());
    assert_eq!(
        a.render(0.0, 0.0, 1.0, a.width(), a.height()).unwrap(),
        b.render(0.0, 0.0, 1.0, b.width(), b.height()).unwrap(),
        "both show the picture"
    );

    // Saved as a .pptx, the bytes go into ppt/media/.
    let saved = b.save(Some("Deck.pptx")).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let names: Vec<String> = zip.file_names().filter(|name| name.starts_with("ppt/media/")).map(str::to_owned).collect();
    let found = names.iter().any(|name| {
        let mut data = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut data).unwrap();
        data == picture
    });
    assert!(found, "the picture's bytes are in the package: {names:?}");
}

/// Every asset of a deck was hashed, copied out of the engine and stored by the host as soon as the
/// deck was opened, though nothing but its file named them: 300 MB for a look at it.
#[test]
fn a_pptx_only_looked_at_gives_the_host_nothing_and_its_first_change_gives_all() {
    let mut made = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    made.execute("image.insert", json!({ "name": "dot.png", "data": PICTURE })).unwrap();
    let file = made.save(Some("Deck.pptx")).unwrap();
    let kslide = made.save(Some("Deck.kslide")).unwrap();
    drop(made);
    let reference = json!(format!("kition-asset:{}", kition_kit::session::sha256_hex(&bytes_of(PICTURE))));
    let names = |assets: serde_json::Value| assets.as_array().unwrap().iter().any(|asset| asset["asset"] == reference);

    let mut deck = SlideDocument::open("Deck.pptx", &file).unwrap();
    assert!(names(deck.assets()));
    assert_eq!(deck.assets_to_keep(), json!([]));
    deck.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 100, "y": 100, "width": 80, "height": 80} })).unwrap();
    assert!(names(deck.assets_to_keep()));

    let native = SlideDocument::open("Deck.kslide", &kslide).unwrap();
    assert!(names(native.assets_to_keep()), "a .kslide names the media, it does not hold it");
}
