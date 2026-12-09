//! `slide.new` and `slide.layout` take a layout's name as file.inspect lists it (`name:<name>`) and
//! its `ref` (`layout:<identity>`), which still name it after the deck is saved and opened again (a
//! layout's id does not); a name two layouts share is refused with both.
use kition_slide_engine::Session;
use kition_slide_engine::cmd::{base64_decode, base64_encode};
use serde_json::{Value, json};

fn layouts(s: &mut Session) -> Vec<Value> {
    s.execute("file.inspect", &json!({})).unwrap()["layouts"].as_array().unwrap().clone()
}

#[test]
fn a_layout_name_survives_save_and_reopen() {
    let mut s = Session::with_new();
    let blank = layouts(&mut s).into_iter().find(|l| l["kind"] == "blank").unwrap();
    let name = blank["name"].as_str().unwrap().to_owned();
    let saved = s.execute("file.saveBytes", &json!({ "format": "pptx" })).unwrap();
    let mut reopened = Session::with_new();
    let data = base64_encode(&base64_decode(saved["data"].as_str().unwrap()).unwrap());
    reopened.execute("file.openBytes", &json!({ "name": "Deck.pptx", "data": data })).unwrap();
    let answer = reopened.execute("slide.new", &json!({ "layout": format!("name:{name}") })).unwrap();
    let index = answer["index"].as_u64().unwrap() as usize;
    let doc = &reopened.doc().unwrap().doc;
    let (_, layout) = doc.layout(doc.slides[index].layout).unwrap();
    assert_eq!(layout.name, name);
    reopened.execute("slide.layout", &json!({ "layout": format!("name:{name}"), "index": index })).unwrap();
    // The ref file.inspect lists before saving names the same layout after reopening.
    let reference = blank["ref"].as_str().unwrap().to_owned();
    let answer = reopened.execute("slide.new", &json!({ "layout": reference })).unwrap();
    let doc = &reopened.doc().unwrap().doc;
    let (_, layout) = doc.layout(doc.slides[answer["index"].as_u64().unwrap() as usize].layout).unwrap();
    assert_eq!(layout.name, name);
}

#[test]
fn an_unknown_or_shared_name_is_refused_with_what_to_give() {
    let mut s = Session::with_new();
    let error = s.execute("slide.new", &json!({ "layout": "name:No such layout" })).unwrap_err().to_string();
    assert!(error.contains("name:<name>") && error.contains("only while the file is open"), "{error}");
    // Two layouts named alike.
    let first = layouts(&mut s)[0]["name"].as_str().unwrap().to_owned();
    let second_id = layouts(&mut s)[1]["id"].clone();
    s.execute("master.renameLayout", &json!({ "layout": second_id, "name": first })).unwrap();
    let error = s.execute("slide.new", &json!({ "layout": format!("name:{first}") })).unwrap_err().to_string();
    assert!(error.contains("names 2 layouts") && error.contains(&format!("id {second_id}")), "{error}");
}
