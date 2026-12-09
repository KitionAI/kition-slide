#![allow(clippy::unwrap_used)]
use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};
use std::{fs, path::Path};

#[test]
fn narrow_flow_and_extension_table_export() {
    check_pages("issue-narrow-card-wrap", &["flow", "table"]);
}

#[test]
fn cjk_flow_export() {
    check_pages("issue-cjk-typesetting", &["flow"]);
}

#[test]
fn body_stepup_export() {
    check_pages("issue-body-stepup", &["flow"]);
}

#[test]
fn closing_action_orphan_export() {
    check_pages("issue-closing-action-orphan", &["closing"]);
}

#[test]
fn statement_margin_export() {
    check_pages("issue-kpi-margin", &["kpi"]);
}

fn check_pages(case_name: &str, names: &[&str]) {
    kition_slide_fonts::no_system_fonts();
    let case = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cases/regressions").join(case_name);
    let pages: Vec<Value> = serde_json::from_slice(&fs::read(case.join("input/pages.json")).unwrap()).unwrap();
    let mut doc = SlideDocument::create("Wrap.pptx", 960, 540).unwrap();
    doc.execute("theme.set", json!({"name":"Soundings"})).unwrap();
    doc.execute("slide.new", json!({"layout":"blank"})).unwrap();
    for (index, (page, name)) in pages.iter().zip(names).enumerate() {
        let at = index + 2;
        doc.execute("slide.new", json!({"layout":"blank","at":at + 1,"page":page})).unwrap();
        doc = SlideDocument::open("Wrap.pptx", &doc.save(None).unwrap()).unwrap();
        let result = doc.execute("file.export", json!({"format":"png","pages":(at+1).to_string(),"scale":1})).unwrap();
        let bytes = kition_slide_engine::cmd::base64_decode(result["data"].as_str().unwrap()).unwrap();
        let path = case.join(format!("expected/{name}.png"));
        if std::env::var_os("KITION_WRITE_COMPONENTS").is_some() {
            fs::write(&path, &bytes).unwrap();
        }
        let actual = image::load_from_memory(&bytes).unwrap().to_rgba8();
        let expected = image::open(path).unwrap().to_rgba8();
        assert_eq!(actual.dimensions(), expected.dimensions());
        let different = actual.pixels().zip(expected.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 2)).count();
        assert!(different < 100, "{name} differs at {different} pixels");
    }
}
