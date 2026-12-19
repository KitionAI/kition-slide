//! A text box with an equation keeps the picture its file gives readers without equations (its
//! `mc:Fallback`) through open and save, through the KDM state too, while the equation is unchanged.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use std::io::{Read, Write};
use std::sync::Arc;

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use kition_slide_model::text::{Math, Paragraph, Run, RunKind, RunProps, TextBody};
use kition_slide_model::{Shape, ShapeId, ShapeKind, defaults};
use serde_json::json;

fn parts(package: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (entry.name().to_string(), data)
        })
        .collect()
}

fn slide_xml(package: &[u8]) -> String {
    parts(package).into_iter().find(|(name, _)| name == "ppt/slides/slide1.xml").map(|(_, data)| String::from_utf8(data).unwrap()).unwrap()
}

/// The equation text box's fallback, as written.
fn fallback(package: &[u8]) -> String {
    let xml = slide_xml(package);
    let from = xml.find("<mc:Fallback>").expect("the equation's fallback");
    xml[from..].split("</mc:Fallback>").next().unwrap().to_string()
}

fn media_parts(package: &[u8]) -> usize {
    parts(package).into_iter().filter(|(name, _)| name.starts_with("ppt/media/")).count()
}

/// One slide with a text box holding an equation, whose fallback is a picture of it that only the
/// fallback uses, as another program writes it.
fn package() -> Vec<u8> {
    let mut deck = defaults::new_slide_file(None);
    deck.slides.clear();
    let layout = defaults::layout_of_kind(&deck, kition_slide_model::LayoutType::Blank).unwrap_or_default();
    let mut slide = defaults::new_slide(&mut deck, layout);
    let frame = Some(kition_slide_geom::Xfrm::new(100.0, 400.0, 300.0, 40.0));
    let math = Math {
        omml: r#"<m:oMathPara xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:oMath><m:r><m:t>x=1</m:t></m:r></m:oMath></m:oMathPara>"#.into(),
        ..Default::default()
    };
    let run = Run { text: "x=1".into(), props: RunProps::default(), kind: RunKind::Math(Box::new(math)) };
    let text = TextBody { paragraphs: vec![Paragraph { runs: vec![run], ..Default::default() }], ..Default::default() };
    let equation =
        Shape { id: ShapeId(deck.alloc_id()), name: "Equation".into(), xfrm: frame, text_box: true, text: Some(text), ..Default::default() };
    let image = {
        let picture = image::RgbImage::from_pixel(6, 2, image::Rgb([1, 2, 3]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(picture).write_to(&mut out, image::ImageFormat::Png).unwrap();
        deck.add_media("image1.png", "image/png", out.into_inner())
    };
    let picture = Shape {
        id: ShapeId(deck.alloc_id()),
        name: "Rendered".into(),
        xfrm: frame,
        kind: ShapeKind::Picture { fill: kition_slide_model::style::picture_fill(image) },
        ..Default::default()
    };
    slide.shapes.extend([equation, picture]);
    deck.slides = vec![Arc::new(slide)];
    let bytes = kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in parts(&bytes) {
        let data = if name == "ppt/slides/slide1.xml" {
            let xml = String::from_utf8(data).unwrap();
            let (at, end) = (xml.find("<p:pic>").unwrap(), xml.find("</p:pic>").unwrap() + "</p:pic>".len());
            let rid = xml[at..end].split("r:embed=\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_string();
            let xml = format!("{}{}", &xml[..at], &xml[end..]);
            let (from, to) = (xml.find("<mc:Fallback>").unwrap() + "<mc:Fallback>".len(), xml.find("</mc:Fallback>").unwrap());
            let picture = format!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="77" name="Equation"/><p:cNvSpPr txBox="1"><a:spLocks noRot="1" noChangeAspect="1" noMove="1" noResize="1" noEditPoints="1" noAdjustHandles="1" noChangeArrowheads="1" noChangeShapeType="1" noTextEdit="1"/></p:cNvSpPr><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1270000" y="5080000"/><a:ext cx="3810000" cy="508000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"><a:noFill/></a:rPr><a:t> </a:t></a:r></a:p></p:txBody></p:sp>"#
            );
            format!("{}{picture}{}", &xml[..from], &xml[to..]).into_bytes()
        } else {
            data
        };
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn an_equations_picture_fallback_survives_open_and_save() {
    let bytes = package();
    assert!(fallback(&bytes).contains("<a:blip r:embed="), "the input's fallback is a picture");
    // Saved without a change, and after an edit elsewhere through the KDM state.
    let untouched = SlideDocument::open("Deck.pptx", &bytes).unwrap().save(Some("Deck.pptx")).unwrap();
    assert!(fallback(&untouched).contains("<a:blip r:embed="), "{}", fallback(&untouched));
    assert_eq!(media_parts(&untouched), media_parts(&bytes));
    let mut doc = SlideDocument::open("Deck.pptx", &untouched).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    doc.version().unwrap();
    let edited = doc.save(Some("Deck.pptx")).unwrap();
    assert!(fallback(&edited).contains("<a:blip r:embed="), "{}", fallback(&edited));
    assert_eq!(media_parts(&edited), media_parts(&bytes));
}

/// Moved, the equation's picture would be out of place: the fallback is its own text again.
#[test]
fn a_moved_equation_writes_its_own_fallback() {
    let mut deck = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &package()).unwrap();
    let slide = Arc::make_mut(&mut deck.slides[0]);
    let equation = slide.shapes.iter_mut().find(|shape| shape.name == "Equation").unwrap();
    equation.xfrm.as_mut().unwrap().x += 10.0;
    let written = fallback(&kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap());
    assert!(!written.contains("<a:blip") && written.contains("<p:txBody>"), "{written}");
}
