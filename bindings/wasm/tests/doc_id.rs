//! A saved `.pptx` carries no Kition identity (document-data A1): no document id part, so opened
//! again anywhere it is a new KDM state of the same slides; only a `.kslide` embeds its document.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::io::Read;

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::json;

fn part(package: &[u8], name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut text = String::new();
    zip.by_name(name).ok()?.read_to_string(&mut text).unwrap();
    Some(text)
}

/// Every entry's name of a package, sorted.
fn parts(package: &[u8]) -> Vec<String> {
    let zip = zip::ZipArchive::new(std::io::Cursor::new(package.to_vec())).unwrap();
    let mut names: Vec<String> = zip.file_names().map(str::to_owned).collect();
    names.sort();
    names
}

/// Whether a package holds a Kition document id (a custom XML part naming one).
fn holds_doc_id(package: &[u8]) -> bool {
    parts(package).iter().filter(|name| name.starts_with("customXml/")).any(|name| part(package, name).is_some_and(|text| text.contains("docId")))
}

#[test]
fn a_saved_pptx_carries_the_document_id_and_opens_as_the_same_document() {
    let mut doc = SlideDocument::create("Plan.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    doc.version().unwrap();
    let id = doc.doc_id().expect("the deck has its KDM state");
    let saved = doc.save(Some("Plan.pptx")).unwrap();
    assert!(!holds_doc_id(&saved), "no document id in the file");
    assert!(part(&saved, "customXml/item1.xml").is_none(), "no Kition part");
    assert!(!part(&saved, "ppt/_rels/presentation.xml.rels").unwrap().contains("relationships/customXml\""));

    // Opened by another engine (as in another workspace): a new KDM state of the same slides.
    let mut other = SlideDocument::open("Plan.pptx", &saved).unwrap();
    other.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    other.version().unwrap();
    assert_ne!(other.doc_id().as_deref(), Some(id.as_str()), "the file names no document");
    let again = other.save(Some("Plan.pptx")).unwrap();
    assert!(!holds_doc_id(&again));
    let untouched = SlideDocument::open("Plan.pptx", &again).unwrap().save(Some("Plan.pptx")).unwrap();
    assert!(!holds_doc_id(&untouched));

    // A .pptx embeds no KDM state, and only a .kslide forks under another id.
    assert_eq!(kition_slide_kit::collab::embedded_kdm_state(&untouched).unwrap(), None);
    let mut fresh = SlideDocument::create("Other.pptx", 960, 540).unwrap();
    fresh.version().unwrap();
    assert!(kition_slide_kit::collab::replace_kdm_state(&untouched, &fresh.snapshot().unwrap()).is_err());
    let plain = kition_slide_pptx_free();
    assert_eq!(kition_slide_kit::collab::embedded_kdm_state(&plain).unwrap(), None);
}

/// A `.pptx` as another program writes one: a new deck's package (it carries no Kition part).
fn kition_slide_pptx_free() -> Vec<u8> {
    let free = SlideDocument::create("Free.pptx", 960, 540).unwrap().save(Some("Free.pptx")).unwrap();
    assert!(!holds_doc_id(&free), "no Kition part");
    free
}

/// `slide.file.presentations/new-pptx`: New makes a `.pptx` (the first of `kit.json`'s `creates`,
/// the one a host's New uses). Edited, it saves as a PowerPoint package that carries no Kition
/// identity (document-data A1); opened again and saved again, edited or not, it still carries none.
#[test]
fn a_new_presentation_is_a_pptx_that_keeps_its_document_id() {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    let new = &manifest["creates"][0];
    assert_eq!(new["extension"], "pptx", "New makes a .pptx: {new}");
    let name = format!("{}.pptx", new["baseName"].as_str().unwrap());
    let (width, height) = (new["size"]["width"].as_u64().unwrap() as u32, new["size"]["height"].as_u64().unwrap() as u32);

    let mut doc = SlideDocument::create(&name, width, height).unwrap();
    doc.execute("slide.new", json!({ "layout": "titleAndContent", "title": "First" })).unwrap();
    let saved = doc.save(Some(&name)).unwrap();
    assert!(part(&saved, "ppt/presentation.xml").is_some(), "a PowerPoint package");
    assert!(!holds_doc_id(&saved), "the new file carries no document id");
    assert!(!holds_doc_id(&doc.save(Some(&name)).unwrap()));

    let mut reopened = SlideDocument::open(&name, &saved).unwrap();
    reopened.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    reopened.version().unwrap();
    assert!(reopened.doc_id().is_some(), "reopened and edited, it has a KDM state of its own");
    let again = reopened.save(Some(&name)).unwrap();
    assert!(!holds_doc_id(&again));
    let untouched = SlideDocument::open(&name, &again).unwrap().save(Some(&name)).unwrap();
    assert!(!holds_doc_id(&untouched));
}

/// `slide.file.presentations/new-pptx`: a new presentation saved before its first edit (Kition
/// Desktop's New, then an autosave) carries no document id either; the deck's own KDM state, made on
/// its first edit, takes the id the deck was given at creation.
#[test]
fn an_unedited_new_pptx_carries_its_document_id_and_reopens_as_the_same_document() {
    let name = "Untitled presentation.pptx";
    let new = SlideDocument::create(name, 960, 540).unwrap();
    let saved = new.save(Some(name)).unwrap();
    assert!(part(&saved, "ppt/presentation.xml").is_some(), "a PowerPoint package");
    assert!(!holds_doc_id(&saved), "an unedited new .pptx names no document");
    assert_eq!(parts(&new.save(Some(name)).unwrap()), parts(&saved), "saved again, the same parts");

    let mut reopened = SlideDocument::open(name, &saved).unwrap();
    reopened.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let again = reopened.save(Some(name)).unwrap();
    assert!(!holds_doc_id(&again), "an edit and a save add none");

    let mut first = SlideDocument::create(name, 960, 540).unwrap();
    let mut second = SlideDocument::create(name, 960, 540).unwrap();
    first.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    second.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    first.version().unwrap();
    second.version().unwrap();
    assert_ne!(first.doc_id(), second.doc_id(), "each new presentation is its own document");
}

/// A presentation another program wrote, opened and saved, gains no part, changed or not.
#[test]
fn an_unchanged_presentation_from_another_program_saves_without_a_new_part() {
    let free = kition_slide_pptx_free();
    let mut doc = SlideDocument::open("Free.pptx", &free).unwrap();
    let saved = doc.save(Some("Free.pptx")).unwrap();
    assert!(!holds_doc_id(&saved), "no document id part");
    assert_eq!(parts(&saved), parts(&free), "the same parts");
    let twice = SlideDocument::open("Free.pptx", &saved).unwrap().save(Some("Free.pptx")).unwrap();
    assert_eq!(parts(&twice), parts(&free), "saved again, still the same parts");
    // Changed, it still carries no Kition identity.
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let edited = doc.save(Some("Free.pptx")).unwrap();
    assert!(!holds_doc_id(&edited), "an edited presentation names no document");
    let reopened = SlideDocument::open("Free.pptx", &edited).unwrap().save(Some("Free.pptx")).unwrap();
    assert_eq!(parts(&reopened), parts(&edited), "no further part");
}
