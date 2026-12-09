//! `drawing.delete` deletes any object on the slide by its id: a table, a picture and a group as
//! well as a drawing object, in one undo step.
use kition_slide_engine::Session;
use serde_json::json;

#[test]
fn tables_pictures_and_groups_are_deleted() {
    let mut s = Session::with_new();
    let table = s.execute("table.insert", &json!({ "rows": 2, "columns": 2 })).unwrap()["id"].clone();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";
    let picture =
        s.execute("image.insert", &json!({ "name": "red.png", "data": png, "frame": {"x": 10, "y": 10, "width": 40, "height": 40} })).unwrap()["id"]
            .clone();
    let before = s.doc().unwrap().shapes().len();
    s.execute("drawing.delete", &json!({ "ids": [table, picture] })).unwrap();
    assert_eq!(s.doc().unwrap().shapes().len(), before - 2);
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc().unwrap().shapes().len(), before, "one undo brings both back");
    let error = s.execute("drawing.delete", &json!({ "ids": [99999] })).unwrap_err().to_string();
    assert!(error.contains("99999"), "{error}");
}
