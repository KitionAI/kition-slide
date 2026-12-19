//! A saved `.pptx` carries the document's id in Kition's custom XML part (S7, owner 2026-12-03):
//! opened again anywhere it is the same document.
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

#[test]
fn a_saved_pptx_carries_the_document_id_and_opens_as_the_same_document() {
    let mut doc = SlideDocument::create("Plan.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    doc.version().unwrap();
    let id = doc.doc_id().expect("the deck has its KDM state");
    let saved = doc.save(Some("Plan.pptx")).unwrap();
    let item = part(&saved, "customXml/item1.xml").expect("Kition's part");
    assert!(item.contains(r#"<kition xmlns="urn:kition:slide:1"><docId>"#) && item.contains(&id), "{item}");
    assert!(part(&saved, "customXml/itemProps1.xml").unwrap().contains("ds:itemID="));
    assert!(part(&saved, "ppt/_rels/presentation.xml.rels").unwrap().contains(r#"Target="../customXml/item1.xml""#));
    assert!(part(&saved, "[Content_Types].xml").unwrap().contains(r#"PartName="/customXml/itemProps1.xml""#));
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&saved).as_deref(), Some(id.as_str()));

    // Opened by another engine (as in another workspace): the same document once it has a KDM state.
    let mut other = SlideDocument::open("Plan.pptx", &saved).unwrap();
    other.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    other.version().unwrap();
    assert_eq!(other.doc_id().as_deref(), Some(id.as_str()));
    let again = other.save(Some("Plan.pptx")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&again).as_deref(), Some(id.as_str()));
    // Opened and saved with no edit and no KDM state, the file still carries it, once, and Kition's
    // part is not kept as a part of another program's.
    let untouched = SlideDocument::open("Plan.pptx", &again).unwrap().save(Some("Plan.pptx")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&untouched).as_deref(), Some(id.as_str()));
    let rels = part(&untouched, "ppt/_rels/presentation.xml.rels").unwrap();
    assert_eq!(rels.matches("relationships/customXml\"").count(), 1, "{rels}");
    assert!(part(&untouched, "customXml/item2.xml").is_none());

    // The KDM state the file embeds is that document; its fork names another.
    let snapshot = kition_slide_kit::collab::embedded_kdm_state(&untouched).unwrap().expect("a KDM state");
    let schema = <kition_slide_kit::kdm_model::SlideModel as kition_kit::session::KitModel>::schema();
    let loaded = kition_kit::kdm::KdmState::load(schema.clone(), &snapshot, kition_kit::kdm::ActorId::random()).unwrap();
    assert_eq!(loaded.doc_id().to_string(), id);
    let fresh = SlideDocument::create("Other.pptx", 960, 540).unwrap();
    let mut fresh = fresh;
    fresh.version().unwrap();
    let other_snapshot = fresh.snapshot().unwrap();
    let forked = kition_slide_kit::collab::replace_kdm_state(&untouched, &other_snapshot).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&forked), fresh.doc_id());
    // A package another program wrote carries none.
    let plain = kition_slide_pptx_free();
    assert_eq!(kition_slide_kit::collab::embedded_kdm_state(&plain).unwrap(), None);
}

/// A `.pptx` with no Kition part, as another program writes one: a new deck's package with its
/// document id taken out (a new deck names its document from the start).
fn kition_slide_pptx_free() -> Vec<u8> {
    let saved = SlideDocument::create("Free.pptx", 960, 540).unwrap().save(Some("Free.pptx")).unwrap();
    let mut file = kition_slide_engine::cmd::file::open_slide_file("Free.pptx", &saved).unwrap();
    file.doc_id = None;
    let free = kition_slide_engine::cmd::file::save_bytes(&file, "pptx").unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&free), None, "no Kition part");
    free
}

