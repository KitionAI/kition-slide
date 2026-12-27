//! A person selects something and comments on exactly that (comments-by-hand, rules H1-H10): the
//! engine's side of the editor's New Comment. `comment.anchor` gives the selection's place when New
//! Comment is pressed (the selected words, the word a caret is in, the selected shapes, a point),
//! `comment.add` takes that place as it is, and a person who may only comment selects shapes and
//! words with the pointer as anyone does while the slides stay as they are.

use kition_slide_engine::{Mods, PointerEvent, PointerKind, Session};
use serde_json::{Value, json};

/// A new blank deck whose slide holds a rectangle at (100, 100), 200 × 80, with `text`; answers
/// the session and the rectangle's id.
fn deck_with_box(text: &str) -> (Session, u64) {
    let mut s = Session::with_new();
    s.prefs.snap_to_grid = false;
    s.prefs.smart_guides = false;
    s.execute("slide.layout", &json!({"layout": "blank"})).unwrap();
    let id = s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 200, "height": 80}, "text": text})).unwrap()
        ["id"]
        .as_u64()
        .unwrap();
    s.execute("edit.deselectAll", &json!({})).unwrap();
    (s, id)
}

fn thread(s: &mut Session, id: &str) -> Value {
    let list = s.execute("comment.list", &json!({})).unwrap();
    list["threads"].as_array().unwrap().iter().find(|t| t["id"] == id).cloned().unwrap_or(Value::Null)
}

fn ev(kind: PointerKind, x: f64, y: f64) -> PointerEvent {
    PointerEvent { kind, x, y, mods: Mods::default(), tol: 3.0 }
}

