#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::json;

#[test]
fn detect_card_defects() {
    let mut doc = SlideDocument::create("Review.pptx", 960, 540).unwrap();
    doc.execute("slide.new", json!({"layout":"blank"})).unwrap();
    doc.execute("slide.background", json!({"color":{"rgb": "#222222"}})).unwrap();
    doc.execute("drawing.insert",json!({"kind":"shape","fill":{"color": {"rgb": "#FFFFFF"}},"frame":{"x":50,"y":130,"width":350,"height":260},"text": {"paragraphs":[{"align":"center","runs":[{"text":"One short line","fontSize":18}]},{"align":"center","runs":[{"text":"Another line","fontSize":18}]}]}})).unwrap();
    doc.execute("textBox.insert", json!({"frame":{"x": 48, "y": 490, "width": 864, "height": 26},"text":"Estuary Lab                  /  02"}))
        .unwrap();
    let findings = doc.check();
    let second = doc.execute("file.inspect", json!({})).unwrap()["slides"][1]["id"].as_str().map(str::to_owned);
    assert!(findings.iter().any(|d| d.code == "slide.card-empty-fill" && d.message.contains("card is mostly empty")));
    for code in ["card-empty-fill", "card-centered-body", "footer-position", "background-change"] {
        assert!(findings.iter().any(|d| d.code == format!("slide.{code}") && d.target.part == second), "{code}: {findings:?}");
    }
}

#[test]
fn editable_component_pages() {
    let mut doc = SlideDocument::create("Review.pptx", 960, 540).unwrap();
    doc.execute("theme.set", json!({"name":"Soundings"})).unwrap();
    let pair = json!([{"label":"IN","title":"Field notes","text":"Gather observations at the dock."},{"label":"OUT","title":"Tide report","text":"Share the next safe crossing."}]);
    for (i, kind) in ["hero", "section", "cards", "flow", "comparison", "table", "kpi", "quote", "closing"].iter().enumerate() {
        let mut page = json!({"component":kind,"title":"Reading the tide","brand":"Estuary Lab","eyebrow":"FIELD STUDY","body":"A clearer window for the next crossing."});
        match *kind {
            "cards" | "flow" | "comparison" | "hero" => page["items"] = pair.clone(),
            "table" => page["rows"] = json!([["Site", "Window"], ["North inlet", "Morning"], ["East pier", "Afternoon"]]),
            "kpi" => page["value"] = json!("42%"),
            "quote" => page["attribution"] = json!("Field team"),
            "closing" => {
                page["action"] = json!("Record the next reading");
                page["items"] = json!([{"title":"North inlet","text":"Meet at the tide gauge."}]);
            }
            _ => (),
        }
        if i == 0 {
            doc.execute("slide.layout", json!({"layout":"blank","page":page})).unwrap();
        } else {
            doc.execute("slide.new", json!({"layout":"blank","at":i + 1,"page":page})).unwrap();
        }
        doc = SlideDocument::open("Review.pptx", &doc.save(None).unwrap()).unwrap();
        let png = doc.execute("file.export", json!({"format":"png","pages":(i + 1).to_string(),"scale":1})).unwrap();
        let bytes = kition_slide_engine::cmd::base64_decode(png["data"].as_str().unwrap()).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cases/slide.agent.components/editable-pages/expected");
        let path = dir.join(format!("{kind}.png"));
        if std::env::var_os("KITION_WRITE_COMPONENTS").is_some() {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(&path, &bytes).unwrap();
        }
        let actual = image::load_from_memory(&bytes).unwrap().to_rgba8();
        let expected = image::open(path).unwrap().to_rgba8();
        assert_eq!(actual.dimensions(), expected.dimensions());
        let different = actual.pixels().zip(expected.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 2)).count();
        assert!(different < 2600, "{kind}: {different} changed pixels");
    }
    assert!(
        doc.check().iter().all(|d| ![
            "slide.text-overflow",
            "slide.body-underuse",
            "slide.card-empty-fill",
            "slide.footer-position",
            "slide.background-change"
        ]
        .contains(&d.code.as_str())),
        "{:?}",
        doc.check()
    );
}

#[test]
fn editable_component_pages_in_linen_keep_their_font_and_layout_identity() {
    let mut doc = SlideDocument::create("Estuary.pptx", 960, 540).unwrap();
    doc.execute("theme.set", json!({"name":"Linen"})).unwrap();
    for (i, count) in [2, 3, 4].into_iter().enumerate() {
        let items = vec![json!({"title":"Tide gauge","text":"Read the level at noon."}); count];
        doc.execute("slide.new", json!({"at":i+2,"layout":"blank","page":{"component":"cards","title":"Field log","items":items}})).unwrap();
    }
    let reopened = SlideDocument::open("Estuary.pptx", &doc.save(None).unwrap()).unwrap();
    let found = reopened.check();
    assert!(found.iter().any(|d| d.code == "slide.repeated-layout"));
    assert!(found.iter().all(|d| d.code != "slide.font-substituted" && d.code != "slide.background-change"), "{found:?}");
}
