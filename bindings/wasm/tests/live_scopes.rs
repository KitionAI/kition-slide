//! The leases Slide asks its host for before an edit, compared as a page-class host compares
//! them (a page conflicts with the objects on it, objects conflict by id), and the presence and
//! places that colour other people's selections, carets and held objects.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

/// Two scopes collide as a page-class host decides it.
fn collide(a: &str, b: &str) -> bool {
    if a == "*" || b == "*" {
        return true;
    }
    let (a, b): (Value, Value) = (serde_json::from_str(a).unwrap(), serde_json::from_str(b).unwrap());
    match (a["type"].as_str(), b["type"].as_str()) {
        (Some("object"), Some("object")) => a["id"] == b["id"],
        (Some("page" | "object"), Some("page" | "object")) => a["page"] == b["page"],
        _ => a == b,
    }
}

fn conflict(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| b.iter().any(|y| collide(x, y)))
}

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    KitDocument::execute(doc, command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// The scopes `command` needs, planned without changing the document.
fn plan(doc: &mut SlideDocument, command: &str, params: Value) -> Vec<String> {
    let version = doc.version().unwrap();
    let (dirty, undo) = (doc.dirty(), doc.can_undo());
    let scopes = doc.collaboration_scopes(&json!({ "command": command, "params": params })).unwrap();
    assert_eq!(doc.version().unwrap(), version, "planning {command} changed the KDM state");
    assert_eq!((doc.dirty(), doc.can_undo()), (dirty, undo), "planning {command} changed the document");
    for scope in &scopes {
        let parsed: Value = serde_json::from_str(scope).unwrap_or_else(|_| panic!("{command}: {scope} is not a JSON scope"));
        assert!(matches!(parsed["type"].as_str(), Some("page" | "object")), "{command}: {scope}");
        assert!(parsed["page"].as_str().is_some_and(|page| !page.is_empty() && page.len() <= 256), "{command}: {scope}");
    }
    scopes
}

fn rect(doc: &mut SlideDocument, x: i64, words: &str) -> Value {
    let id = run(doc, "shape.insert", json!({ "preset": "rect", "frame": {"x": x, "y": 60, "width": 120, "height": 80} }))["id"].clone();
    run(doc, "text.set", json!({ "id": id, "text": words }));
    run(doc, "text.exit", json!({}));
    id
}

/// A deck with a blank first slide holding four shapes and a second blank slide, with its KDM state.
fn deck() -> (SlideDocument, [Value; 4]) {
    let mut doc = SlideDocument::create("Leases.kslide", 960, 540).unwrap();
    run(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let first = run(&mut doc, "file.inspect", json!({}))["slides"][0]["id"].clone();
    run(&mut doc, "slide.delete", json!({ "ids": [first] }));
    let ids = [rect(&mut doc, 40, "one"), rect(&mut doc, 200, "two"), rect(&mut doc, 360, "three"), rect(&mut doc, 520, "four")];
    run(&mut doc, "slide.new", json!({ "layout": "blank" }));
    run(&mut doc, "slide.go", json!({ "index": 0 }));
    doc.version().unwrap();
    (doc, ids)
}

fn object_of(doc: &mut SlideDocument, id: &Value) -> String {
    let selected = run(doc, "presence.selection", json!({}))["objects"].clone();
    run(doc, "edit.select", json!({ "ids": [id] }));
    let object = run(doc, "presence.selection", json!({}))["objects"][0].as_str().map(str::to_owned);
    let ids: Vec<Value> = selected.as_array().cloned().unwrap_or_default();
    run(doc, "edit.deselectAll", json!({}));
    assert!(ids.is_empty(), "object_of is called with nothing selected");
    object.unwrap_or_else(|| panic!("shape {id} has no object"))
}

#[test]
fn live_scopes_an_object_edit_holds_the_object_and_text_input_holds_nothing() {
    let (mut doc, [a, b, ..]) = deck();
    let fill_a = plan(&mut doc, "shape.fill", json!({ "ids": [a], "color": {"rgb": "#ff0000"} }));
    let move_a = plan(&mut doc, "shape.move", json!({ "ids": [a], "dx": 5 }));
    let fill_b = plan(&mut doc, "shape.fill", json!({ "ids": [b], "color": {"rgb": "#00ff00"} }));
    assert!(!fill_a.is_empty(), "restyling a shape holds it");
    let object = object_of(&mut doc, &a);
    assert!(fill_a.iter().any(|scope| scope.contains(&object)), "the shape is held by its durable id: {fill_a:?}");
    assert!(conflict(&fill_a, &move_a), "two edits of one shape exclude each other");
    assert!(!conflict(&fill_a, &fill_b), "edits of two shapes do not: {fill_a:?} {fill_b:?}");
    assert!(conflict(&plan(&mut doc, "shape.delete", json!({ "ids": [a] })), &fill_a), "deleting a shape holds it");
    // Adding a shape, typing, the whole text of a shape and the speaker notes merge: no lease.
    assert_eq!(
        plan(&mut doc, "shape.insert", json!({ "preset": "ellipse", "frame": {"x": 10, "y": 300, "width": 50, "height": 50} })),
        Vec::<String>::new()
    );
    assert_eq!(plan(&mut doc, "slide.notes", json!({ "text": "Say hello" })), Vec::<String>::new());
    assert_eq!(plan(&mut doc, "text.set", json!({ "id": a, "text": "replaced" })), Vec::<String>::new());
    run(&mut doc, "text.edit", json!({ "id": a, "at": [0, 1] }));
    assert_eq!(plan(&mut doc, "text.insert", json!({ "text": "typed" })), Vec::<String>::new());
    assert_eq!(plan(&mut doc, "format.bold", json!({})), Vec::<String>::new(), "formatting typed text merges as marks");
    run(&mut doc, "text.exit", json!({}));
    // Reading, selecting and undoing hold nothing.
    for (command, params) in [("slide.inspect", json!({ "index": 0 })), ("edit.select", json!({ "ids": [b] })), ("edit.undo", json!({}))] {
        assert_eq!(plan(&mut doc, command, params), Vec::<String>::new(), "{command}");
    }
}

#[test]
fn live_scopes_a_group_and_its_members_exclude_each_other_but_siblings_do_not() {
    let (mut doc, [a, b, c, _]) = deck();
    let group = run(&mut doc, "arrange.group", json!({ "ids": [a, b] }))["id"].clone();
    run(&mut doc, "edit.deselectAll", json!({}));
    let move_group = plan(&mut doc, "shape.move", json!({ "ids": [group], "dx": 10 }));
    let fill_a = plan(&mut doc, "shape.fill", json!({ "ids": [a], "color": {"rgb": "#ff0000"} }));
    let fill_b = plan(&mut doc, "shape.fill", json!({ "ids": [b], "color": {"rgb": "#0000ff"} }));
    let fill_c = plan(&mut doc, "shape.fill", json!({ "ids": [c], "color": {"rgb": "#0000ff"} }));
    assert!(conflict(&move_group, &fill_a), "the group excludes its member: {move_group:?} {fill_a:?}");
    assert!(conflict(&fill_b, &move_group), "and the member its group");
    assert!(!conflict(&fill_a, &fill_b), "restyling two members of one group: {fill_a:?} {fill_b:?}");
    assert!(!conflict(&move_group, &fill_c), "a shape outside the group");
    let ungroup = plan(&mut doc, "arrange.ungroup", json!({ "ids": [group] }));
    assert!(conflict(&ungroup, &fill_a), "ungrouping holds the members");
}

#[test]
fn live_scopes_slides_pages_order_and_properties() {
    let (mut doc, [a, b, ..]) = deck();
    let fill_a = plan(&mut doc, "shape.fill", json!({ "ids": [a], "color": {"rgb": "#ff0000"} }));
    // Deleting a slide holds it as a page: no object on it can be edited meanwhile.
    let first = run(&mut doc, "file.inspect", json!({}))["slides"][0]["id"].clone();
    let second = run(&mut doc, "file.inspect", json!({}))["slides"][1]["id"].clone();
    let delete = plan(&mut doc, "slide.delete", json!({ "ids": [first] }));
    assert!(conflict(&delete, &fill_a), "deleting a slide excludes edits on it: {delete:?}");
    let delete_other = plan(&mut doc, "slide.delete", json!({ "ids": [second] }));
    assert!(!conflict(&delete_other, &fill_a), "deleting another slide does not");
    // Adding, duplicating, moving and deleting slides take the deck's slide order.
    let new = plan(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let moved = plan(&mut doc, "slide.move", json!({ "ids": [first], "to": 2 }));
    let duplicate = plan(&mut doc, "slide.duplicate", json!({ "ids": [second] }));
    assert!(!new.is_empty() && conflict(&new, &moved) && conflict(&moved, &duplicate) && conflict(&delete_other, &new), "{new:?} {moved:?}");
    assert!(!conflict(&moved, &fill_a), "moving a slide leaves its objects editable: {moved:?}");
    // A slide's own properties: one property at a time, never its objects.
    let background = plan(&mut doc, "slide.background", json!({ "color": {"rgb": "#eeeeee"}, "id": first }));
    let rename = plan(&mut doc, "slide.rename", json!({ "name": "Kept", "id": first }));
    assert!(conflict(&background, &plan(&mut doc, "slide.background", json!({ "color": {"rgb": "#dddddd"}, "id": first }))));
    assert!(!conflict(&background, &fill_a) && !conflict(&rename, &fill_a) && !conflict(&background, &rename));
    assert!(conflict(&background, &delete), "a deleted slide's properties");
    // Stacking order on a slide is that slide's shape order.
    let front = plan(&mut doc, "arrange.bringToFront", json!({ "ids": [a] }));
    let back = plan(&mut doc, "arrange.sendToBack", json!({ "ids": [b] }));
    assert!(conflict(&front, &back), "two reorders of one slide: {front:?} {back:?}");
    // The theme lives on the master: it conflicts with nothing on the slides.
    let theme = plan(&mut doc, "theme.colors", json!({ "colors": { "accent1": {"rgb": "#112233"} } }));
    assert!(!theme.is_empty() && !conflict(&theme, &fill_a) && !conflict(&theme, &delete), "{theme:?}");
    assert!(conflict(&theme, &plan(&mut doc, "theme.colors", json!({ "colors": { "accent2": {"rgb": "#445566"} } }))));
}

/// A comment command holds the thread it names whoever runs it: the lease is asked for before it is
/// known whether the person or an agent, with comments of its own, changes it.
#[test]
fn live_scopes_a_comment_command_holds_its_thread_whoever_wrote_it() {
    let (mut doc, [a, b, ..]) = deck();
    doc.set_identity("user:ann", "Ann");
    let agent = kition_slide_engine::Origin::agent("person:ann");
    let mine = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [a] }, "body": "Ann's" }))["id"].clone();
    let other = run(&mut doc, "comment.add", json!({ "anchor": { "ids": [b] }, "body": "Another" }))["id"].clone();
    let replied = doc.execute_as("comment.reply", json!({ "id": mine, "body": "The agent's" }), &agent).unwrap()["id"].clone();
    let thread = |id: &Value| id.as_str().unwrap().strip_prefix("thread:").unwrap().to_owned();
    // The agent's own reply, which the person may not change: held as the person's own comments are.
    let edit = plan(&mut doc, "comment.edit", json!({ "id": replied, "body": "The agent's, changed" }));
    assert_eq!(edit.len(), 1, "{edit:?}");
    assert!(edit[0].contains(&thread(&mine)), "the thread the reply is in: {edit:?}");
    doc.execute_as("comment.edit", json!({ "id": replied, "body": "The agent's, changed" }), &agent).unwrap();
    for (command, params) in [
        ("comment.reply", json!({ "id": mine, "body": "More" })),
        ("comment.resolve", json!({ "id": mine })),
        ("comment.move", json!({ "id": mine, "anchor": { "ids": [b] } })),
        ("comment.delete", json!({ "id": replied })),
        ("comment.delete", json!({ "id": mine })),
    ] {
        assert_eq!(plan(&mut doc, command, params), edit, "{command}");
    }
    let every = plan(&mut doc, "comment.delete", json!({ "all": true }));
    assert!(every.len() == 2 && every.contains(&edit[0]) && every.iter().any(|scope| scope.contains(&thread(&other))), "{every:?}");
    // A new thread is nobody's yet, and an id of no comment holds nothing.
    assert_eq!(plan(&mut doc, "comment.add", json!({ "anchor": { "ids": [a] }, "body": "New" })), Vec::<String>::new());
    assert_eq!(plan(&mut doc, "comment.edit", json!({ "id": "comment:none", "body": "x" })), Vec::<String>::new());
    // The thread of a slide that is gone is the deck's.
    let first = run(&mut doc, "file.inspect", json!({}))["slides"][0]["id"].clone();
    run(&mut doc, "slide.delete", json!({ "ids": [first] }));
    let kept = plan(&mut doc, "comment.reply", json!({ "id": mine, "body": "Still here" }));
    assert!(kept.len() == 1 && kept[0].contains(&thread(&mine)) && kept[0].contains("\"deck\""), "{kept:?}");
}

