//! A presentation that opens only with a password (engine contract E25): it says so, opens with the
//! password, keeps it over edits, saves and a file read again, and is never written open to anybody.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::testing::check_password;
use kition_kit::{KitDocument, OpenError};
use kition_office_core::encryption::encrypt_with_spin_count;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const NAME: &str = "Offer.pptx";
const PASSWORD: &str = "open sesame 7";

fn write(doc: &mut SlideDocument, text: &str, y: u32) {
    doc.execute("textBox.insert", json!({ "text": text, "frame": { "x": 10, "y": y, "width": 200, "height": 50 } })).unwrap();
}

/// The texts of the boxes [`write`] put on the first slide.
fn texts(doc: &mut SlideDocument) -> Vec<String> {
    let seen = doc.execute("slide.inspect", json!({ "index": 0 })).unwrap();
    let texts = seen["shapes"].as_array().unwrap().iter().filter_map(|shape| shape["text"].as_str());
    texts.filter(|text| !text.is_empty()).map(str::to_owned).collect()
}

fn plain() -> Vec<u8> {
    let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
    write(&mut doc, "For Ann only", 10);
    doc.save(Some(NAME)).unwrap()
}

/// A presentation another program protected with [`PASSWORD`].
fn encrypted() -> Vec<u8> {
    encrypt_with_spin_count(&plain(), PASSWORD, 1_000).unwrap()
}

fn opened(file: &[u8]) -> SlideDocument {
    SlideDocument::open_with_password(NAME, file, Some(PASSWORD)).unwrap()
}

/// The file opens with [`PASSWORD`], and without it says that it wants one.
fn stays_locked(file: &[u8]) -> SlideDocument {
    assert!(SlideDocument::file_encrypted(NAME, file));
    assert!(matches!(SlideDocument::open_with_password(NAME, file, None), Err(OpenError::PasswordRequired)));
    opened(file)
}

#[test]
fn a_file_asks_for_its_password_and_opens_with_it() {
    let file = encrypted();
    check_password::<SlideDocument>(NAME, &file, PASSWORD).unwrap();
    assert_eq!(texts(&mut opened(&file)), ["For Ann only"]);
    let refused = SlideDocument::open(NAME, &file).map(|_| ()).unwrap_err();
    assert!(refused.contains("password") && !refused.contains("not a slide file"), "{refused}");
}

#[test]
fn a_file_without_a_password_opens_with_any() {
    let file = plain();
    assert!(!SlideDocument::file_encrypted(NAME, &file) && !SlideDocument::file_encrypted("notes.txt", b"One\n\tTwo"));
    let mut doc = SlideDocument::open_with_password(NAME, &file, Some(PASSWORD)).unwrap();
    assert!(!doc.encrypted() && !doc.dirty());
    write(&mut doc, "For all", 100);
    assert!(!SlideDocument::file_encrypted(NAME, &doc.save(Some(NAME)).unwrap()), "a password nobody set is not the presentation's");
}

#[test]
fn an_edited_presentation_is_saved_under_its_password() {
    let mut doc = stays_locked(&encrypted());
    write(&mut doc, "Second", 100);
    let saved = doc.save(Some(NAME)).unwrap();
    doc.mark_saved();
    assert!(doc.encrypted() && !doc.dirty());
    let mut again = stays_locked(&saved);
    assert_eq!(texts(&mut again), ["For Ann only", "Second"]);
    assert!(!again.inspect().unwrap().to_string().contains(PASSWORD));

    // Another program saved the file: read again, it is still under its password.
    write(&mut again, "Third", 200);
    let theirs = again.save(Some(NAME)).unwrap();
    let mut fresh = opened(&theirs);
    fresh.restore_editor_state(&doc.editor_state()).unwrap();
    assert!(doc.reconcile_reread(&fresh).unwrap());
    assert!(doc.encrypted() && !doc.dirty());
    assert_eq!(texts(&mut stays_locked(&doc.save(Some(NAME)).unwrap())), ["For Ann only", "Second", "Third"]);
}

/// A file read again that has a password now, or none any more, is what the presentation is saved as; a
/// save that was under way with what it had before may still reach the file.
#[test]
fn a_file_read_again_brings_the_password_it_has() {
    let plain = plain();
    let locked = encrypt_with_spin_count(&plain, PASSWORD, 1_000).unwrap();
    for (before, now, stays) in [(&plain, &locked, true), (&locked, &plain, false)] {
        let mut doc = opened(before);
        doc.save(Some(NAME)).unwrap();
        assert!(doc.reconcile_reread(&opened(now)).unwrap());
        assert_eq!(doc.encrypted(), stays);
        doc.mark_saved();
        assert!(doc.dirty(), "the file is the one of the save, under another password");
        assert_eq!(SlideDocument::file_encrypted(NAME, &doc.save(Some(NAME)).unwrap()), stays);
        doc.mark_saved();
        assert!(!doc.dirty());
    }
}

/// Everybody could read a file of a format that has no place for the password. A copy as a PowerPoint
/// presentation has it.
#[test]
fn a_format_without_a_password_is_not_written() {
    let mut doc = opened(&encrypted());
    for refused in [doc.save(Some("Offer.kslide")).unwrap_err(), doc.copy_as("Offer.kslide").unwrap_err()] {
        assert!(refused.contains("only with its password") && refused.contains(".pptx") && !refused.contains(PASSWORD), "{refused}");
    }
    assert!(doc.execute("file.saveCopy", json!({})).is_err());
    stays_locked(&doc.save(Some("Copy.pptx")).unwrap());
    stays_locked(&doc.save(Some("Template.potx")).unwrap());
    stays_locked(&doc.copy_as("Copy.pptx").unwrap());
    let answer: Value = doc.execute("file.export", json!({ "format": "pptx" })).unwrap();
    stays_locked(&kition_slide_engine::cmd::base64_decode(answer["data"].as_str().unwrap()).unwrap());
}

/// What a host stored of the presentation would hold it in the clear (document data D21): none is taken
/// for a file that opens only with a password.
#[test]
fn a_stored_state_opens_no_encrypted_file() {
    let file = encrypted();
    let mut doc = opened(&file);
    let (snapshot, blobs) = (doc.snapshot().unwrap(), doc.blobs().unwrap());
    assert!(SlideDocument::open_with_kdm_state(NAME, &file, &snapshot, &blobs).is_err());
    assert!(SlideDocument::open_with_kdm_state_keeping(NAME, &file, &snapshot, &blobs, true).is_err());
}
