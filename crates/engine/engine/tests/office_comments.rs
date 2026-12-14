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

/// Whether a saved package holds a part whose name starts with `prefix` (the zip's file names are
/// stored as they are).
fn has_part(bytes: &[u8], prefix: &str) -> bool {
    bytes.windows(prefix.len()).any(|w| w == prefix.as_bytes())
}

fn saved(s: &Session) -> Vec<u8> {
    save_bytes(&s.doc().unwrap().doc, "pptx").unwrap()
}

/// A deck as read from a .pptx with legacy comments (comments without modern data).
fn legacy_deck() -> SlideFile {
    deck_with(vec![Comment {
        author: "Ann".into(),
        text: "Read".into(),
        date: "2026-09-09T14:21:45.983".into(),
        x: 20.0,
        y: 20.0,
        ..Default::default()
    }])
}

// slide.review.comments/write-format: a deck without comments read from a legacy part is saved
// with modern comments; a deck read with legacy comments stays legacy while what it holds can be
// said so, and is saved with modern comments, every slide's, once a thread is resolved or on a
// shape.
#[test]
fn a_deck_is_saved_with_one_form_of_comments_as_decision_d1_says() {
    let (mut s, _) = deck_with_box("Box");
    s.execute("comment.add", &json!({"body": "New"})).unwrap();
    let id = threads(&mut s)[0]["id"].as_str().unwrap().to_owned();
    s.execute("comment.reply", &json!({"id": id, "body": "Reply"})).unwrap();
    let bytes = saved(&s);
    assert!(has_part(&bytes, "ppt/comments/modernComment_") && has_part(&bytes, "ppt/authors.xml"), "a new deck is saved with modern comments");
    assert!(!has_part(&bytes, "ppt/comments/comment1.xml") && !has_part(&bytes, "ppt/commentAuthors.xml"));

    let mut s = opened(legacy_deck());
    s.execute("slide.new", &json!({})).unwrap();
    s.execute("comment.add", &json!({"body": "Added", "anchor": {"page": "1", "point": {"x": 40, "y": 40}}})).unwrap();
    let legacy = threads(&mut s)[0]["id"].as_str().unwrap().to_owned();
    s.execute("comment.reply", &json!({"id": legacy, "body": "Replied"})).unwrap();
    let bytes = saved(&s);
    assert!(has_part(&bytes, "ppt/comments/comment1.xml") && has_part(&bytes, "ppt/comments/comment2.xml"), "a legacy deck stays legacy");
    assert!(!has_part(&bytes, "ppt/comments/modernComment_"));

    s.execute("comment.resolve", &json!({"id": legacy})).unwrap();
    let bytes = saved(&s);
    assert!(has_part(&bytes, "ppt/comments/modernComment_"), "a resolved thread is said only by a modern comment");
    assert!(!has_part(&bytes, "ppt/comments/comment1.xml") && !has_part(&bytes, "ppt/commentAuthors.xml"), "every slide's comments in one form");
    let again = reread(&s);
    assert_eq!(again.slides.iter().map(|slide| slide.comments.len()).sum::<usize>(), 2);
}