/// Slides that have no KDM state yet have no durable ids: an edit of them holds the whole document.
#[test]
fn live_scopes_slides_without_a_kdm_state_are_held_whole() {
    let mut made = SlideDocument::create("New.pptx", 960, 540).unwrap();
    let shape = rect(&mut made, 40, "one");
    run(&mut made, "comment.add", json!({ "anchor": { "ids": [shape] }, "body": "Here" }));
    // A PowerPoint file opened, which nobody has edited, has no KDM state.
    let mut doc = SlideDocument::open("New.pptx", &made.save(Some("New.pptx")).unwrap()).unwrap();
    let placed = run(&mut doc, "comment.list", json!({}))["threads"][0].clone();
    let (thread, shape) = (placed["id"].clone(), placed["anchor"]["ids"][0].clone());
    assert!(thread.is_string() && shape.is_string(), "{placed}");
    let scopes = |doc: &SlideDocument, request: Value| doc.collaboration_scopes(&request).unwrap();
    for request in [
        json!({ "command": "shape.fill", "params": { "ids": [shape], "color": {"rgb": "#ff0000"} } }),
        json!({ "command": "comment.resolve", "params": { "id": thread } }),
        json!({ "key": "Delete" }),
    ] {
        run(&mut doc, "edit.select", json!({ "ids": [shape] }));
        assert_eq!(scopes(&doc, request.clone()), ["*"], "{request}");
    }
    // Text merges and reading changes nothing, with ids or without.
    assert!(scopes(&doc, json!({ "command": "text.set", "params": { "id": shape, "text": "two" } })).is_empty());
    assert!(scopes(&doc, json!({ "command": "slide.inspect", "params": {} })).is_empty());
    // With its KDM state, what an edit changes has a name.
    doc.version().unwrap();
    let named = scopes(&doc, json!({ "command": "comment.resolve", "params": { "id": thread } }));
    assert!(named.len() == 1 && named[0] != "*", "{named:?}");
}

