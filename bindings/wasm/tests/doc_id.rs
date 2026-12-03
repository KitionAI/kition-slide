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
    let id = doc.doc_id().expect("the deck has its replica");
    let saved = doc.save(Some("Plan.pptx")).unwrap();
    let item = part(&saved, "customXml/item1.xml").expect("Kition's part");
    assert!(item.contains(r#"<kition xmlns="urn:kition:slide:1"><docId>"#) && item.contains(&id), "{item}");
    assert!(part(&saved, "customXml/itemProps1.xml").unwrap().contains("ds:itemID="));
    assert!(part(&saved, "ppt/_rels/presentation.xml.rels").unwrap().contains(r#"Target="../customXml/item1.xml""#));
    assert!(part(&saved, "[Content_Types].xml").unwrap().contains(r#"PartName="/customXml/itemProps1.xml""#));
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&saved).as_deref(), Some(id.as_str()));

    // Opened by another engine (as in another workspace): the same document once it has a replica.
    let mut other = SlideDocument::open("Plan.pptx", &saved).unwrap();
    other.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    other.version().unwrap();
    assert_eq!(other.doc_id().as_deref(), Some(id.as_str()));
    let again = other.save(Some("Plan.pptx")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&again).as_deref(), Some(id.as_str()));
    // Opened and saved with no edit and no replica, the file still carries it, once, and Kition's
    // part is not kept as a part of another program's.
    let untouched = SlideDocument::open("Plan.pptx", &again).unwrap().save(Some("Plan.pptx")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&untouched).as_deref(), Some(id.as_str()));
    let rels = part(&untouched, "ppt/_rels/presentation.xml.rels").unwrap();
    assert_eq!(rels.matches("relationships/customXml\"").count(), 1, "{rels}");
    assert!(part(&untouched, "customXml/item2.xml").is_none());

    // The replica the file embeds is that document; its fork names another.
    let snapshot = kition_slide_kit::collab::embedded_replica(&untouched).unwrap().expect("a replica");
    let schema = <kition_slide_kit::kdm_model::SlideModel as kition_kit::session::KitModel>::schema();
    let loaded = kition_kit::kdm::Replica::load(schema.clone(), &snapshot, kition_kit::kdm::ActorId::random()).unwrap();
    assert_eq!(loaded.doc_id().to_string(), id);
    let fresh = SlideDocument::create("Other.pptx", 960, 540).unwrap();
    let mut fresh = fresh;
    fresh.version().unwrap();
    let other_snapshot = fresh.snapshot().unwrap();
    let forked = kition_slide_kit::collab::replace_replica(&untouched, &other_snapshot).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::pptx_doc_id(&forked), fresh.doc_id());
    // A package another program wrote carries none.
    let plain = kition_slide_pptx_free();
    assert_eq!(kition_slide_kit::collab::embedded_replica(&plain).unwrap(), None);
}

/// A `.pptx` with no Kition part: a deck saved before it had a replica.
fn kition_slide_pptx_free() -> Vec<u8> {
    SlideDocument::create("Free.pptx", 960, 540).unwrap().save(Some("Free.pptx")).unwrap()
}
