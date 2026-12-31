//! A command that sets a sign needs the font that draws it: one in the text's colour for a check mark,
//! the one with emoji when U+FE0F follows it. An equation asks for the font its tall brackets come
//! from, and is drawn with them once that came (regressions/issue-signs-and-scripts). A test binary of
//! its own, in one test: the fonts are the process's.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;

use kition_kit::KitDocument;
use kition_slide_fonts::package;
use kition_slide_kit::{SlideDocument, fonts_from_package};
use kition_slide_model::text::{Math, Paragraph, Run, RunKind, TextBody};
use kition_slide_model::{Shape, ShapeId, defaults};
use serde_json::json;

const MATH: &str = "noto-sans-math/NotoSansMath-Regular.ttf";

/// A deck of one slide with a fraction of fractions in brackets.
fn with_an_equation() -> Vec<u8> {
    let half = |over: &str| format!("<m:f><m:num>{over}</m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f>");
    let tall = half(&half(&half("<m:r><m:t>1</m:t></m:r>")));
    let omml = format!(r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:d><m:e>{tall}</m:e></m:d></m:oMath>"#);
    let mut deck = defaults::new_slide_file(None);
    deck.slides.clear();
    let layout = defaults::layout_of_kind(&deck, kition_slide_model::LayoutType::Blank).unwrap_or_default();
    let mut slide = defaults::new_slide(&mut deck, layout);
    let run = Run { text: "(1)".into(), kind: RunKind::Math(Box::new(Math { omml, ..Default::default() })), ..Default::default() };
    let text = TextBody { paragraphs: vec![Paragraph { runs: vec![run], ..Default::default() }], ..Default::default() };
    let frame = Some(kition_slide_geom::Xfrm::new(100.0, 100.0, 300.0, 200.0));
    slide.shapes.push(Shape {
        id: ShapeId(deck.alloc_id()),
        name: "Equation".into(),
        xfrm: frame,
        text_box: true,
        text: Some(text),
        ..Default::default()
    });
    deck.slides = vec![Arc::new(slide)];
    kition_slide_engine::cmd::file::save_bytes(&deck, "kslide").unwrap()
}

#[test]
fn a_sign_asks_for_the_font_that_draws_it() {
    fonts_from_package();
    let doc = SlideDocument::create("Signs.kslide", 960, 540).unwrap();
    let cases = [
        ("\u{2714}", "Noto Sans Symbols 2"),
        ("\u{2714}\u{fe0f}", "Noto Color Emoji"),
        ("\u{1f680}", "Noto Color Emoji"),
        ("\u{2699}", "Noto Sans Symbols"),
        ("\u{e44}\u{e17}\u{e22}", "Noto Sans Thai"),
        ("\u{928}\u{93f}", "Noto Sans Devanagari"),
    ];
    for (text, family) in cases {
        // By what the command makes when it runs, and by what it says when it cannot.
        for (command, params) in [
            ("textBox.insert", json!({ "text": text, "frame": { "x": 20, "y": 20, "width": 200, "height": 30 } })),
            ("text.set", json!({ "id": 99999, "text": text })),
        ] {
            let mut families: Vec<String> = doc.command_fonts(command, &params).into_iter().map(|font| font.font_family).collect();
            families.retain(|name| name != "Inter");
            assert_eq!(families, [family], "{command} {text}");
        }
    }

    let mut doc = SlideDocument::open("Equation.kslide", &with_an_equation()).unwrap();
    let wanted = |doc: &SlideDocument| -> Vec<String> {
        let paths = doc.package_resources();
        paths.iter().map(|path| kition_kit::resources::file_of(kition_kit::resources::FONTS, path).unwrap().to_owned()).collect()
    };
    let files = wanted(&doc);
    assert!(files.len() > 1 && files.contains(&MATH.to_owned()), "{files:?}");
    let give = |doc: &mut SlideDocument, file: &str| {
        let bytes = package::checkout().iter().find(|(font, _)| font.file == file).map(|(_, bytes)| bytes.to_vec());
        let Some(bytes) = bytes else { return false };
        assert!(SlideDocument::add_package_resource(&format!("{}/{file}", kition_kit::resources::FONTS), bytes), "{file}");
        doc.resources_came();
        true
    };
    for file in files.iter().filter(|file| *file != MATH) {
        if !give(&mut doc, file) {
            eprintln!("skipped the rest: no kition-resources checkout");
            return;
        }
    }
    assert_eq!(wanted(&doc), [MATH], "asked for until it came");
    let dark = |doc: &SlideDocument| {
        let image = doc.render_slide_clean(0, 960, 540, None).unwrap();
        image.as_chunks::<4>().0.iter().filter(|px| px[0] < 128).count()
    };
    let before = dark(&doc);
    assert!(before > 0 && give(&mut doc, MATH));
    assert!(wanted(&doc).is_empty());
    assert!(dark(&doc) > before + before / 20, "taller brackets: {before} dark pixels, then {}", dark(&doc));
}