/// `slide.file.presentations/new-pptx`: New makes a `.pptx` (the first of `kit.json`'s `creates`,
/// the one a host's New uses). Edited, it saves as a PowerPoint package carrying its document id;
/// opened again it is the same document, and saved again, edited or not, it keeps that id.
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
    let id = kition_slide_kit::kdm_model::pptx_doc_id(&saved).expect("the new file carries its document id");
    assert_eq!(doc.doc_id().as_deref(), Some(id.as_str()));
    // Autosaved again with no edit, it is still that document.
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&doc.save(Some(&name)).unwrap()).as_deref(), Some(id.as_str()));

    let mut reopened = SlideDocument::open(&name, &saved).unwrap();
    reopened.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    reopened.version().unwrap();
    assert_eq!(reopened.doc_id().as_deref(), Some(id.as_str()), "reopened, it is the same document");
    let again = reopened.save(Some(&name)).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&again).as_deref(), Some(id.as_str()));
    let untouched = SlideDocument::open(&name, &again).unwrap().save(Some(&name)).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&untouched).as_deref(), Some(id.as_str()));
}

/// `slide.file.presentations/new-pptx`: a new presentation is named at creation, so a `.pptx` saved
/// before its first edit (Kition Desktop's New, then an autosave) already carries its document id,
/// opens again as that document, and the KDM state made on the first edit takes the same id.
#[test]
fn an_unedited_new_pptx_carries_its_document_id_and_reopens_as_the_same_document() {
    let name = "Untitled presentation.pptx";
    let new = SlideDocument::create(name, 960, 540).unwrap();
    let saved = new.save(Some(name)).unwrap();
    assert!(part(&saved, "ppt/presentation.xml").is_some(), "a PowerPoint package");
    let id = kition_slide_kit::kdm_model::pptx_doc_id(&saved).expect("an unedited new .pptx names its document");
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&new.save(Some(name)).unwrap()).as_deref(), Some(id.as_str()), "saved again, the same id");

    let mut reopened = SlideDocument::open(name, &saved).unwrap();
    reopened.version().unwrap();
    assert_eq!(reopened.doc_id().as_deref(), Some(id.as_str()), "reopened, its KDM state is the same document");
    reopened.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let again = reopened.save(Some(name)).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&again).as_deref(), Some(id.as_str()), "an edit and a save keep it");

    // The deck that made the file, edited later, makes its KDM state under the same id.
    let mut first = SlideDocument::create(name, 960, 540).unwrap();
    let first_id = kition_slide_kit::kdm_model::pptx_doc_id(&first.save(Some(name)).unwrap()).unwrap();
    first.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    first.version().unwrap();
    assert_eq!(first.doc_id().as_deref(), Some(first_id.as_str()), "the KDM state takes the id the first save wrote");
    assert_ne!(first_id, id, "each new presentation is its own document");
}

/// A presentation another program wrote, opened and saved with no change, gains no part: no
/// Kition part with a fresh document id, however often it is saved; changed, it carries one, and
/// keeps that one in later saves (one way per thing, 2026-12-10).
#[test]
fn an_unchanged_presentation_from_another_program_saves_without_a_new_part() {
    let free = kition_slide_pptx_free();
    let parts = |package: &[u8]| {
        let zip = zip::ZipArchive::new(std::io::Cursor::new(package.to_vec())).unwrap();
        let mut names: Vec<String> = zip.file_names().map(str::to_owned).collect();
        names.sort();
        names
    };
    let mut doc = SlideDocument::open("Free.pptx", &free).unwrap();
    let saved = doc.save(Some("Free.pptx")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&saved), None, "no document id part");
    assert_eq!(parts(&saved), parts(&free), "the same parts");
    let twice = SlideDocument::open("Free.pptx", &saved).unwrap().save(Some("Free.pptx")).unwrap();
    assert_eq!(parts(&twice), parts(&free), "saved again, still the same parts");
    // Changed, it is a Kition document from then on, under one id.
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let edited = doc.save(Some("Free.pptx")).unwrap();
    let id = kition_slide_kit::kdm_model::pptx_doc_id(&edited).expect("an edited presentation names its document");
    let reopened = SlideDocument::open("Free.pptx", &edited).unwrap().save(Some("Free.pptx")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&reopened), Some(id));
    assert_eq!(parts(&reopened), parts(&edited), "no further part");
}
