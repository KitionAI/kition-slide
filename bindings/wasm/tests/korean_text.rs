//! Korean text of a deck draws with the kit's own fonts, as the headless kit draws previews and
//! exports: this machine's fonts are never read. A test binary of its own: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::json;

/// The deck's slide with `text` on it, drawn at 480 x 270.
fn drawn(text: &str) -> Vec<u8> {
    let mut doc = SlideDocument::create("Korean.kslide", 0, 0).unwrap();
    doc.execute("textBox.insert", json!({ "frame": { "x": 100, "y": 100, "width": 600, "height": 200 }, "text": text })).unwrap();
    doc.execute("edit.selectAll", json!({})).unwrap();
    doc.render_slide_clean(0, 480, 270, None).unwrap()
}

#[test]
fn korean_text_draws_with_the_kits_own_fonts() {
    kition_slide_fonts::no_system_fonts();
    let empty = drawn(" ");
    assert!(!kition_slide_kit::wants_fonts());
    // Two syllables that differ: missing glyphs would be the same box twice.
    let (an, nyeong) = (drawn("\u{C548}"), drawn("\u{B155}"));
    assert!(!kition_slide_kit::wants_fonts(), "every character has a face");
    assert_ne!(an, empty, "the syllable leaves ink");
    assert_ne!(an, nyeong, "each syllable is its own glyph");
    // A character no face has (a private one) asks for more fonts, once.
    let _ = drawn("\u{F8F0}");
    assert!(kition_slide_kit::wants_fonts());
    assert!(!kition_slide_kit::wants_fonts(), "the call clears it");
}
