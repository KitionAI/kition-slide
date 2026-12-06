//! Authored warp adjustments survive inherited bodies and regenerated XML.

use std::io::{Cursor, Read};
use std::sync::Arc;

use std::collections::BTreeMap;

use kition_slide_model::text::{TextBody, Warp};
use kition_slide_model::{Shape, ShapeId, SlideFile, Xfrm};

fn warp(preset: &str, adjust: &[(&str, f64)]) -> Option<Warp> {
    Some(Warp { preset: preset.into(), adjust: adjust.iter().map(|(name, v)| (name.to_string(), *v)).collect() })
}

fn preset(body: &TextBody) -> Option<&str> {
    body.warp.as_ref().map(|w| w.preset.as_str())
}

fn adjust(body: &TextBody) -> BTreeMap<String, f64> {
    body.warp.as_ref().map(|w| w.adjust.clone()).unwrap_or_default()
}

#[test]
fn text_edits_and_regenerated_export_keep_named_warp_adjustments() {
    let mut body = TextBody::plain("Arc label");
    body.warp = warp("textArchUp", &[("adj", 13_500_000.0)]);
    let shape = Shape { id: ShapeId(410), xfrm: Some(Xfrm::new(20.0, 30.0, 200.0, 60.0)), text: Some(body), text_box: true, ..Default::default() };
    let mut p = SlideFile::default();
    Arc::make_mut(&mut p.slides[0]).shapes = vec![shape];
    let mut p = kition_slide_pptx::import(&kition_slide_pptx::export(&p).unwrap()).unwrap();
    let text = Arc::make_mut(&mut p.slides[0]).shapes[0].text.as_mut().unwrap();
    assert_eq!(adjust(text), BTreeMap::from([("adj".to_string(), 13_500_000.0)]));
    text.paragraphs[0].runs[0].text = "Edited arc label".into();
    text.warp.as_mut().unwrap().adjust.insert("adj".to_string(), 12_000_000.0);
    let bytes = kition_slide_pptx::export(&p).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut xml = String::new();
    archive.by_name("ppt/slides/slide1.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains("Edited arc label"));
    assert!(xml.contains("val 12000000"));
    assert!(!xml.contains("val 13500000"));
    let back = kition_slide_pptx::import(&bytes).unwrap();
    let body = back.slides[0].shapes[0].text.as_ref().unwrap();
    assert_eq!(preset(body), Some("textArchUp"));
    assert_eq!(adjust(body), BTreeMap::from([("adj".to_string(), 12_000_000.0)]));
}

#[test]
fn local_warp_and_explicit_empty_adjustments_block_parent_adjustments() {
    let parent = TextBody { warp: warp("textArchUp", &[("adj", 12_000_000.0)]), ..Default::default() };
    let mut inherited = TextBody::default();
    inherited.inherit(&parent);
    assert_eq!(inherited.warp, parent.warp);
    assert_eq!(adjust(&inherited), adjust(&parent));
    for name in ["textArchDown", "textPlain", "textNoShape"] {
        let mut local = TextBody { warp: warp(name, &[]), ..Default::default() };
        local.inherit(&parent);
        assert_eq!(preset(&local), Some(name));
        assert!(adjust(&local).is_empty());
    }
    let old: TextBody = serde_json::from_str(r#"{"warp":{"preset":"textArchUp"}}"#).unwrap();
    assert!(adjust(&old).is_empty());
    let restored: TextBody = serde_json::from_slice(&serde_json::to_vec(&parent).unwrap()).unwrap();
    assert_eq!(adjust(&restored), adjust(&parent));
}

#[test]
fn explicit_no_shape_import_and_regeneration_block_inherited_arc() {
    let mut body = TextBody::plain("Ordinary local text");
    body.warp = warp("textNoShape", &[]);
    let shape = Shape { id: ShapeId(411), text: Some(body), text_box: true, ..Default::default() };
    let mut p = SlideFile::default();
    Arc::make_mut(&mut p.slides[0]).shapes = vec![shape];
    let bytes = kition_slide_pptx::export(&p).unwrap();
    let mut imported = kition_slide_pptx::import(&bytes).unwrap();
    let local = Arc::make_mut(&mut imported.slides[0]).shapes[0].text.as_mut().unwrap();
    assert_eq!(preset(local), Some("textNoShape"));
    let parent = TextBody { warp: warp("textArchUp", &[("adj", 12_000_000.0)]), ..Default::default() };
    local.inherit(&parent);
    assert_eq!(preset(local), Some("textNoShape"));
    assert!(adjust(local).is_empty());
    local.paragraphs[0].runs[0].text = "Edited ordinary local text".into();
    let bytes = kition_slide_pptx::export(&imported).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut xml = String::new();
    archive.by_name("ppt/slides/slide1.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains("Edited ordinary local text"));
    assert!(xml.contains("prst=\"textNoShape\""));
    let restored = kition_slide_pptx::import(&bytes).unwrap();
    let body = restored.slides[0].shapes[0].text.as_ref().unwrap();
    assert_eq!(preset(body), Some("textNoShape"));
    assert!(adjust(body).is_empty());
}
