//! Comments edited in a session behave as the .pptx comment parts define them (ISO/IEC 29500
//! §19.4 and [MS-PPTX]): what the commands do to a thread's status, anchor and author, and what a
//! saved package then holds.

use std::sync::Arc;

use kition_slide_engine::Session;
use kition_slide_engine::cmd::file::{add_opened, save_bytes};
use kition_slide_model::{Comment, CommentKept, SlideFile};
use serde_json::{Value, json};

/// A session on `p`, opened as a file read from a .pptx.
fn opened(p: SlideFile) -> Session {
    let mut s = Session::new();
    add_opened(&mut s, "deck.pptx", None, p);
    s
}

/// `p` saved as a .pptx and read again.
fn reread(s: &Session) -> SlideFile {
    let bytes = save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
    kition_slide_pptx::import(&bytes).unwrap()
}

fn threads(s: &mut Session) -> Vec<Value> {
    s.execute("comment.list", &json!({})).unwrap().as_array().cloned().unwrap()
}

/// A blank deck whose first slide holds `comments`.
fn deck_with(comments: Vec<Comment>) -> SlideFile {
    let mut p = kition_slide_model::defaults::new_slide_file(None);
    Arc::make_mut(&mut p.slides[0]).comments = comments;
    p
}

// regressions/issue-comment-status-after-resolve
#[test]
fn resolving_or_reopening_forgets_the_status_read_from_the_file() {
    let closed = Comment {
        author: "Ann".into(),
        text: "Check".into(),
        date: "2026-10-19T09:00:00.000".into(),
        kept: Some(Box::new(CommentKept { modern: true, status: "closed".into(), ..Default::default() })),
        ..Default::default()
    };
    let mut s = opened(deck_with(vec![closed]));
    let id = threads(&mut s)[0]["id"].as_str().unwrap().to_owned();
    s.execute("comment.resolve", &json!({"id": id})).unwrap();
    let saved = reread(&s);
    let c = &saved.slides[0].comments[0];
    assert!(c.resolved && c.kept.as_deref().is_some_and(|k| k.status.is_empty()), "{c:?}");
    s.execute("comment.resolve", &json!({"id": id, "resolved": false})).unwrap();
    let saved = reread(&s);
    let c = &saved.slides[0].comments[0];
    assert!(!c.resolved && c.kept.as_deref().is_some_and(|k| k.status.is_empty()), "reopened, it is active: {c:?}");
}

/// A new blank deck whose slide holds a rectangle at (100, 100), 200 × 80, with `text`; answers
/// the session and the rectangle's id.
fn deck_with_box(text: &str) -> (Session, u64) {
    let mut s = Session::with_new();
    s.execute("slide.layout", &json!({"layout": "blank"})).unwrap();
    let id = s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 100, "y": 100, "width": 200, "height": 80}, "text": text})).unwrap()
        ["id"]
        .as_u64()
        .unwrap();
    (s, id)
}

// regressions/issue-comment-on-deleted-shape: a thread on a shape that is deleted stays on its
// slide where its marker was (the shape's top-right corner), names no shape in the saved file, and
// is on the shape again after undo.
#[test]
fn a_thread_on_a_deleted_shape_stays_on_its_slide_where_its_marker_was() {
    let (mut s, id) = deck_with_box("Box");
    s.execute("comment.add", &json!({"body": "On the box", "anchor": {"ids": [id]}})).unwrap();
    let t = &threads(&mut s)[0];
    assert_eq!(t["anchor"]["point"], json!({"x": 300.0, "y": 100.0}), "without a point, the thread is at its marker: {t}");
    s.execute("edit.delete", &json!({"ids": [id]})).unwrap();
    let t = &threads(&mut s)[0];
    assert!(t["anchor"].get("ids").is_none(), "{t}");
    assert_eq!(t["anchor"]["point"], json!({"x": 300.0, "y": 100.0}), "{t}");
    let c = &s.doc().unwrap().doc.slides[0].comments[0];
    assert!(c.shape.is_none(), "{c:?}");
    let saved = reread(&s);
    let c = &saved.slides[0].comments[0];
    assert_eq!((c.shape, c.x, c.y), (None, 300.0, 100.0));
    s.execute("edit.undo", &json!({})).unwrap();
    let t = &threads(&mut s)[0];
    assert_eq!(t["anchor"]["ids"].as_array().map(Vec::len), Some(1), "undo puts it on the shape again: {t}");
}
