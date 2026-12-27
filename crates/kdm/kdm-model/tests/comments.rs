//! Comment threads (Kition Kit Standard 2.0 rule M23): threads and comments are their own
//! objects beside the slides; a commenter's change touches only
//! comment objects.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;

use common::{SharedBlobs, actor, canonical, new_kdm_state, person, slide_file};
use kdm_model::{SlideModel, SlideSession, read_document};
use kition_kit::kdm::{KdmState, ObjectId};
use kition_kit::session::{KitModel, MemoryBlobs};
use kition_slide_model::{Comment, CommentKept, SlideFile};
use serde_json::{Value, json};

const COMMENT_TYPES: [&str; 2] = ["CommentThread", "Comment"];

fn said(author: &str, text: &str, date: &str) -> Comment {
    Comment { author: author.into(), text: text.into(), date: date.into(), ..Default::default() }
}

fn new_id() -> String {
    ObjectId::new().as_str().to_owned()
}

/// A thread as the engine opens one: ids minted.
fn thread(author: &str, text: &str, date: &str) -> Comment {
    Comment { id: new_id(), head: new_id(), ..said(author, text, date) }
}

fn reply(author: &str, text: &str, date: &str) -> Comment {
    Comment { id: new_id(), ..said(author, text, date) }
}

fn memory(blobs: &SharedBlobs) -> MemoryBlobs {
    MemoryBlobs(blobs.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone().into_iter().collect())
}

fn session_of(p: &SlideFile) -> (SlideSession, SharedBlobs) {
    let blobs = SharedBlobs::default();
    let (kdm_state, _) = new_kdm_state(p, &blobs);
    let snapshot = kdm_state.snapshot().unwrap_or_else(|error| panic!("snapshot: {error}"));
    (SlideSession::open_snapshot(&snapshot, memory(&blobs)).unwrap_or_else(|error| panic!("open: {error}")), blobs)
}

fn record_with(s: &mut SlideSession, who: &str, f: impl FnOnce(&mut SlideFile)) {
    let mut after = s.slide_file().clone();
    f(&mut after);
    s.record(&person(who), &after).unwrap_or_else(|error| panic!("record: {error}"));
}

fn view_is_kdm_state(s: &SlideSession) {
    let (fresh, _) = read_document(s.kdm_state(), s.blobs()).unwrap_or_else(|error| panic!("read: {error}"));
    assert_eq!(canonical(&fresh), canonical(s.slide_file()), "the view is the KDM state's");
}

/// The objects a change touches, as a KDM state importing it reports them (the containers its
/// operations write), with their types there.
fn touched(from: &SlideSession, since: &kition_kit::kdm::Version, base: &[u8]) -> BTreeSet<(String, String)> {
    let mut other = KdmState::load(SlideModel::schema(), base, actor(77)).unwrap_or_else(|error| panic!("load: {error}"));
    let before = other.state_json().unwrap_or_else(|error| panic!("{error}"));
    let changed =
        other.import_changes(&from.export_changes(since).unwrap_or_else(|error| panic!("{error}"))).unwrap_or_else(|error| panic!("{error}"));
    let after = other.state_json().unwrap_or_else(|error| panic!("{error}"));
    let base_kdm_state = KdmState::load(SlideModel::schema(), base, actor(78)).unwrap_or_else(|error| panic!("load: {error}"));
    // Outside the objects (the document's meta, its schema version) nothing moves.
    let outside = |state: &Value| {
        state.as_object().map(|map| map.iter().filter(|(key, _)| key.as_str() != "objects").map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>())
    };
    assert_eq!(outside(&before), outside(&after), "the change writes outside the objects");
    assert_eq!(other.min_schema_version(), base_kdm_state.min_schema_version());
    changed
        .into_iter()
        .map(|object| {
            let ty = other.object_type(&object).or_else(|_| base_kdm_state.object_type(&object)).unwrap_or_else(|_| "?".into());
            (ty, object.as_str().to_owned())
        })
        .collect()
}

