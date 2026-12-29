//! A deck is readable before the kit's fonts came: the page draws its characters with a font of its system
//! (engine contract E9c). A test binary of its own, in one test: fonts are the process's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_slide_kit::{SlideDocument, fonts_from_package};
use serde_json::json;

#[test]
fn a_deck_shows_its_text_before_its_fonts_came() {
    fonts_from_package();
    let mut made = SlideDocument::create("Text.kslide", 960, 540).unwrap();
    made.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    for (text, y) in [("Abcde", 20), ("\u{4e00}\u{4e8c}", 120)] {
        made.execute("textBox.insert", json!({ "text": text, "frame": { "x": 20, "y": y, "width": 300, "height": 40 } })).unwrap();
    }
    let file = made.save(None).unwrap();
    drop(made);

    fonts_from_package();
    let deck = SlideDocument::open("Text.kslide", &file).unwrap();
    let last = u32::try_from(deck.inspect().unwrap()["slides"].as_array().unwrap().len()).unwrap() - 1;
    let picture = || deck.render_slide_clean(last as usize, 960, 540, None).unwrap();
    let editor = || deck.render(0.0, 0.0, 1.0, 1000, 1200).unwrap();
    let (blank, page, stamps) = (picture(), editor(), deck.slide_stamps());
    let wanted = deck.package_resources();
    assert_eq!(wanted, ["fonts/droid-sans-fallback/DroidSansFallbackFull.ttf", "fonts/inter/Inter-Variable.ttf"]);

    let texts = deck.interim_text();
    let said: Vec<_> = texts.iter().map(|text| (text.path.as_str(), text.characters.as_str())).collect();
    assert!(said.contains(&(wanted[0].as_str(), "\u{4e00}\u{4e8c}")), "{said:?}");
    assert!(said.iter().any(|(path, text)| *path == wanted[1] && "Abcde".chars().all(|c| text.contains(c))), "{said:?}");
    for text in &texts {
        let boxes: Vec<i32> =
            text.characters.chars().flat_map(|c| [i32::try_from(u32::from(c)).unwrap(), 1024, 1, 4, 0, 0, 0, 1024, 900, 1024, 900, 0]).collect();
        assert!(SlideDocument::add_interim_glyphs(&text.path, text.weight, &boxes));
        assert!(!SlideDocument::add_interim_glyphs("instruments/piano.opus", 400, &boxes));
    }
    assert!(deck.interim_text().is_empty());
    assert!(picture() != blank && editor() != page, "the text is there");
    assert!(deck.slide_stamps() != stamps, "the thumbnails are drawn again");
    assert_eq!(deck.package_resources(), wanted, "its fonts are still wanted");
}
