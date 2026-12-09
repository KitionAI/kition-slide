//! The paths a read names are ones `set` writes: a check's `target.path` (the object, or
//! `<object id>.<field>`) and each field `query` answers of an object, written back as read, leave
//! the slides as they were.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::kdm::reread;
use kition_kit::session::model::{Exchange, ReplicaPort};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";

fn state(doc: &mut SlideDocument) -> Value {
    Exchange::new().replica(doc).unwrap().state_json().unwrap()
}

/// The fields `fields` of object `id` (every field when `None`), as `query` answers them.
fn load(doc: &mut SlideDocument, id: &str, fields: Option<&[&str]>) -> serde_json::Map<String, Value> {
    let answer = Exchange::new().batch(doc, &json!({"ops": [], "load": [{"target": id, "fields": fields}]}), true).unwrap();
    answer["loaded"][0]["fields"].as_object().cloned().unwrap_or_else(|| panic!("{id}: {answer}"))
}

/// Writes `value` at `field` of `id` with `set`, and checks the slides did not change.
fn write_back(doc: &mut SlideDocument, id: &str, field: &str, value: &Value) -> Result<(), String> {
    let schema = doc.model_schema();
    let before = state(doc);
    let ops = json!({"ops": [{"op": "set", "target": id, "field": field, "value": value}]});
    Exchange::new().batch(doc, &ops, false).map_err(|e| format!("{id}.{field}: {e:?}"))?;
    let difference = reread::diff_paired(&schema, &before, &state(doc)).to_json();
    for list in ["created", "changed", "moved", "deleted"] {
        if difference[list] != json!([]) {
            return Err(format!("{id}.{field} written as read changes the slides: {difference}"));
        }
    }
    Ok(())
}

fn deck() -> SlideDocument {
    let mut doc = SlideDocument::create("Deck.kslide", 960, 540).unwrap();
    doc.execute("slide.layout", json!({"index": 0, "layout": "blank"})).unwrap();
    doc.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 2000, "y": 40, "width": 100, "height": 80}, "text": "Away"})).unwrap();
    doc.execute("image.insert", json!({"name": "red.png", "data": RED, "frame": {"x": 100, "y": 100, "width": 50, "height": 50}})).unwrap();
    // The picture's alt text is the file name it was inserted with: clear it.
    doc.execute("shape.altText", json!({"altText": ""})).unwrap();
    doc
}

#[test]
fn the_paths_a_check_names_are_written_by_set() {
    let mut doc = deck();
    let found = doc.check();
    let mut fields = Vec::new();
    for diagnostic in &found {
        let Some(path) = diagnostic.target.path.as_deref() else { continue };
        let id = diagnostic
            .target
            .object_id
            .as_ref()
            .and_then(|id| id.as_str())
            .unwrap_or_else(|| panic!("{}: a path names an object id: {path}", diagnostic.code));
        assert!(path == id || path.starts_with(&format!("{id}.")), "{}: `{path}` is `{id}` or `{id}.<field>`", diagnostic.code);
        let Some(field) = path.strip_prefix(&format!("{id}.")) else {
            assert!(!load(&mut doc, id, None).is_empty(), "{}: `{id}` names an object", diagnostic.code);
            continue;
        };
        let value = load(&mut doc, id, Some(&[field])).get(field).cloned().unwrap_or(Value::Null);
        write_back(&mut doc, id, field, &value).unwrap_or_else(|e| panic!("{}: {e}", diagnostic.code));
        fields.push((diagnostic.code.clone(), field.to_owned()));
    }
    for (code, field) in [("slide.off-slide", "frame"), ("slide.missing-alt-text", "altText")] {
        assert!(fields.iter().any(|(c, f)| c == code && f == field), "{code} names `{field}`: {found:?}");
    }
}

/// Every value field `query` answers of a shape, a picture and a slide, written back as read with
/// `set`, leaves the slides as they were; container and owning fields are changed by their own
/// operations, and fields the schema declares read-only are not written: both are left out.
#[test]
fn the_fields_query_answers_are_written_back_by_set() {
    let mut doc = deck();
    let schema = doc.model_schema();
    let inspected = doc.execute("slide.inspect", json!({})).unwrap();
    let mut objects: Vec<(String, &str)> = inspected["shapes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|shape| shape["toolId"].as_str().map(|id| (id.to_owned(), "Shape")))
        .collect();
    assert!(objects.len() >= 2, "{inspected}");
    let slide = inspected["slideId"].as_str().or_else(|| inspected["toolId"].as_str()).map(str::to_owned);
    objects.extend(slide.map(|id| (id, "Slide")));
    let mut refused = Vec::new();
    for (id, ty) in &objects {
        for (field, value) in load(&mut doc, id, None) {
            let Ok(def) = schema.field(ty, &field) else { continue };
            if def.kind.is_container() || def.owning() || def.read_only {
                continue;
            }
            if let Err(e) = write_back(&mut doc, id, &field, &value) {
                refused.push(e);
            }
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}
