//! How East Asian lines break in a deck, by the program that wrote it: DrawingML breaks between any
//! two characters where a file is silent (`eaLnBrk`), and a deck Kition wrote is silent where its
//! text keeps words together.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

mod common;

use common::{repack, text};
use kition_slide_model::SlideFile;
use kition_slide_model::text::TextBody;

const APP: &str = "docProps/app.xml";
const OURS: &str = "<Application>Kition Slide</Application>";

/// What the text defaults of a deck say, by level.
fn said(deck: &SlideFile) -> Vec<Option<bool>> {
    (0..9).map(|level| deck.default_text_style.level(level).and_then(|l| l.para.east_asian_line_break)).collect()
}

/// `bytes` as another program writes it: the app part names that program, or is not there.
fn by_another_program(bytes: &[u8], name: Option<&str>) -> Vec<u8> {
    assert!(text(bytes, APP).contains(OURS));
    repack(bytes, |parts| {
        let at = parts.iter().position(|(n, _)| n == APP).unwrap();
        match name {
            Some(name) => {
                let xml = String::from_utf8(parts[at].1.clone()).unwrap();
                parts[at].1 = xml.replace(OURS, &format!("<Application>{name}</Application>")).into_bytes();
            }
            None => drop(parts.remove(at)),
        }
    })
}

#[test]
fn a_silent_deck_of_another_program_breaks_between_any_two_characters() {
    let mut deck = SlideFile::default();
    let mut level = deck.default_text_style.level(1).cloned().unwrap();
    level.para.east_asian_line_break = Some(false);
    deck.default_text_style.set(1, level);
    let bytes = kition_slide_pptx::export(&deck).unwrap();
    for name in [Some("Impress"), None] {
        let read = kition_slide_pptx::import(&by_another_program(&bytes, name)).unwrap();
        let mut want = vec![Some(true); 9];
        // What the file says itself stays.
        want[1] = Some(false);
        assert_eq!(said(&read), want, "{name:?}");
        // Kition's save of it says the same, so it opens as it was.
        let saved = kition_slide_pptx::export(&read).unwrap();
        assert!(text(&saved, APP).contains(OURS));
        assert_eq!(kition_slide_pptx::import(&saved).unwrap().default_text_style, read.default_text_style, "{name:?}");
    }
}

#[test]
fn a_deck_kition_wrote_opens_as_silent_as_it_was() {
    let mut deck = SlideFile::default();
    std::sync::Arc::make_mut(&mut deck.slides[0]).shapes[0].text = Some(TextBody::plain("\u{6807}\u{9898}"));
    let read = kition_slide_pptx::import(&kition_slide_pptx::export(&deck).unwrap()).unwrap();
    assert_eq!(said(&read), vec![None; 9]);
}