/// No comment is left, and every thread object left lists none.
fn assert_no_threads(kdm_state: &KdmState) {
    assert!(kdm_state.objects_of_type("Comment").is_empty());
    assert_eq!(listing(kdm_state), 0);
}

/// How many threads list a comment.
fn listing(kdm_state: &KdmState) -> usize {
    kdm_state.objects_of_type("CommentThread").iter().filter(|t| !kdm_state.list(t, "comments").unwrap_or_default().is_empty()).count()
}

fn only_comments(touched: &BTreeSet<(String, String)>) {
    assert!(!touched.is_empty(), "the change touched something");
    for (ty, object) in touched {
        assert!(COMMENT_TYPES.contains(&ty.as_str()), "the change touched {ty} {object}");
    }
}

#[test]
fn threads_are_objects_beside_the_slides_and_read_back() {
    let mut p = slide_file();
    let shape = p.slides[1].shapes[0].id;
    let mut first = thread("Ann", "Is this right?", "2026-10-19T10:00:00Z");
    first.author_id = "user:ann".into();
    first.shape = Some(shape);
    first.x = 120.0;
    first.y = 64.0;
    first.initials = "AN".into();
    first.kept = Some(Box::new(CommentKept { modern: true, guid: "{AAAAAAAA-0000-0000-0000-000000000001}".into(), ..Default::default() }));
    let mut answer = reply("Bob", "Yes.", "2026-10-19T10:05:00Z");
    answer.x = 3.0;
    answer.y = 4.0;
    first.replies = vec![answer];
    first.resolved = true;
    Arc::make_mut(&mut p.slides[1]).comments = vec![first.clone(), thread("Cy", "Second", "2026-10-19T11:00:00Z")];
    let (s, _) = session_of(&p);
    assert_eq!(canonical(s.slide_file()), canonical(&p));
    let read = &s.slide_file().slides[1].comments;
    assert_eq!(read[0].id, first.id, "a thread's id is its object's");
    assert_eq!((read[0].head.as_str(), read[0].replies[0].id.as_str()), (first.head.as_str(), first.replies[0].id.as_str()));

    let kdm_state = s.kdm_state();
    assert_eq!(kdm_state.objects_of_type("CommentThread").len(), 2);
    assert_eq!(kdm_state.objects_of_type("Comment").len(), 3);
    assert!(kdm_state.schema().field("Slide", "comments").is_err(), "no comments on a slide");
    let object = ObjectId::from_string(first.id.as_str());
    let anchor = kdm_state.get(&object, "anchor").unwrap_or_default();
    let view = s.slide_file();
    let slide = s.model().ids().slides.object(view.slides[1].id).unwrap_or_else(|| panic!("slide")).clone();
    let shape_object = s
        .model()
        .ids()
        .shape(&slide, view.slides[1].comments[0].shape.unwrap_or_else(|| panic!("shape id")))
        .unwrap_or_else(|| panic!("shape"))
        .clone();
    assert_eq!(view.slides[1].shapes[0].name, p.slides[1].shapes[0].name);
    let _ = shape;
    let point = |key: &str| anchor.get("point").and_then(|point| point.get(key)).and_then(Value::as_f64);
    assert_eq!((anchor.get("ids"), anchor.get("page")), (Some(&json!([shape_object.as_str()])), Some(&json!(slide.as_str()))));
    assert_eq!((point("x"), point("y")), (Some(120.0), Some(64.0)));
    // The convention's own reader sees the same threads.
    let threads = kition_kit::kdm::comment::threads(kdm_state).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(threads.len(), 2);
    assert!(threads[0].resolved);
    let people: Vec<(&str, Option<&str>, &str)> =
        threads[0].comments.iter().map(|c| (c.author.as_str(), c.name.as_deref(), c.body.as_str())).collect();
    assert_eq!(people, vec![("user:ann", Some("Ann"), "Is this right?"), ("Bob", Some("Bob"), "Yes.")]);
}