#[test]
fn live_scopes_presence_and_places_name_durable_objects() {
    let (mut doc, [a, ..]) = deck();
    let object = object_of(&mut doc, &a);
    run(&mut doc, "edit.select", json!({ "ids": [a] }));
    let presence = doc.collaboration_presence();
    assert_eq!(presence["selection"], json!([object]), "{presence}");
    assert!(presence.get("caret").is_none());
    let boxed = doc.collaboration_places(&json!(object));
    assert_eq!(boxed.len(), 1, "{boxed:?}");
    assert_eq!([&boxed[0]["x"], &boxed[0]["y"], &boxed[0]["width"], &boxed[0]["height"]], [&json!(40.0), &json!(60.0), &json!(120.0), &json!(80.0)]);
    // A lease scope places its object; a page scope of the slide shown places the whole slide.
    let scope = plan(&mut doc, "shape.fill", json!({ "ids": [a], "color": {"rgb": "#ff0000"} })).into_iter().find(|s| s.contains(&object)).unwrap();
    assert_eq!(doc.collaboration_places(&json!(scope)), boxed);
    let first = run(&mut doc, "file.inspect", json!({}))["slides"][0]["id"].clone();
    let page =
        plan(&mut doc, "slide.delete", json!({ "ids": [first] })).into_iter().find(|s| s.contains("\"page\"") && !s.contains("\"object\"")).unwrap();
    let whole = doc.collaboration_places(&json!(page));
    assert_eq!([&whole[0]["width"], &whole[0]["height"]], [&json!(960.0), &json!(540.0)], "{whole:?}");
    // Typing: the caret is a position in the paragraph's text, counted in Unicode scalars.
    run(&mut doc, "text.edit", json!({ "id": a, "at": [0, 2] }));
    let presence = doc.collaboration_presence();
    let caret = presence["caret"].clone();
    assert_eq!((caret["field"].as_str(), caret["offset"].as_u64()), (Some("text"), Some(2)), "{presence}");
    let at = doc.collaboration_places(&caret);
    assert_eq!(at.len(), 1, "{at:?}");
    let x = at[0]["x"].as_f64().unwrap();
    assert!((40.0..160.0).contains(&x) && at[0]["height"].as_f64().unwrap() > 0.0, "the caret is inside its shape: {at:?}");
    run(&mut doc, "text.select", json!({ "anchor": [0, 0], "caret": [0, 3] }));
    let range = doc.collaboration_presence()["textRange"].clone();
    assert_eq!((range["anchor"]["offset"].as_u64(), range["focus"]["offset"].as_u64()), (Some(0), Some(3)));
    let tinted = doc.collaboration_places(&range);
    assert!(!tinted.is_empty() && tinted[0]["width"].as_f64().unwrap() > 1.0, "{tinted:?}");
    // An object no longer on the slide shown places nothing.
    assert!(doc.collaboration_places(&json!("not-an-object")).is_empty());
}
