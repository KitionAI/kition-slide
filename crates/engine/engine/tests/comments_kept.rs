//! A comment thread is not deleted with what it was on (KitCommon CM-C4): one on a shape or on
//! text that is deleted stays on its slide, one on a slide that is deleted stays with the deck, both
//! listed with `orphaned: true` and what they were on. They are answered, resolved, moved and deleted
//! as any thread, undo puts them back, and a `.kslide` keeps them.

use kition_slide_engine::Session;
use kition_slide_engine::cmd::file::save_bytes;
use kition_slide_engine::cmd::inspect::slide_tool_id;
use serde_json::{Value, json};

fn threads(s: &mut Session) -> Vec<Value> {
    s.execute("comment.list", &json!({})).unwrap()["threads"].as_array().cloned().unwrap()
}

fn thread(s: &mut Session, id: &str) -> Value {
    threads(s).into_iter().find(|t| t["id"] == id).unwrap_or_else(|| panic!("no thread {id}"))
}

/// The id of the slide at `index`.
fn page(s: &Session, index: usize) -> String {
    slide_tool_id(s.doc().unwrap().doc.slides[index].id)
}

/// `s` saved as a `.kslide` and opened again.
fn reopened(s: &Session) -> Session {
    let bytes = save_bytes(&s.doc().unwrap().doc, "kslide").unwrap();
    let mut again = Session::new();
    again.open_kslide("deck.kslide", &bytes, None).unwrap();
    again
}

/// A deck of three blank slides, the second with a rectangle that says "Northern lights"; a thread
/// on the first slide ("First"), one on "lights" ("On lights") and one on the third ("Third").
/// Answers the session and the three threads' ids.
fn deck() -> (Session, [String; 3]) {
    let mut s = Session::with_new();
    s.set_identity(Some(("user:ann".into(), "Ann".into())));
    s.execute("slide.layout", &json!({"layout": "blank"})).unwrap();
    for _ in 0..2 {
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
    }
    s.execute("slide.go", &json!({"index": 1})).unwrap();
    let frame = json!({"x": 100, "y": 100, "width": 200, "height": 80});
    let shape = s.execute("shape.insert", &json!({"preset": "rect", "frame": frame, "text": "Northern lights"})).unwrap()["id"].clone();
    let on = [json!({"page": page(&s, 0)}), json!({"ids": [shape], "range": {"start": 9, "end": 15}}), json!({"page": page(&s, 2)})];
    let threads = ["First", "On lights", "Third"]
        .iter()
        .zip(on)
        .map(|(body, anchor)| s.execute("comment.add", &json!({"anchor": anchor, "body": body})).unwrap()["id"].as_str().unwrap().to_owned());
    let threads: Vec<String> = threads.collect();
    (s, threads.try_into().unwrap())
}

// slide.review.comments/kept: a slide deleted with comments on it leaves its threads with the deck,
// last in the list, each naming the slide it was on; undo puts them on their places again.
#[test]
fn the_threads_of_a_deleted_slide_stay_and_undo_puts_them_back() {
    let (mut s, [first, words, third]) = deck();
    let gone = page(&s, 1);
    let before = threads(&mut s);
    s.execute("slide.delete", &json!({"ids": [gone]})).unwrap();
    let listed = threads(&mut s);
    assert_eq!(listed.iter().map(|t| t["id"].as_str().unwrap()).collect::<Vec<_>>(), [&first, &third, &words], "in deck order, then the kept one");
    let kept = &listed[2];
    assert_eq!(kept["orphaned"], true, "{kept}");
    assert_eq!((&kept["anchor"]["page"], &kept["anchor"]["label"]), (&json!(gone), &json!("Slide 2")), "it names what it was on: {kept}");
    assert_eq!(kept["anchor"]["quote"], "lights", "{kept}");
    assert!(kept["anchor"].get("ids").is_none() && kept["anchor"].get("range").is_none(), "nothing it names is still there: {kept}");
    assert_eq!(kept["comments"], before.iter().find(|t| t["id"] == words.as_str()).unwrap()["comments"], "its comments are as they were");
    assert!(listed[..2].iter().all(|t| t.get("orphaned").is_none()), "{listed:?}");

    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(threads(&mut s), before, "undone, every thread is where it was");
    s.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(threads(&mut s), listed);
}

