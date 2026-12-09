//! Embedded fonts in a `.pptx`: a font the deck embeds is written as an uncompressed Embedded
//! OpenType part named in `p:embeddedFontLst`, read back as the same font, and written once however
//! often the file is read and written; the parts of a list the file was read with (compressed
//! fonts the writer does not decode) are written back byte for byte beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::Read;

use kition_slide_model::{SlideFile, defaults};

const HACK: &[u8] = include_bytes!("../../../../assets/fonts/Hack-Regular.ttf");

/// Every part of a package, by name.
fn parts(pptx: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(pptx)).unwrap();
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        out.push((file.name().to_owned(), data));
    }
    out
}

fn part(pptx: &[u8], name: &str) -> Vec<u8> {
    parts(pptx).into_iter().find(|(n, _)| n == name).map(|(_, d)| d).unwrap_or_else(|| panic!("no part {name}"))
}

fn font_parts(pptx: &[u8]) -> Vec<(String, Vec<u8>)> {
    parts(pptx).into_iter().filter(|(n, _)| n.starts_with("ppt/fonts/")).collect()
}

fn fonts(p: &SlideFile) -> Vec<(String, Vec<u8>)> {
    p.embedded_fonts.iter().map(|(family, media)| (family.clone(), p.media(*media).unwrap().data.to_vec())).collect()
}

fn with_hack() -> SlideFile {
    let mut p = defaults::new_slide_file(None);
    let media = p.add_media("Hack-Regular.ttf", "font/ttf", HACK.to_vec());
    p.embedded_fonts.push(("Hack".into(), media));
    p
}

#[test]
fn an_embedded_font_is_written_as_uncompressed_eot_and_read_back() {
    let pptx = kition_slide_pptx::export(&with_hack()).unwrap();
    let written = font_parts(&pptx);
    assert_eq!(written.len(), 1, "{:?}", written.iter().map(|(n, _)| n).collect::<Vec<_>>());
    let (name, eot) = &written[0];
    assert!(name.ends_with(".fntdata"), "{name}");
    // EOT version 0x00020001, flags 0, the magic number, and the font unchanged at the end.
    assert_eq!(u32::from_le_bytes(eot[0..4].try_into().unwrap()) as usize, eot.len());
    assert_eq!(u32::from_le_bytes(eot[8..12].try_into().unwrap()), 0x0002_0001);
    assert_eq!(u32::from_le_bytes(eot[12..16].try_into().unwrap()), 0);
    assert_eq!(u16::from_le_bytes(eot[34..36].try_into().unwrap()), 0x504C);
    assert!(eot.ends_with(HACK));
    let types = String::from_utf8(part(&pptx, "[Content_Types].xml")).unwrap();
    assert!(types.contains(r#"Extension="fntdata" ContentType="application/x-fontdata""#), "{types}");
    let presentation = String::from_utf8(part(&pptx, "ppt/presentation.xml")).unwrap();
    assert!(presentation.contains(r#"embedTrueTypeFonts="1""#), "{presentation}");
    let list = presentation.find("<p:embeddedFontLst>").expect("the list");
    let (notes, custom) = (presentation.find("<p:notesSz").unwrap(), presentation.find("<p:defaultTextStyle").unwrap());
    assert!(notes < list && list < custom, "the list sits after p:notesSz and before p:defaultTextStyle: {presentation}");
    assert!(presentation.contains(r#"<p:font typeface="Hack" panose=""#), "{presentation}");
    let rels = String::from_utf8(part(&pptx, "ppt/_rels/presentation.xml.rels")).unwrap();
    assert!(rels.contains("relationships/font") && rels.contains(&format!("Target=\"{}\"", name.trim_start_matches("ppt/"))), "{rels}");

    let back = kition_slide_pptx::import(&pptx).unwrap();
    assert_eq!(fonts(&back), vec![("Hack".to_owned(), HACK.to_vec())]);
    // Written and read again: one part, one font, the same bytes.
    let again = kition_slide_pptx::export(&back).unwrap();
    assert_eq!(font_parts(&again), written);
    assert_eq!(fonts(&kition_slide_pptx::import(&again).unwrap()), fonts(&back));
}

/// The list of a file read with a compressed font (EOT flags 0x5, MicroType Express) keeps that
/// part byte for byte, with a font the deck embedded after it beside it, through two cycles.
#[test]
fn kept_compressed_fonts_stay_as_they_were() {
    let mut p = with_hack();
    // An EOT header claiming MicroType Express compression, with bytes no reader here decodes.
    let mut compressed = vec![0u8; 82];
    compressed[0..4].copy_from_slice(&(82u32 + 8).to_le_bytes());
    compressed[4..8].copy_from_slice(&8u32.to_le_bytes());
    compressed[8..12].copy_from_slice(&0x0002_0001u32.to_le_bytes());
    compressed[12..16].copy_from_slice(&5u32.to_le_bytes());
    compressed[34..36].copy_from_slice(&0x504Cu16.to_le_bytes());
    compressed.extend_from_slice(b"MTXDATA!");
    let kept = p.add_media("font1.fntdata", "application/x-fontdata", compressed.clone());
    p.embedded_font_list = Some(
        r#"<p:embeddedFontLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:embeddedFont><p:font typeface="Kept Sans" pitchFamily="34" charset="0"/><p:regular r:id="rId1"/></p:embeddedFont></p:embeddedFontLst>"#.into(),
    );
    p.embedded_font_rels = vec![kition_slide_model::KeptRel {
        id: "rId1".into(),
        rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/font".into(),
        media: kept.key(),
        rels: vec![],
    }];
    let first = kition_slide_pptx::export(&p).unwrap();
    let written = font_parts(&first);
    assert_eq!(written.len(), 2);
    assert!(written.iter().any(|(_, data)| *data == compressed), "the compressed part is written back as it was");
    let presentation = String::from_utf8(part(&first, "ppt/presentation.xml")).unwrap();
    let kept_at = presentation.find(r#"typeface="Kept Sans" pitchFamily="34" charset="0""#).expect("the kept entry as it was");
    assert!(kept_at < presentation.find(r#"typeface="Hack""#).unwrap(), "the deck's font after the kept ones");

    let back = kition_slide_pptx::import(&first).unwrap();
    assert_eq!(fonts(&back), vec![("Hack".to_owned(), HACK.to_vec())], "only the uncompressed font is read as a font");
    let second = kition_slide_pptx::export(&back).unwrap();
    let mut again = font_parts(&second);
    let mut before = written;
    again.sort();
    before.sort();
    assert_eq!(again, before, "no part lost, changed or repeated");
    assert_eq!(String::from_utf8(part(&second, "ppt/presentation.xml")).unwrap().matches("<p:embeddedFont>").count(), 2);
}
