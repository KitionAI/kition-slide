//! A deck read from a file is the deck its premise plan reads (regressions/issue-theme-font-codes):
//! a run that sets a script in a theme font by DrawingML's code, in its own script's element
//! (`<a:ea typeface="+mn-ea"/>`) or in another's (`<a:cs typeface="+mn-ea"/>`,
//! `<a:latin typeface="+mj-ea"/>`, as real decks write them), and a slide whose file id the
//! masters' and layouts' own ids would take, open in the copy a multi-step run checks its later
//! steps on; a saved file keeps every code where it was.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Read;
use std::sync::Arc;

use kition_kit::KitDocument;
use kition_kit::session::model::Exchange;
use kition_slide_engine::Origin;
use kition_slide_engine::cmd::file::{open_slide_file, save_bytes};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

fn agent() -> Origin {
    Origin::agent("agent:test")
}

/// The slides' XML of a saved `.pptx`, in part order.
fn slides_xml(pptx: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(pptx)).unwrap();
    let mut names: Vec<String> = zip.file_names().filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml")).map(String::from).collect();
    names.sort();
    let mut all = String::new();
    for name in names {
        zip.by_name(&name).unwrap().read_to_string(&mut all).unwrap();
    }
    all
}

/// The run properties (`<a:rPr …>…</a:rPr>`) of the run whose text is `text`.
fn run_props(xml: &str, text: &str) -> String {
    let at = xml.find(&format!("<a:t>{text}</a:t>")).unwrap_or_else(|| panic!("no run `{text}` in {xml}"));
    let start = xml[..at].rfind("<a:rPr").unwrap();
    xml[start..at].to_string()
}

/// A deck whose slide holds two text boxes, `Edited` and `Untouched`, each run setting every script
/// in a theme font by its code: `Edited` the East Asian heading font for Latin text, its own for
/// East Asian and complex script text and the East Asian body font for symbols; `Untouched` its
/// own body fonts for Latin and East Asian text and the East Asian body font for complex script
/// text and the Latin one for symbols.
fn deck_with_theme_font_codes() -> Vec<u8> {
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    for (x, text) in [(100, "Edited"), (500, "Untouched")] {
        doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": x, "y": 200, "width": 300, "height": 80}, "text": text })).unwrap();
    }
    let mut file = open_slide_file("Deck.kslide", &doc.save(None).unwrap()).unwrap();
    let slide = Arc::make_mut(&mut file.slides[0]);
    for shape in &mut slide.shapes {
        for paragraph in shape.text.iter_mut().flat_map(|body| body.paragraphs.iter_mut()) {
            for run in &mut paragraph.runs {
                let [latin, east_asian, complex_script, symbol] = match run.text.as_str() {
                    "Edited" => ["+mj-ea", "+mj-ea", "+mn-cs", "+mn-ea"],
                    "Untouched" => ["+mn-lt", "+mn-ea", "+mn-ea", "+mn-lt"],
                    _ => continue,
                };
                run.props.font_family = Some(latin.into());
                run.props.font_family_east_asian = Some(east_asian.into());
                run.props.font_family_complex_script = Some(complex_script.into());
                run.props.font_family_symbol = Some(symbol.into());
            }
        }
    }
    save_bytes(&file, "pptx").unwrap()
}

/// The tool id of the shape whose text is `text`, on slide 1.
fn shape_with(doc: &mut SlideDocument, text: &str) -> Value {
    let slide = doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap();
    slide["shapes"].as_array().unwrap().iter().find(|shape| shape["text"] == text).unwrap_or_else(|| panic!("no `{text}` in {slide}"))["toolId"]
        .clone()
}