// slide.review.comments/kept: a kept thread is answered, resolved, shown and deleted as any other,
// has no slide to go to, and goes back on a slide by `comment.move`.
#[test]
fn a_kept_thread_is_answered_resolved_moved_and_deleted() {
    let (mut s, [first, words, third]) = deck();
    let gone = page(&s, 1);
    s.execute("slide.delete", &json!({"ids": [gone]})).unwrap();
    s.execute("comment.reply", &json!({"id": words, "body": "Seen"})).unwrap();
    s.execute("comment.resolve", &json!({"id": words})).unwrap();
    let kept = thread(&mut s, &words);
    assert_eq!((kept["comments"].as_array().unwrap().len(), &kept["resolved"], &kept["orphaned"]), (2, &json!(true), &json!(true)), "{kept}");

    assert_eq!(s.execute("comment.goto", &json!({"id": words})).unwrap(), json!({"id": words}), "it has no slide to show");
    s.execute("slide.go", &json!({"index": 0})).unwrap();
    let mut stepped = Vec::new();
    let mut at = first.clone();
    for _ in 0..2 {
        at = s.execute("comment.next", &json!({"id": at})).unwrap()["id"].as_str().unwrap().to_owned();
        stepped.push(at.clone());
    }
    assert_eq!(stepped, [third.clone(), first.clone()], "next goes through the threads that have a slide");

    let refused = s.execute("comment.move", &json!({"id": words, "anchor": {"point": {"x": 5, "y": 5}}})).unwrap_err().to_string();
    assert!(refused.contains("page"), "a point alone says no slide: {refused}");
    let to = page(&s, 1);
    s.execute("comment.move", &json!({"id": words, "anchor": {"page": to, "point": {"x": 5, "y": 5}}})).unwrap();
    let moved = thread(&mut s, &words);
    assert!(moved.get("orphaned").is_none(), "it has a place again: {moved}");
    assert_eq!((&moved["anchor"]["page"], &moved["anchor"]["point"]), (&json!(to), &json!({"x": 5.0, "y": 5.0})), "{moved}");
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(thread(&mut s, &words)["orphaned"], true, "undone, it is kept again");
    s.execute("comment.delete", &json!({"id": words})).unwrap();
    assert_eq!(threads(&mut s).len(), 2);
}

// slide.review.comments/kept: a `.kslide` keeps both kinds of kept thread, what they were on with
// them, and opening it writes nothing.
#[test]
fn a_kslide_keeps_the_threads_whose_place_is_gone() {
    let (mut s, [_, words, third]) = deck();
    let shape = thread(&mut s, &words)["anchor"]["ids"][0].clone();
    s.execute("edit.delete", &json!({"ids": [shape]})).unwrap();
    s.execute("slide.delete", &json!({"ids": [page(&s, 2)]})).unwrap();
    let before = threads(&mut s);
    assert_eq!(before.iter().filter(|t| t["orphaned"] == true).count(), 2, "{before:?}");
    let on_text = thread(&mut s, &words);
    assert_eq!((&on_text["anchor"]["ids"], &on_text["anchor"]["quote"]), (&json!([shape]), &json!("lights")), "{on_text}");
    assert_eq!(on_text["anchor"]["page"], page(&s, 1), "its slide is still there: {on_text}");

    let mut again = reopened(&s);
    assert_eq!(threads(&mut again), before, "the file keeps them as they were listed");
    assert_eq!(thread(&mut again, &third)["anchor"]["label"], "Slide 3");
    assert!(!again.active().unwrap().is_dirty(), "opening it changes nothing");
    // The next edit leaves them.
    again.execute("slide.new", &json!({})).unwrap();
    assert_eq!(threads(&mut again).iter().filter(|t| t["orphaned"] == true).count(), 2);
}

// slide.review.comments/kept: a slide copied, or one whose threads were deleted, leaves no thread
// behind; Delete All Comments deletes the kept ones too.
#[test]
fn only_a_thread_that_had_a_place_is_kept_and_delete_all_takes_it() {
    let (mut s, [_, words, _]) = deck();
    s.execute("comment.delete", &json!({"id": words})).unwrap();
    s.execute("slide.delete", &json!({"ids": [page(&s, 1)]})).unwrap();
    assert_eq!(threads(&mut s).len(), 2, "a deleted thread does not come back with its slide's deletion");
    s.execute("slide.delete", &json!({"ids": [page(&s, 1)]})).unwrap();
    assert_eq!(threads(&mut s).iter().filter(|t| t["orphaned"] == true).count(), 1);
    s.execute("comment.delete", &json!({"all": true})).unwrap();
    assert!(threads(&mut s).is_empty());
    assert!(threads(&mut reopened(&s)).is_empty());
}