#[test]
fn comment_edits_touch_only_comment_objects_and_undo() {
    let p = slide_file();
    let (mut s, _) = session_of(&p);
    let base = s.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let since = s.version();
    let opened = thread("Ann", "Look here", "2026-10-19T10:00:00Z");
    let id = opened.id.clone();
    record_with(&mut s, "ann", |p| Arc::make_mut(&mut p.slides[0]).comments.push(opened.clone()));
    only_comments(&touched(&s, &since, &base));
    view_is_kdm_state(&s);

    let base = s.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let since = s.version();
    record_with(&mut s, "bob", |p| {
        let c = &mut Arc::make_mut(&mut p.slides[0]).comments[0];
        c.replies.push(reply("Bob", "Agreed", "2026-10-19T10:01:00Z"));
        c.resolved = true;
    });
    let touched_now = touched(&s, &since, &base);
    only_comments(&touched_now);
    assert!(touched_now.iter().any(|(ty, object)| ty == "CommentThread" && *object == id));
    view_is_kdm_state(&s);

    // Deleting a reply, then the thread.
    let base = s.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let since = s.version();
    record_with(&mut s, "bob", |p| {
        Arc::make_mut(&mut p.slides[0]).comments[0].replies.clear();
    });
    record_with(&mut s, "ann", |p| Arc::make_mut(&mut p.slides[0]).comments.clear());
    only_comments(&touched(&s, &since, &base));
    assert_no_threads(s.kdm_state());

    // Undo brings them back, one step at a time.
    assert!(s.undo().unwrap_or_else(|error| panic!("{error}")).0);
    assert_eq!(s.slide_file().slides[0].comments.len(), 1);
    assert!(s.undo().unwrap_or_else(|error| panic!("{error}")).0);
    assert_eq!(s.slide_file().slides[0].comments[0].replies.len(), 1);
    view_is_kdm_state(&s);
}

/// Regression (issue-same-words-other-thread): a thread made anew around the comments of another, and
/// a reply put in another thread, keep those comments. They were deleted with the thread they were in.
#[test]
fn a_comment_that_is_in_another_thread_now_is_not_deleted_with_the_one_it_was_in() {
    let mut p = slide_file();
    let first = Comment {
        replies: vec![reply("Bob", "Moves", "2026-10-19T10:01:00Z"), reply("Bob", "Stays", "2026-10-19T10:02:00Z")],
        ..thread("Ann", "First", "2026-10-19T10:00:00Z")
    };
    let second = thread("Cy", "Second", "2026-10-19T11:00:00Z");
    Arc::make_mut(&mut p.slides[1]).comments = vec![first.clone(), second.clone()];
    let (mut s, _) = session_of(&p);
    let read = |s: &SlideSession| {
        let (fresh, _) = read_document(s.kdm_state(), s.blobs()).unwrap_or_else(|error| panic!("read: {error}"));
        let ids = |c: &Comment| (c.id.clone(), c.head.clone(), c.replies.iter().map(|r| (r.id.clone(), r.text.clone())).collect::<Vec<_>>());
        fresh.slides[1].comments.iter().map(ids).collect::<Vec<_>>()
    };
    let said = |c: &Comment| (c.id.clone(), c.text.clone());
    let (moves, stays) = (said(&first.replies[0]), said(&first.replies[1]));

    let anew = new_id();
    record_with(&mut s, "ann", |p| Arc::make_mut(&mut p.slides[1]).comments[0].id.clone_from(&anew));
    let of_second = (second.id.clone(), second.head.clone(), vec![]);
    assert_eq!(read(&s), [(anew.clone(), first.head.clone(), vec![moves.clone(), stays.clone()]), of_second]);
    view_is_kdm_state(&s);

    record_with(&mut s, "ann", |p| {
        let comments = &mut Arc::make_mut(&mut p.slides[1]).comments;
        let moved = comments[0].replies.remove(0);
        comments[1].replies.push(moved);
    });
    assert_eq!(read(&s), [(anew, first.head.clone(), vec![stays]), (second.id.clone(), second.head.clone(), vec![moves])]);
    view_is_kdm_state(&s);
    assert_eq!(s.kdm_state().objects_of_type("Comment").len(), 4, "each comment is one object");

    record_with(&mut s, "ann", |p| Arc::make_mut(&mut p.slides[1]).comments.clear());
    assert_no_threads(s.kdm_state());
}