// slide.review.comments/author-is-the-session: the person writes comments as themselves (D5): the
// session's identity, whatever `author` and `name` a command gives; an agent or the host names the
// author. A commenter changes and moves only their own comments (a comment read from a file is
// theirs by their display name), never deletes every thread; an editor changes any (D4).
#[test]
fn comments_are_written_as_the_session_person_and_changed_by_role() {
    let (mut s, _) = deck_with_box("Box");
    s.set_identity(Some(("user:ann".into(), "Ann".into())));
    s.execute("comment.add", &json!({"body": "Mine", "author": "user:mallory", "name": "Mallory"})).unwrap();
    let t = &threads(&mut s)[0];
    assert_eq!((t["comments"][0]["author"].as_str(), t["comments"][0]["name"].as_str()), (Some("user:ann"), Some("Ann")), "{t}");
    let previous = s.set_origin(Some(kition_slide_engine::Origin::agent("agent:reviewer")));
    s.execute("comment.add", &json!({"body": "The agent's", "author": "agent:reviewer", "name": "Reviewer"})).unwrap();
    s.set_origin(previous);
    let all = threads(&mut s);
    let agent = all.iter().find(|t| t["comments"][0]["body"] == "The agent's").unwrap();
    assert_eq!(agent["comments"][0]["name"], "Reviewer", "an agent names itself: {agent}");

    // A deck with a comment read from a file by Bob, opened by Bob, who may only comment.
    let read = Comment { author: "Bob".into(), text: "Bob's, from the file".into(), date: "2026-09-09T14:21:45.983".into(), ..Default::default() };
    let other = Comment { author: "Carol".into(), text: "Carol's".into(), date: "2026-09-09T14:22:45.983".into(), ..Default::default() };
    let mut s = opened(deck_with(vec![read, other]));
    // The threads are shared (the replica holds them), so a commenter may change theirs.
    s.version().unwrap();
    s.set_comment_only(Some("user:bob".into()));
    s.set_identity(Some(("user:bob".into(), "Bob".into())));
    let ids: Vec<(String, String)> =
        threads(&mut s).iter().map(|t| (t["id"].as_str().unwrap().to_owned(), t["comments"][0]["body"].as_str().unwrap().to_owned())).collect();
    let id_of = |body: &str| ids.iter().find(|(_, b)| b == body).unwrap().0.clone();
    let (bobs, carols) = (id_of("Bob's, from the file"), id_of("Carol's"));
    let head = |s: &mut Session, id: &str| threads(s).into_iter().find(|t| t["id"] == id).unwrap()["comments"][0]["id"].as_str().unwrap().to_owned();
    let bob_head = head(&mut s, &bobs);
    let carol_head = head(&mut s, &carols);
    s.execute("comment.edit", &json!({"id": bobs, "comment": bob_head, "body": "Bob's, edited"})).unwrap();
    assert!(s.execute("comment.edit", &json!({"id": carols, "comment": carol_head, "body": "Not Bob's"})).is_err());
    assert!(s.execute("comment.move", &json!({"id": carols, "anchor": {"point": {"x": 1, "y": 1}}})).is_err());
    s.execute("comment.move", &json!({"id": bobs, "anchor": {"point": {"x": 5, "y": 5}}})).unwrap();
    assert!(s.execute("comment.delete", &json!({"all": true})).is_err(), "only an editor deletes every thread");
    s.execute("comment.add", &json!({"body": "As Bob", "name": "Mallory"})).unwrap();
    let mine = threads(&mut s).into_iter().find(|t| t["comments"][0]["body"] == "As Bob").unwrap();
    assert_eq!((mine["comments"][0]["author"].as_str(), mine["comments"][0]["name"].as_str()), (Some("user:bob"), Some("Bob")), "{mine}");

    // An editor changes and deletes anyone's.
    s.set_comment_only(None);
    s.execute("comment.edit", &json!({"id": carols, "comment": carol_head, "body": "Edited by an editor"})).unwrap();
    s.execute("comment.delete", &json!({"id": carols})).unwrap();
}

// slide.review.comments/two-thousand-threads: a deck with 2,000 comment threads (a third with
// replies, a quarter resolved, many alike) opens into a replica, lists, takes an edit and lists
// again, and saves, each within a generous budget (the real numbers are the weekly report's).
#[test]
fn two_thousand_threads_open_list_edit_and_save_in_time() {
    use std::time::{Duration, Instant};
    const BUDGET: Duration = Duration::from_secs(30);
    let mut p = kition_slide_model::defaults::new_slide_file(None);
    let template = p.slides[0].clone();
    for _ in 1..20 {
        let mut slide = (*template).clone();
        slide.id = kition_slide_model::SlideId(p.alloc_id());
        p.slides.push(Arc::new(slide));
    }
    for i in 0..2000usize {
        let mut c = Comment {
            author: format!("Reviewer {}", i % 7),
            // Every fifth thread says what another does: their keys are derived from the same content.
            text: if i % 5 == 0 { "Same".into() } else { format!("Thread {i}") },
            date: "2026-12-01T10:00:00Z".into(),
            x: 10.0,
            y: 10.0,
            resolved: i % 4 == 0,
            ..Default::default()
        };
        if i % 3 == 0 {
            c.replies = vec![Comment { author: "Ann".into(), text: format!("Reply {i}"), date: "2026-12-01T11:00:00Z".into(), ..Default::default() }];
        }
        let slide = i % 20;
        Arc::make_mut(&mut p.slides[slide]).comments.push(c);
    }
    let mut s = opened(p);
    let time = |what: &str, s: &mut Session, f: &dyn Fn(&mut Session)| {
        let at = Instant::now();
        f(s);
        let took = at.elapsed();
        assert!(took < BUDGET, "{what} took {took:?}");
    };
    time("making the replica", &mut s, &|s| {
        s.version().unwrap();
    });
    time("comment.list", &mut s, &|s| assert_eq!(threads(s).len(), 2000));
    time("an edit and comment.list", &mut s, &|s| {
        s.execute("slide.go", &json!({"index": 3})).unwrap();
        s.execute("shape.insert", &json!({"preset": "rect", "frame": {"x": 10, "y": 10, "width": 50, "height": 50}})).unwrap();
        assert_eq!(threads(s).len(), 2000);
    });
    time("saving", &mut s, &|s| {
        let bytes = saved(s);
        assert!(has_part(&bytes, "ppt/comments/"));
    });
}