// regressions/issue-cut-slide-thread-kept: the thread of a slide that was cut comes back with the
// slide as it is by then, with what was said while it was away; pasted once more, or beside the slide
// it was copied from, the copy's threads are its own and the first ones keep their ids.
#[test]
fn a_cut_slide_pasted_brings_its_thread_back_with_what_was_said_since() {
    let (mut s, [_, words, _]) = deck();
    let shape = thread(&mut s, &words)["anchor"]["ids"][0].clone();
    s.execute("edit.cut", &json!({"scope": "slides"})).unwrap();
    assert_eq!(thread(&mut s, &words)["orphaned"], true);
    s.set_identity(Some(("user:bob".into(), "Bob".into())));
    let reply = s.execute("comment.reply", &json!({"id": words, "body": "Said while it was cut"})).unwrap()["id"].clone();
    s.execute("comment.resolve", &json!({"id": words})).unwrap();
    s.execute("edit.paste", &json!({"scope": "slides"})).unwrap();
    let back = thread(&mut s, &words);
    assert!(back.get("orphaned").is_none(), "it has its place again: {back}");
    assert_eq!((&back["comments"][1]["id"], &back["comments"][1]["body"]), (&reply, &json!("Said while it was cut")), "{back}");
    assert_eq!((&back["resolved"], &back["anchor"]["range"]), (&json!(true), &json!({"start": 9, "end": 15})), "{back}");
    assert_ne!(back["anchor"]["ids"][0], shape, "on the pasted shape");
    assert_eq!(threads(&mut s).len(), 3);

    s.execute("edit.paste", &json!({"scope": "slides"})).unwrap();
    assert_eq!(threads(&mut s).len(), 4, "a second copy has a thread of its own");
    assert_eq!(thread(&mut s, &words), back, "and the first keeps its own");
}

// regressions/issue-cut-slide-thread-kept: only a slide cut from this very deck takes the thread back
// that the deck keeps. One copied, or cut, in another copy of the deck brings its own, with what was
// said there; the deck's kept thread stays as it is.
#[test]
fn a_slide_from_another_copy_of_the_deck_brings_its_own_thread() {
    let (s, [_, words, _]) = deck();
    let bytes = save_bytes(&s.doc().unwrap().doc, "kslide").unwrap();
    for command in ["edit.copy", "edit.cut"] {
        let mut s = Session::new();
        s.set_identity(Some(("user:ann".into(), "Ann".into())));
        let here = s.open_kslide("here.kslide", &bytes, None).unwrap();
        let there = s.open_kslide("there.kslide", &bytes, None).unwrap();
        s.execute("comment.reply", &json!({"id": words, "body": "Said in the other copy"})).unwrap();
        s.execute("slide.go", &json!({"index": 1})).unwrap();
        s.set_active(here);
        s.execute("slide.delete", &json!({"ids": [page(&s, 1)]})).unwrap();
        let kept = thread(&mut s, &words);
        assert_eq!((&kept["orphaned"], kept["comments"].as_array().unwrap().len()), (&json!(true), 1), "{kept}");

        s.set_active(there);
        s.execute(command, &json!({"scope": "slides"})).unwrap();
        s.set_active(here);
        s.execute("edit.paste", &json!({"scope": "slides"})).unwrap();
        assert_eq!(thread(&mut s, &words), kept, "{command}: the deck's own thread stays as it is");
        let listed = threads(&mut s);
        assert_eq!(listed.len(), 4, "{command}: {listed:?}");
        let brought =
            listed.iter().find(|t| t["comments"].as_array().unwrap().len() == 2).unwrap_or_else(|| panic!("{command}: no reply in {listed:?}"));
        assert_ne!(brought["id"], words.as_str(), "{command}: a thread of its own");
        assert_eq!((&brought["comments"][1]["body"], brought.get("orphaned")), (&json!("Said in the other copy"), None), "{command}");
        assert_eq!((&brought["anchor"]["quote"], &brought["anchor"]["range"]), (&json!("lights"), &json!({"start": 9, "end": 15})), "{command}");
    }
}

#[test]
fn a_slide_pasted_before_the_one_it_was_copied_from_takes_none_of_its_threads() {
    let (mut s, [_, words, third]) = deck();
    s.execute("slide.go", &json!({"index": 2})).unwrap();
    s.execute("edit.copy", &json!({"scope": "slides"})).unwrap();
    s.execute("slide.go", &json!({"index": 0})).unwrap();
    let held = |s: &mut Session, id: &str| {
        let thread = thread(s, id);
        (thread["anchor"]["page"].clone(), thread["comments"].clone())
    };
    let before = (held(&mut s, &words), held(&mut s, &third));
    s.execute("edit.paste", &json!({"scope": "slides"})).unwrap();
    assert_eq!(threads(&mut s).len(), 4);
    assert_eq!((held(&mut s, &words), held(&mut s, &third)), before);
}