#[test]
fn a_commenter_shaped_change_touches_only_comment_objects() {
    let mut p = slide_file();
    Arc::make_mut(&mut p.slides[0]).comments.push(thread("Ann", "Open question", "2026-10-19T10:00:00Z"));
    let (mut s, _) = session_of(&p);
    s.set_comment_only(true);
    let base = s.snapshot().unwrap_or_else(|error| panic!("{error}"));
    let since = s.version();
    // A commenter's view changes only comments; even if something else slipped into it, a
    // comment-only record writes only the threads.
    let mut after = s.slide_file().clone();
    {
        let slide = Arc::make_mut(&mut after.slides[0]);
        slide.comments[0].replies.push(Comment { author_id: "user:bob".into(), ..reply("Bob", "I can answer", "2026-10-19T10:02:00Z") });
        slide.comments[0].resolved = true;
        slide.comments.push(Comment { author_id: "user:bob".into(), ..thread("Bob", "New thread", "2026-10-19T10:03:00Z") });
        slide.name = "Renamed by a commenter".into();
        slide.shapes[0].name = "Moved".into();
    }
    s.record(&person("bob"), &after).unwrap_or_else(|error| panic!("record: {error}"));
    let touched = touched(&s, &since, &base);
    only_comments(&touched);
    assert_eq!(touched.iter().filter(|(ty, _)| ty == "Comment").count(), 2, "two comments written: {touched:?}");
    // The commenter's own comments name them as their author (what the server checks).
    let threads = kition_kit::kdm::comment::threads(s.kdm_state()).unwrap_or_else(|error| panic!("{error}"));
    let bob: Vec<&str> = threads.iter().flat_map(|t| &t.comments).filter(|c| c.body != "Open question").map(|c| c.author.as_str()).collect();
    assert_eq!(bob, vec!["user:bob", "user:bob"]);
    assert!(s.comment_only());
}

#[test]
fn deleting_a_slide_deletes_its_threads_and_undo_restores_them() {
    let mut p = slide_file();
    Arc::make_mut(&mut p.slides[2])
        .comments
        .push(Comment { replies: vec![reply("Bob", "Reply", "2026-10-19T10:01:00Z")], ..thread("Ann", "On slide 3", "2026-10-19T10:00:00Z") });
    let (mut s, _) = session_of(&p);
    record_with(&mut s, "ann", |p| {
        p.slides.remove(2);
    });
    assert_no_threads(s.kdm_state());
    assert!(s.undo().unwrap_or_else(|error| panic!("{error}")).0);
    assert_eq!(s.slide_file().slides[2].comments[0].replies[0].text, "Reply");
    view_is_kdm_state(&s);
}

#[test]
fn comments_copied_with_a_slide_get_their_own_objects() {
    let mut p = slide_file();
    Arc::make_mut(&mut p.slides[0]).comments.push(thread("Ann", "Copied", "2026-10-19T10:00:00Z"));
    let (mut s, _) = session_of(&p);
    // A duplicated slide carries the same comment ids (the engine renames them before it
    // writes; the write must not merge the two copies into one object even if it did not).
    record_with(&mut s, "ann", |p| {
        let mut copy = (*p.slides[0]).clone();
        copy.id = kition_slide_model::SlideId(p.alloc_id());
        copy.shapes.clear();
        p.slides.push(Arc::new(copy));
    });
    assert_eq!(s.kdm_state().objects_of_type("CommentThread").len(), 2);
    assert_eq!(s.kdm_state().objects_of_type("Comment").len(), 2);
    let (fresh, _) = read_document(s.kdm_state(), s.blobs()).unwrap_or_else(|error| panic!("read: {error}"));
    assert_eq!(fresh.slides.iter().map(|s| s.comments.len()).sum::<usize>(), 2);
    assert_eq!(canonical(&fresh), canonical(s.slide_file()));
}
