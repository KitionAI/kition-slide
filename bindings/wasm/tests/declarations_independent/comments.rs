//! Blind projections of review.rs::find_thread (a thread by its id, `thread:<KDM object id>`, on
//! any slide). These compare resolution only, not the complete field/editor-state read set.
use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

struct Projection {
    command: &'static str,
    params: Value,
}

fn projections() -> (SlideDocument, Vec<Projection>) {
    let mut doc = SlideDocument::create("Comment-read.pptx", 960, 540).unwrap();
    let mut threads = Vec::new();
    for slide in 0..3 {
        if slide > 0 {
            doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
        }
        let page = doc.execute("slide.inspect", json!({"index": slide})).unwrap()["id"].clone();
        for index in 0..2 {
            let added = doc.execute("comment.add", json!({"anchor": {"page": page}, "body": format!("{slide}:{index}"), "name": "Reader"})).unwrap();
            assert!(added["id"].as_str().is_some_and(|id| id.starts_with("thread:")), "a thread's id is thread:<id>: {added}");
            threads.push(added["id"].clone());
        }
    }
    doc.execute("slide.go", json!({"index": 2})).unwrap();
    let slides = doc.execute("file.inspect", json!({})).unwrap()["slides"].clone();
    let derived = doc.derived(&[json!("slide-file")], &["commentOrder".into()]).unwrap();
    // The order holds the threads' KDM objects (their ids less `thread:`).
    let object = |thread: &Value| json!(thread.as_str().unwrap().trim_start_matches("thread:"));
    let expected_order = json!({
        (slides[0]["id"].as_str().unwrap()): [object(&threads[0]), object(&threads[1])],
        (slides[1]["id"].as_str().unwrap()): [object(&threads[2]), object(&threads[3])],
        (slides[2]["id"].as_str().unwrap()): [object(&threads[4]), object(&threads[5])]
    });
    assert_eq!(derived.len(), 1);
    assert_eq!(derived[0].id, json!("slide-file"));
    assert_eq!(derived[0].values.get("commentOrder"), Some(&expected_order));
    let head = doc.execute("comment.list", json!({})).unwrap()["threads"][1]["comments"][0]["id"].clone();
    let mut rows = Vec::new();
    for command in ["comment.reply", "comment.edit", "comment.delete", "comment.resolve", "comment.move"] {
        // review.rs (find_thread, find_comment) searches the whole deck for the id.
        let id = if command == "comment.edit" { &head } else { &threads[1] };
        rows.push(Projection { command, params: json!({"id": id}) });
    }
    (doc, rows)
}

#[test]
fn comment_resolution_matches_blind_handler_projections() {
    let (doc, rows) = projections();
    let mut differing = std::collections::BTreeSet::new();
    for row in &rows {
        let under = doc.under(row.command, &row.params).unwrap().unwrap_or_default();
        // A thread named by its id is held by its premises alone: no place, no window.
        if !under.objects.is_empty() || !under.within.is_empty() {
            differing.insert(row.command);
            eprintln!("{} {}: objects {:?}, windows {:?}", row.command, row.params, under.objects, under.within);
        }
    }
    eprintln!("comment resolution: {} projections / 5 measured commands (196 writes overall); {} differing", rows.len(), differing.len());
    assert!(differing.is_empty(), "comment resolution regressed: {differing:?}");
    assert_eq!(rows.len(), 5);
    assert_eq!(doc.commands().iter().filter(|command| command.mutates).count(), 196);
}
