//! A presentation exported as a `.pptx` (`file.export {format: "pptx"}`): the file opens as the same
//! slides, the presentation stays as it is, and the answer's `note` names what the file does not hold
//! (`regressions/issue-export-kslide-as-pptx`). The editor has its own words for each part of the
//! note (`web/src/exportNote.ts`), so the words are asserted here.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use kition_slide_color::Rgba;
use kition_slide_engine::Session;
use kition_slide_engine::cmd::base64_decode;
use kition_slide_engine::cmd::file::{open_slide_file, save_bytes};
use kition_slide_engine::cmd::ink::push_strokes;
use kition_slide_engine::cmd::inspect::slide_tool_id;
use kition_slide_model::{InkTool, Shape, SlideFile, TextBody, ink_stroke};
use serde_json::{Value, json};

const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A `.kslide` of two slides, opened: a text box on the first; a picture, a table and a chart on the second.
fn deck() -> Session {
    let mut made = Session::with_new();
    run(&mut made, "textBox.insert", json!({"text": "Northern lights", "frame": {"x": 40, "y": 400, "width": 300, "height": 40}}));
    run(&mut made, "slide.new", json!({"layout": "blank"}));
    run(&mut made, "image.insert", json!({"name": "red.png", "data": RED, "frame": {"x": 40, "y": 40, "width": 50, "height": 50}}));
    run(&mut made, "table.insert", json!({"data": [["Year", "Nights"], ["2025", "31"]]}));
    run(&mut made, "chart.insert", json!({"kind": "column", "categories": ["A", "B"], "series": [{"name": "S", "values": [1, 2]}]}));
    let bytes = save_bytes(&made.doc().unwrap().doc, "kslide").unwrap();
    let mut s = Session::new();
    s.open_kslide("Aurora.kslide", &bytes, None).unwrap();
    s
}

/// The answer of the export, and the file read.
fn exported(s: &mut Session) -> (Value, SlideFile) {
    let answer = run(s, "file.export", json!({"format": "pptx"}));
    assert_eq!(answer["extension"], "pptx", "{answer}");
    let bytes = base64_decode(answer["data"].as_str().unwrap()).unwrap();
    assert_eq!(answer["bytes"].as_u64().unwrap() as usize, bytes.len());
    (answer, open_slide_file("Aurora.pptx", &bytes).unwrap())
}

/// The kinds of the objects of each slide, with their words.
fn seen(doc: &SlideFile) -> Vec<Vec<(&'static str, String)>> {
    let words = |shape: &Shape| shape.text.as_ref().map(TextBody::text).unwrap_or_default();
    doc.slides.iter().map(|slide| slide.shapes.iter().map(|shape| (shape.kind_name(), words(shape))).collect()).collect()
}

#[test]
fn a_kslide_exported_as_a_pptx_opens_as_the_same_slides() {
    let mut s = deck();
    run(&mut s, "slide.go", json!({"index": 0}));
    run(&mut s, "slide.notes", json!({"text": "Say hello"}));
    let before = s.doc().unwrap();
    let (doc, revision, dirty) = (before.doc.clone(), before.revision, before.is_dirty());
    let (answer, file) = exported(&mut s);
    assert_eq!(seen(&file), seen(&doc));
    assert!(seen(&file)[0].contains(&("textBox", "Northern lights".to_owned())));
    assert_eq!(file.slides[0].notes_text(), "Say hello");
    assert!(answer.get("note").is_none(), "nothing is left out: {answer}");
    let after = s.doc().unwrap();
    assert!(after.doc == doc && (after.revision, after.is_dirty()) == (revision, dirty), "the presentation is as it was");
}