#[test]
fn a_multi_step_run_on_runs_with_theme_font_codes_plans_and_saves_the_codes() {
    let bytes = deck_with_theme_font_codes();
    let before = slides_xml(&bytes);
    for element in [
        r#"<a:latin typeface="+mj-ea"/>"#,
        r#"<a:ea typeface="+mj-ea"/>"#,
        r#"<a:cs typeface="+mn-cs"/>"#,
        r#"<a:sym typeface="+mn-ea"/>"#,
        r#"<a:latin typeface="+mn-lt"/>"#,
        r#"<a:ea typeface="+mn-ea"/>"#,
        r#"<a:cs typeface="+mn-ea"/>"#,
        r#"<a:sym typeface="+mn-lt"/>"#,
    ] {
        assert!(before.contains(element), "the deck writes {element}: {before}");
    }
    let mut doc = SlideDocument::open("Deck.pptx", &bytes).unwrap();
    let (edited, untouched) = (shape_with(&mut doc, "Edited"), shape_with(&mut doc, "Untouched"));
    let steps = [
        ("drawing.text", json!({ "ids": [edited], "text": {"paragraphs": [{"runs": [{"text": "Changed"}]}]} })),
        ("drawing.transform", json!({ "ids": [untouched], "dx": 1 })),
    ];
    // The premise plan of a run of several steps: the deck as its KDM state holds it, opened again.
    // Refused before: "a theme font is `themeFont…`: `major` or `minor`, not the font family `+mj-ea`".
    Exchange::new().kdm_state(&mut doc).unwrap();
    let mut plan = doc.fork_for_premises().unwrap_or_else(|error| panic!("the plan opens the deck: {error}"));
    for (command, params) in &steps {
        plan.execute_as(command, params.clone(), &agent()).unwrap_or_else(|error| panic!("{command} in the plan: {error:?}"));
    }
    // The same steps on the deck, saved: the untouched run keeps its properties byte for byte, and
    // the edited one the properties it had.
    for (command, params) in &steps {
        doc.execute_as(command, params.clone(), &agent()).unwrap();
    }
    let after = slides_xml(&doc.save(Some("Deck.pptx")).unwrap());
    assert_eq!(run_props(&after, "Untouched"), run_props(&before, "Untouched"));
    assert_eq!(run_props(&after, "Changed"), run_props(&before, "Edited"));

    // drawing.describe reads the codes as the stored words, and drawing.text takes them back as
    // they were read: the file is unchanged.
    let mut doc = SlideDocument::open("Deck.pptx", &bytes).unwrap();
    for (name, word) in [("Untouched", "minor"), ("Edited", "majorEastAsian")] {
        let id = shape_with(&mut doc, name);
        let described = doc.execute_as("drawing.describe", json!({ "ids": [id] }), &agent()).unwrap();
        let text = described["objects"][0]["text"].clone();
        assert!(!text.to_string().contains("+m"), "no code in the stored form: {text}");
        assert_eq!(text["paragraphs"][0]["runs"][0]["themeFont"], word, "{text}");
        doc.execute_as("drawing.text", json!({ "ids": [id], "text": text }), &agent()).unwrap();
    }
    let again = slides_xml(&doc.save(Some("Deck.pptx")).unwrap());
    assert_eq!(run_props(&again, "Untouched"), run_props(&before, "Untouched"));
    assert_eq!(run_props(&again, "Edited"), run_props(&before, "Edited"));
    // A theme font's code is no font family.
    let id = shape_with(&mut doc, "Untouched");
    let refused = doc
        .execute_as(
            "drawing.text",
            json!({ "ids": [id], "text": {"paragraphs": [{"runs": [{"text": "Untouched", "fontFamily": "+mn-lt"}]}]} }),
            &agent(),
        )
        .unwrap_err();
    assert!(refused.contains("themeFont"), "{refused}");
}

/// A slide keeps its file id in the plan's copy when the masters' and layouts' fresh ids and their
/// shapes' numbers fill every id below it. Refused before: "no slide has id 256".
#[test]
fn a_slide_keeps_its_id_in_the_plan_when_the_layouts_number_every_id_below_it() {
    let mut doc = SlideDocument::create("Ids.kslide", 960, 540).unwrap();
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": {"x": 10, "y": 10, "width": 20, "height": 20} })).unwrap();
    doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
    let mut file = open_slide_file("Ids.kslide", &doc.save(None).unwrap()).unwrap();
    let rect = file.slides[0].shapes.iter().find(|shape| shape.ph.is_none()).unwrap().clone();
    let master = Arc::make_mut(&mut file.masters[0]);
    let taken: Vec<u32> = master.shapes.iter().chain(master.layouts.iter().flat_map(|layout| layout.shapes.iter())).map(|shape| shape.id.0).collect();
    for n in (2..256).filter(|n| !taken.contains(n)) {
        let mut shape = rect.clone();
        shape.id = kition_slide_model::ShapeId(n);
        shape.identity = String::new();
        shape.name = format!("Mark {n}");
        master.layouts[0].shapes.push(shape);
    }
    for (slide, id) in file.slides.iter_mut().zip([256, 257]) {
        Arc::make_mut(slide).id = kition_slide_model::SlideId(id);
    }
    let bytes = save_bytes(&file, "pptx").unwrap();

    let mut doc = SlideDocument::open("Ids.pptx", &bytes).unwrap();
    let ids = |doc: &mut SlideDocument| -> Vec<Value> {
        (0..2).map(|index| doc.execute("slide.inspect", json!({ "index": index, "select": false })).unwrap()["id"].clone()).collect()
    };
    assert_eq!(ids(&mut doc), [json!("slide:256"), json!("slide:257")], "the file's ids");
    Exchange::new().kdm_state(&mut doc).unwrap();
    let mut plan = doc.fork_for_premises().unwrap();
    assert_eq!(ids(&mut plan), ids(&mut doc), "the plan's slides are the deck's");
    let shape = shape_on(&mut plan);
    plan.execute_as("drawing.transform", json!({ "ids": [shape], "dx": 1 }), &agent()).unwrap();
}

/// The tool id of slide 1's first shape.
fn shape_on(doc: &mut SlideDocument) -> Value {
    let slide = doc.execute("slide.inspect", json!({ "index": 0, "select": false })).unwrap();
    slide["shapes"][0]["toolId"].clone()
}
