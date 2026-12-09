//! `text.set` keeps each paragraph's end-mark properties (font, size, colour of an empty
//! paragraph's caret and of the last line's height), so setting a text and setting it back leaves
//! the paragraph and the box as they were.
use kition_slide_engine::Session;
use kition_slide_model::ShapeId;
use kition_slide_model::text::RunProps;
use serde_json::json;

fn paragraph_end(s: &Session, id: ShapeId) -> (RunProps, f64) {
    let shape = s.doc().unwrap().shape(id).unwrap().clone();
    (shape.text.unwrap().paragraphs[0].end_props.clone(), shape.xfrm.unwrap().height)
}

#[test]
fn end_props_survive_setting_the_text_and_setting_it_back() {
    let mut s = Session::with_new();
    let text = "这里是一段副标题或者英文标题";
    let id = s.execute("textBox.insert", &json!({ "frame": {"x": 60, "y": 60, "width": 700, "height": 40}, "text": text })).unwrap()["id"]
        .as_u64()
        .unwrap();
    let id = ShapeId(id as u32);
    let end = RunProps { font_family: Some("Inter".into()), font_size: Some(40.0), ..Default::default() };
    s.edit(|doc, sel| {
        let shapes = kition_slide_engine::shapes_mut(doc, sel).unwrap();
        let shape = shapes.iter_mut().find(|sh| sh.id == id).unwrap();
        let body = shape.text.as_mut().unwrap();
        body.paragraphs[0].end_props = end.clone();
        for run in &mut body.paragraphs[0].runs {
            run.props.font_size = Some(40.0);
        }
        Ok(())
    })
    .unwrap();
    s.execute("text.set", &json!({ "id": id.0, "text": text })).unwrap();
    let before = paragraph_end(&s, id);
    assert_eq!(before.0, end, "text.set keeps the end mark");
    s.execute("text.set", &json!({ "id": id.0, "text": "x" })).unwrap();
    assert_eq!(paragraph_end(&s, id).0, end);
    s.execute("text.set", &json!({ "id": id.0, "text": text })).unwrap();
    assert_eq!(paragraph_end(&s, id), before, "set back, the paragraph and the box are as they were");
    // A second paragraph takes the last paragraph's end mark.
    s.execute("text.set", &json!({ "id": id.0, "text": "one\ntwo" })).unwrap();
    let shape = s.doc().unwrap().shape(id).unwrap().clone();
    assert_eq!(shape.text.unwrap().paragraphs[1].end_props, end);
}