// slide.review.comments/by-hand-anchor: what New Comment fixes when it is pressed is where the
// thread goes, whatever happens to the selection while the comment is written.
#[test]
fn comment_add_takes_the_place_comment_anchor_gave_when_new_comment_was_pressed() {
    let (mut s, id) = deck_with_box("Northern lights");
    s.execute("text.edit", &json!({"id": id, "at": [0, 9]})).unwrap();
    s.execute("text.select", &json!({"anchor": [0, 9], "caret": [0, 15]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert_eq!((&anchor["range"], &anchor["quote"]), (&json!({"start": 9, "end": 15}), &json!("lights")), "{anchor}");
    let page = kition_slide_engine::cmd::inspect::slide_tool_id(s.active().unwrap().doc.slides[0].id);
    // The person goes to the comment field: the text selection is gone by the time they send.
    s.execute("text.exit", &json!({})).unwrap();
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let added = s.execute("comment.add", &json!({"body": "On lights", "anchor": anchor})).unwrap();
    let t = thread(&mut s, added["id"].as_str().unwrap());
    assert_eq!(
        (&t["anchor"]["range"], &t["anchor"]["quote"], &t["anchor"]["page"]),
        (&json!({"start": 9, "end": 15}), &json!("lights"), &json!(page)),
        "{t}"
    );

    // Shapes selected: on them.
    s.execute("edit.select", &json!({"ids": [id]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    s.execute("edit.deselectAll", &json!({})).unwrap();
    let added = s.execute("comment.add", &json!({"body": "On the box", "anchor": anchor})).unwrap();
    let t = thread(&mut s, added["id"].as_str().unwrap());
    assert!(t["anchor"]["ids"].as_array().is_some_and(|ids| ids.len() == 1) && t["anchor"].get("range").is_none(), "{t}");

    // Nothing selected, a point pressed: there.
    let anchor = s.execute("comment.anchor", &json!({"x": 640, "y": 400})).unwrap();
    let added = s.execute("comment.add", &json!({"body": "Here", "anchor": anchor})).unwrap();
    let t = thread(&mut s, added["id"].as_str().unwrap());
    assert_eq!((&t["anchor"]["point"], t["anchor"].get("ids")), (&json!({"x": 640.0, "y": 400.0}), None), "{t}");

    // An anchor naming two slides is refused.
    s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    let other = s.execute("comment.anchor", &json!({})).unwrap();
    let mixed = json!({"ids": [anchor["ids"][0].clone(), other["ids"][0].clone()]});
    assert!(s.execute("comment.add", &json!({"body": "x", "anchor": mixed})).is_err());
}

// slide.review.comments/by-hand-anchor: with nothing selected and a caret in a word, New Comment
// is on that word (rule H2 for running text).
#[test]
fn a_caret_alone_anchors_the_word_it_is_in() {
    let (mut s, id) = deck_with_box("Northern lights glow");
    for (at, word, range) in [(11, "lights", (9, 15)), (15, "lights", (9, 15)), (0, "Northern", (0, 8)), (20, "glow", (16, 20))] {
        s.execute("text.edit", &json!({"id": id, "at": [0, at]})).unwrap();
        let anchor = s.execute("comment.anchor", &json!({})).unwrap();
        assert_eq!((&anchor["quote"], &anchor["range"]), (&json!(word), &json!({"start": range.0, "end": range.1})), "caret at {at}: {anchor}");
    }
    // Between two spaces there is no word: the shape.
    let (mut s, id) = deck_with_box("a  b");
    s.execute("text.edit", &json!({"id": id, "at": [0, 2]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert!(anchor.get("range").is_none() && anchor["ids"].as_array().map(Vec::len) == Some(2), "{anchor}");
}

// slide.review.comments/by-hand-anchor: words selected in a table's cell are quoted on the table
// (a thread is not anchored inside a cell's text).
#[test]
fn words_in_a_table_cell_are_quoted_on_the_table() {
    let mut s = Session::with_new();
    s.execute("slide.layout", &json!({"layout": "blank"})).unwrap();
    let table = s.execute("table.insert", &json!({"rows": 2, "columns": 2})).unwrap()["id"].as_u64().unwrap();
    s.execute("text.edit", &json!({"id": table, "cell": [0, 0]})).unwrap();
    s.execute("text.insert", &json!({"text": "Revenue"})).unwrap();
    s.execute("text.select", &json!({"anchor": [0, 0], "caret": [0, 7]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert_eq!(anchor["quote"], "Revenue", "{anchor}");
    assert!(anchor.get("range").is_none(), "{anchor}");
    let added = s.execute("comment.add", &json!({"body": "Which year?", "anchor": anchor})).unwrap();
    let t = thread(&mut s, added["id"].as_str().unwrap());
    assert!(t["anchor"]["ids"].as_array().is_some_and(|ids| ids.len() == 1), "on the table: {t}");
}

// slide.review.comments/commenter-selects: a person who may only comment presses and drags as
// anyone does to select shapes and words, and comments on them; a drag that would move a shape and
// the keys that would type change nothing; comment.goto selects a thread's words for them too.
#[test]
fn a_commenter_selects_shapes_and_words_and_changes_nothing() {
    let (mut s, id) = deck_with_box("Northern lights");
    s.execute("comment.anchor", &json!({})).unwrap();
    s.set_comment_only(Some("user:bob".into()));
    let before = s.active().unwrap().doc.clone();

    // A press on the shape's edge selects it; a drag from there moves nothing.
    s.pointer(ev(PointerKind::Down, 104.0, 104.0)).unwrap();
    for x in [120.0, 160.0, 200.0] {
        s.pointer(ev(PointerKind::Drag, x, 140.0)).unwrap();
    }
    s.pointer(ev(PointerKind::Up, 200.0, 140.0)).unwrap();
    assert_eq!(s.active().unwrap().doc, before, "a commenter's drag moves nothing");
    assert_eq!(s.active().unwrap().selection.shapes.iter().map(|x| u64::from(x.0)).collect::<Vec<_>>(), vec![id], "the press selected the shape");

    // A drag over the words selects them.
    s.execute("text.edit", &json!({"id": id, "at": [0, 0]})).unwrap();
    s.execute("text.select", &json!({"anchor": [0, 9], "caret": [0, 15]})).unwrap();
    let anchor = s.execute("comment.anchor", &json!({})).unwrap();
    assert_eq!(anchor["quote"], "lights", "{anchor}");

    // Typing in them changes nothing.
    assert!(s.type_text("X").is_err() || s.active().unwrap().doc == before);
    assert_eq!(s.active().unwrap().doc.slides, before.slides, "typing changes nothing");

    // Their comment is on the words.
    let added = s.execute("comment.add", &json!({"body": "Mine", "anchor": anchor})).unwrap();
    let thread_id = added["id"].as_str().unwrap().to_owned();
    assert_eq!(thread(&mut s, &thread_id)["anchor"]["quote"], "lights");

    // comment.goto selects the words.
    s.execute("text.exit", &json!({})).unwrap();
    s.execute("edit.deselectAll", &json!({})).unwrap();
    s.execute("comment.goto", &json!({"id": thread_id})).unwrap();
    let sel = s.active().unwrap().selection.text.clone().expect("the thread's words are selected");
    assert_eq!((sel.anchor, sel.caret), ((0, 9), (0, 15)));
}
