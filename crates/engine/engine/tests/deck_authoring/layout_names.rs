//! `slide.new` and `slide.layout` take a layout as every read names it (file.inspect's `layouts[].id`,
//! a slide's `layout`): a built-in layout by its type word, a custom one by `layout:<identity>`; both
//! still name it after the deck is saved and opened again. A layout's name and number are not how
//! a layout is named.
use kition_slide_engine::Session;
use kition_slide_engine::cmd::{base64_decode, base64_encode};
use serde_json::{Value, json};

fn layouts(s: &mut Session) -> Vec<Value> {
    s.execute("file.inspect", &json!({})).unwrap()["layouts"].as_array().unwrap().clone()
}

fn reopened(s: &mut Session) -> Session {
    let saved = s.execute("file.saveBytes", &json!({ "format": "pptx" })).unwrap();
    let mut reopened = Session::with_new();
    let data = base64_encode(&base64_decode(saved["data"].as_str().unwrap()).unwrap());
    reopened.execute("file.openBytes", &json!({ "name": "Deck.pptx", "data": data })).unwrap();
    reopened
}

/// The name of the layout of the slide that `slide.new` answered.
fn layout_name(s: &Session, answer: &Value) -> String {
    let doc = &s.doc().unwrap().doc;
    let id = answer["id"].as_str().unwrap();
    let slide = doc.slides.iter().find(|slide| format!("slide:{}", slide.id.0) == id).unwrap();
    doc.layout(slide.layout).unwrap().1.name.clone()
}

#[test]
fn a_layout_read_survives_save_and_reopen() {
    let mut s = Session::with_new();
    let blank = layouts(&mut s).into_iter().find(|l| l["kind"] == "blank").unwrap();
    assert_eq!(blank["id"], "blank", "a built-in layout is read as its type word");
    let name = blank["name"].as_str().unwrap().to_owned();
    // A custom layout is read as its identity.
    s.execute("master.insertLayout", &json!({ "name": "Quote" })).unwrap();
    s.execute("view.closeMaster", &json!({})).unwrap();
    let quote = layouts(&mut s).into_iter().find(|l| l["name"] == "Quote").unwrap();
    let custom = quote["id"].as_str().unwrap().to_owned();
    assert!(custom.starts_with("layout:"), "{quote}");
    let mut reopened = reopened(&mut s);
    let answer = reopened.execute("slide.new", &json!({ "layout": blank["id"] })).unwrap();
    assert_eq!(layout_name(&reopened, &answer), name);
    assert_eq!(reopened.execute("slide.inspect", &json!({})).unwrap()["layout"], "blank");
    reopened.execute("slide.layout", &json!({ "layout": blank["id"], "ids": [answer["id"]] })).unwrap();
    // The custom layout's id read before saving names the same layout after reopening.
    let answer = reopened.execute("slide.new", &json!({ "layout": custom })).unwrap();
    assert_eq!(layout_name(&reopened, &answer), "Quote");
    assert_eq!(reopened.execute("slide.inspect", &json!({})).unwrap()["layout"], custom.as_str());
}

#[test]
fn a_layout_name_or_number_is_refused_with_what_to_give() {
    let mut s = Session::with_new();
    let first = layouts(&mut s)[0]["name"].as_str().unwrap().to_owned();
    let number = s.doc().unwrap().doc.masters[0].layouts[0].id.0;
    for removed in [json!(format!("name:{first}")), json!("name:No such layout"), json!(number)] {
        let error = s.execute("slide.new", &json!({ "layout": removed })).unwrap_err().to_string();
        assert!(error.contains("`layout`") && error.contains("titleAndContent") && error.contains("layout:<identity>"), "{removed}: {error}");
    }
    // A second layout of a type is not the type word's: it is read, and taken, by its identity.
    let second = layouts(&mut s)[1].clone();
    s.execute("master.renameLayout", &json!({ "layout": second["id"], "name": first })).unwrap();
    let both: Vec<Value> = layouts(&mut s).into_iter().filter(|l| l["name"] == first.as_str()).collect();
    assert_eq!(both.len(), 2, "{both:?}");
    assert_ne!(both[0]["id"], both[1]["id"], "two layouts named alike are read by two ids: {both:?}");
}