/// A chart part has no elements for a waterfall or a funnel: other programs show columns or bars.
#[test]
fn the_answer_says_which_charts_other_programs_show_as_another() {
    let mut s = deck();
    for (kind, charts, others) in [("waterfall", 2, "1 chart"), ("doughnut", 3, "1 chart"), ("funnel", 4, "2 charts")] {
        run(&mut s, "chart.insert", json!({"kind": kind}));
        let (answer, file) = exported(&mut s);
        let note = format!("The .pptx does not hold the type of {others}: other programs show a column, bar, line, area or doughnut chart.");
        assert_eq!(answer["note"], json!(note), "{kind}");
        assert_eq!(seen(&file).concat().iter().filter(|(kind, _)| *kind == "chart").count(), charts, "{kind}");
    }
}

#[test]
fn the_answer_says_what_a_pptx_does_not_hold() {
    // One of each, then more than one: what the file does not hold is counted.
    for (each, note) in [
        (
            1,
            "The .pptx does not hold 1 comment thread of a deleted slide; the deleted object of 1 comment thread: the comments are on the slide; \
             the account of who wrote 1 comment: the name is there; the pressure of 1 pen stroke; 1 pen dot; the saturation of 1 picture.",
        ),
        (
            2,
            "The .pptx does not hold 2 comment threads of deleted slides; the deleted object of 2 comment threads: the comments are on the slide; \
             the account of who wrote 2 comments: the name is there; the pressure of 2 pen strokes; 2 pen dots; the saturation of 2 pictures.",
        ),
    ] {
        let mut s = deck();
        s.set_identity(Some(("user:ann".into(), "Ann".into())));
        let mut at = 100.0;
        for _ in 0..each {
            // A thread of a slide that is deleted.
            run(&mut s, "slide.new", json!({"layout": "blank"}));
            let page = slide_tool_id(s.doc().unwrap().current_slide().unwrap().id);
            run(&mut s, "comment.add", json!({"anchor": {"page": page}, "body": "Of a slide"}));
            run(&mut s, "slide.delete", json!({"ids": [page]}));
            // A thread of an object that is.
            run(&mut s, "slide.go", json!({"index": 1}));
            let shape = run(&mut s, "shape.insert", json!({"preset": "rect", "frame": {"x": 300, "y": 40, "width": 50, "height": 50}}))["id"].clone();
            run(&mut s, "comment.add", json!({"anchor": {"ids": [shape]}, "body": "Of a shape"}));
            run(&mut s, "edit.delete", json!({"ids": [shape]}));
            let picture = run(&mut s, "image.insert", json!({"name": "red.png", "data": RED}))["id"].clone();
            run(&mut s, "image.adjust", json!({"ids": [picture], "saturation": 0.5}));
            at += 1.0;
            let even = ink_stroke(InkTool::Pen, Rgba::rgb(0, 0, 0), 2.0, vec![[at, 100.0, 1.0], [at, 200.0, 1.0]]);
            let pressed = ink_stroke(InkTool::Pen, Rgba::rgb(0, 0, 0), 2.0, vec![[at, 100.0, 0.4], [at, 200.0, 1.0]]);
            let dot = ink_stroke(InkTool::Pen, Rgba::rgb(0, 0, 0), 2.0, vec![[at, 300.0, 1.0]]);
            push_strokes(&mut s, vec![even, pressed, dot]).unwrap();
        }
        let (answer, file) = exported(&mut s);
        assert_eq!(answer["note"], note);
        let comments = &file.slides[1].comments;
        assert_eq!(comments.len(), each, "a thread of a deleted object is on its slide");
        assert!(comments.iter().all(|thread| thread.author == "Ann" && thread.shape.is_none()), "{comments:?}");
    }
}

#[test]
fn a_pptx_is_the_whole_presentation() {
    let mut s = deck();
    for more in [json!({"pages": "1"}), json!({"scale": 2}), json!({"includeHidden": true}), json!({"textLayer": true}), json!({"quality": 80})] {
        let mut params = more.clone();
        params["format"] = json!("pptx");
        let refused = s.execute("file.export", &params).unwrap_err().to_string();
        assert!(refused.contains("pptx"), "{more}: {refused}");
    }
}
