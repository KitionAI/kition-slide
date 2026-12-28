use kition_slide_engine::Session;
use serde_json::json;

#[test]
fn mixed_line_endings_keep_empty_paragraphs() {
    let mut s = Session::with_new();
    let text = "one\r\n\rtwo\nthree\r";
    s.execute("slide.new", &json!({"title": text, "body": text})).unwrap();
    s.execute("slide.notes", &json!({"text": text})).unwrap();
    s.execute("slide.headerFooter", &json!({"date":true, "dateText":"Date", "footerText":"Footer"})).unwrap();
    s.execute("slide.headerFooter", &json!({"dateText": text, "footerText": text})).unwrap();
    s.execute("shape.insert", &json!({"preset": "rect", "text": text})).unwrap();
    for cmd in ["textBox.insert", "artText.insert"] {
        s.execute(cmd, &json!({"text": text})).unwrap();
    }
    let deck = &s.doc().unwrap().doc;
    let back = kition_slide_pptx::import(&kition_slide_pptx::export(deck).unwrap()).unwrap();
    for slide in [&deck.slides[1], &back.slides[1]] {
        let bodies: Vec<_> = slide.shapes.iter().filter_map(|shape| shape.text.as_ref()).filter(|t| !t.is_empty()).collect();
        assert_eq!(bodies.len(), 7);
        for body in bodies.into_iter().chain([&slide.notes]) {
            assert_eq!(body.text(), "one\n\ntwo\nthree\n");
            assert_eq!(body.paragraphs.len(), 5);
        }
    }
}

#[test]
fn notes_can_hold_just_line_breaks() {
    let mut s = Session::with_new();
    s.execute("slide.notes", &json!({"text": "\r\n\r"})).unwrap();
    let bytes = kition_slide_pptx::export(&s.doc().unwrap().doc).unwrap();
    assert_eq!(kition_slide_pptx::import(&bytes).unwrap().slides[0].notes_text(), "\n\n");
}

#[test]
fn excess_lines_are_refused_before_the_edit() {
    let mut s = Session::with_new();
    let text = "\r".repeat(kition_slide_pptx::MAX_PARAGRAPHS);
    for (cmd, params) in [
        ("slide.new", json!({"title": text})),
        ("slide.new", json!({"body": text})),
        ("slide.notes", json!({"text": text})),
        ("slide.headerFooter", json!({"footerText": text})),
        ("slide.headerFooter", json!({"dateText": text})),
        ("shape.insert", json!({"preset": "rect", "text": text})),
        ("textBox.insert", json!({"text": text})),
        ("artText.insert", json!({"text": text})),
        ("smartGraphic.insert", json!({"items": ["ok", text]})),
    ] {
        let why = s.execute(cmd, &params).unwrap_err().to_string();
        assert!(why.contains("100001") && why.contains("100000"), "{why}");
        assert_eq!(s.doc().unwrap().doc.slides.len(), 1);
    }
}
