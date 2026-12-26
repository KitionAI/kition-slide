//! A notes page of a PDF has text no slide shows: the fonts of the notes are asked for before the
//! file is written. A test binary of its own, in one test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_slide_fonts::package;
use kition_slide_kit::{SlideDocument, fonts_from_package};
use serde_json::{Value, json};

#[test]
fn a_notes_page_asks_for_the_fonts_of_the_notes() {
    if package::checkout().is_empty() {
        eprintln!("skipped: no kition-resources checkout");
        return;
    }
    fonts_from_package();
    let mut doc = SlideDocument::create("Notes.kslide", 960, 540).unwrap();
    doc.execute("slide.notes", json!({ "text": "\u{5b63}\u{5ea6}\u{8ba1}\u{5212}" })).unwrap();
    let wanted = |params: Value| -> Vec<String> { doc.command_fonts("file.export", &params).into_iter().map(|font| font.font_family).collect() };
    assert!(wanted(json!({ "format": "pdf" })).is_empty());
    let notes = wanted(json!({ "format": "pdf", "layout": "notes" }));
    assert!(notes.iter().any(|family| family == "Droid Sans Fallback"), "{notes:?}");
}
