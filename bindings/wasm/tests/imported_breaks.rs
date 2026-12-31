//! A deck of another program keeps its lines: Chinese text breaks between any two characters, as
//! its boxes were fitted, when it is opened, saved in either format and opened again. A deck made
//! here keeps words and clauses together in both formats.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::io::{Cursor, Read, Write};

use kition_kit::KitDocument;
use kition_slide_engine::cmd::file::open_slide_file;
use kition_slide_kit::SlideDocument;
use kition_slide_model::Shape;
use kition_slide_model::resolve::Ctx;
use kition_slide_text::{NoFields, Opts};
use serde_json::json;

const TEXT: &str =
    "\u{4ece}\u{4e00}\u{4e2a}\u{76ee}\u{6807}\u{ff0c}\u{5230}\u{4e00}\u{4efd}\u{53ef}\u{7ee7}\u{7eed}\u{6253}\u{78e8}\u{7684}\u{4f5c}\u{54c1}";

/// `package` as another program writes it: the app part names that program.
fn by_another_program(package: &[u8]) -> Vec<u8> {
    let mut zip = zip::ZipArchive::new(Cursor::new(package)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut renamed = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if entry.name() == "docProps/app.xml" {
            let xml = String::from_utf8(data).unwrap();
            data = xml.replace("<Application>Kition Slide<", "<Application>Impress<").into_bytes();
            renamed = String::from_utf8_lossy(&data).contains("Impress");
        }
        out.start_file(entry.name(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    assert!(renamed);
    out.finish().unwrap().into_inner()
}

/// Where each line of the deck's text box starts, in characters.
fn line_starts(name: &str, bytes: &[u8]) -> Vec<usize> {
    let deck = open_slide_file(name, bytes).unwrap();
    let slide = deck.slides.last().unwrap();
    let ctx = Ctx::for_slide(&deck, slide).unwrap();
    let is_ours = |shape: &&Shape| shape.text.as_ref().is_some_and(|text| text.text().contains(TEXT));
    let shape = slide.shapes.iter().find(is_ours).unwrap();
    let frame = shape.xfrm.unwrap();
    let rect = kition_slide_render::shape_geometry(shape, frame.width, frame.height).text_rect;
    let opts = Opts { rect, fields: &NoFields, prompt_color: None, no_shrink: true, empty_bullets: false };
    kition_slide_text::layout(&ctx, shape, shape.text.as_ref().unwrap(), &opts).lines.iter().map(|line| line.start).collect()
}

#[test]
fn an_imported_deck_and_one_made_here_keep_their_lines_in_both_formats() {
    kition_slide_fonts::no_system_fonts();
    let mut made = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    made.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    // Thirteen of the 17 characters fit in the width (18 pt each, and the box's own insets).
    let frame = json!({ "x": 100, "y": 100, "width": 13.5 * 18.0 + 14.4, "height": 80 });
    made.execute("textBox.insert", json!({ "frame": frame, "text": TEXT })).unwrap();
    let ours = made.save(Some("Deck.pptx")).unwrap();
    let theirs = by_another_program(&ours);
    for (package, starts) in [(&ours, [0, 6]), (&theirs, [0, 13])] {
        assert_eq!(line_starts("Deck.pptx", package), starts, "as opened");
        for name in ["Deck.pptx", "Deck.kslide"] {
            let mut deck = SlideDocument::open("Deck.pptx", package).unwrap();
            // An edit, so that the file is written and not handed back.
            deck.execute("slide.new", json!({ "layout": "blank", "at": 1 })).unwrap();
            let saved = deck.save(Some(name)).unwrap();
            assert_eq!(line_starts(name, &saved), starts, "saved as {name}");
        }
    }
}
