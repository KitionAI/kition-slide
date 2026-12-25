//! Regression (`regressions/issue-font-schemes-of-the-kit`): most built-in font schemes and themes
//! named fonts the kit does not have (Merriweather, Montserrat, Poppins…), so a deck set to one was
//! drawn in another font, and `theme.fonts` with the scheme's name said nothing about it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeSet;

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use kition_slide_model::theme::{builtin_font_schemes, builtin_themes};
use serde_json::{Value, json};

/// The folders of the kit's fonts, by the list of its resources: `lora` of `fonts/lora/Lora-Variable.ttf`.
fn kit_fonts() -> BTreeSet<String> {
    let lock: Value = serde_json::from_str(include_str!("../../../resources.lock.json")).unwrap();
    let files = lock["files"].as_array().unwrap().iter().filter_map(|file| file["path"].as_str());
    files.filter_map(|path| path.strip_prefix("fonts/")?.split_once('/').map(|(folder, _)| folder.to_owned())).collect()
}

#[test]
fn the_built_in_font_schemes_and_themes_use_the_kits_fonts() {
    let kit = kit_fonts();
    assert!(kit.contains("inter") && !kit.contains("merriweather"), "{kit:?}");
    for scheme in builtin_font_schemes().into_iter().chain(builtin_themes().into_iter().map(|theme| theme.fonts)) {
        for family in [&scheme.major.latin, &scheme.minor.latin] {
            assert!(kit.contains(&family.to_lowercase().replace(' ', "-")), "{}: `{family}` is no font of the kit", scheme.name);
        }
    }
    // Two schemes of the same fonts are one choice twice.
    let pairs: BTreeSet<(String, String)> = builtin_font_schemes().into_iter().map(|scheme| (scheme.major.latin, scheme.minor.latin)).collect();
    assert_eq!(pairs.len(), builtin_font_schemes().len(), "{pairs:?}");
}

#[test]
fn a_deck_set_to_a_built_in_scheme_has_its_fonts() {
    for scheme in builtin_font_schemes() {
        let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
        let answer = doc.execute("theme.fonts", json!({ "name": scheme.name })).unwrap();
        assert!(answer.get("fonts").is_none(), "nothing is missing: {answer}");
        let found: Vec<String> = doc.check().into_iter().filter(|d| d.code == "slide.font-substituted").map(|d| d.message).collect();
        assert!(found.is_empty(), "{}: {found:?}", scheme.name);
    }
}

/// The stand-in for a Chinese family's Latin letters has no Chinese: the check names both faces.
#[test]
fn the_check_says_what_draws_the_chinese_of_a_missing_family() {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    doc.execute("theme.fonts", json!({ "major": "测试宋体", "minor": "测试宋体" })).unwrap();
    let found = doc.check();
    let font = found.iter().find(|d| d.code == "slide.font-substituted").expect("the missing font is said");
    let says = "its East Asian text is drawn with \"Droid Sans Fallback\" and its other text with \"Inter\"";
    assert!(font.message.contains(says), "{}", font.message);
}
