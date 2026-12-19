//! Mentions in comments (office-comments-1214 I1): `comment.add`, `comment.reply` and
//! `comment.edit` take the people a comment mentions (`mentions: [{person, name, start, length}]`,
//! UTF-16 units of the body, each where the body says "@" + the name), `comment.list` answers them,
//! and they follow edits of their comment, a save as a .pptx in either form of comment part (by name
//! only: the file holds no user id), the deck turning modern, and the KDM state.

use std::sync::Arc;

use kition_slide_engine::Session;
use kition_slide_engine::cmd::file::{add_opened, save_bytes};
use kition_slide_model::{Comment, SlideFile};
use serde_json::{Value, json};

fn threads(s: &mut Session) -> Vec<Value> {
    s.execute("comment.list", &json!({})).unwrap().as_array().cloned().unwrap()
}

/// The thread whose first comment says `body`.
fn thread(s: &mut Session, body: &str) -> Value {
    threads(s).into_iter().find(|t| t["comments"][0]["body"] == body).unwrap_or_else(|| panic!("no thread says {body:?}"))
}

/// Each comment's (body, mentions) of the thread whose first comment says `body`.
fn said(s: &mut Session, body: &str) -> Vec<(String, Value)> {
    thread(s, body)["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["body"].as_str().unwrap().to_owned(), c.get("mentions").cloned().unwrap_or(json!([]))))
        .collect()
}

/// `said` as a .pptx gives it back: each mention named by its name (the file holds no user id,
/// KitCommon CM-C13; the comments part gives the ids back).
fn by_name(said: Vec<(String, Value)>) -> Vec<(String, Value)> {
    said.into_iter()
        .map(|(body, mentions)| {
            let named = mentions
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|mut m| {
                    m["person"] = m["name"].clone();
                    m
                })
                .collect();
            (body, Value::Array(named))
        })
        .collect()
}

fn mention(person: &str, name: &str, start: usize, length: usize) -> Value {
    json!({"person": person, "name": name, "start": start, "length": length})
}

fn new_deck() -> Session {
    let mut s = Session::with_new();
    s.set_identity(Some(("user:ann".into(), "Ann Lee".into())));
    s
}

/// `s` saved as `format` and opened again.
fn reopened(s: &Session, format: &str) -> Session {
    let bytes = save_bytes(&s.doc().unwrap().doc, format).unwrap();
    let mut again = Session::new();
    if format == "kslide" {
        again.open_kslide("deck.kslide", &bytes, None).unwrap();
    } else {
        add_opened(&mut again, "deck.pptx", None, kition_slide_pptx::import(&bytes).unwrap());
    }
    again
}

// slide.review.comments/mentions: the commands take mentions where the body says them (counted
// in UTF-16 units), refuse any other, and comment.list answers them.
#[test]
fn mentions_are_taken_where_the_body_says_them_and_listed() {
    let mut s = new_deck();
    // "😀 " is three UTF-16 units: "@Zoë" starts at 3.
    let body = "😀 @Zoë and @Bob Stone, please check";
    let zoe = mention("user:zoe", "Zoë", 3, 4);
    let bob = mention("user:bob", "Bob Stone", 12, 10);
    let added = s.execute("comment.add", &json!({"body": body, "mentions": [zoe, bob]})).unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    assert_eq!(said(&mut s, body), [(body.to_owned(), json!([zoe, bob]))]);
    let reply = mention("user:ann", "Ann Lee", 6, 8);
    s.execute("comment.reply", &json!({"id": id, "body": "Done, @Ann Lee", "mentions": [reply]})).unwrap();
    assert_eq!(said(&mut s, body)[1], ("Done, @Ann Lee".to_owned(), json!([reply])));
    // A comment without mentions lists none.
    s.execute("comment.reply", &json!({"id": id, "body": "No one"})).unwrap();
    assert!(thread(&mut s, body)["comments"][2].get("mentions").is_none());

    for (why, mentions) in [
        ("the text there is not \"@\" + the name", json!([mention("user:zoe", "Zoe", 3, 4)])),
        ("counted in characters, not UTF-16 units", json!([mention("user:zoe", "Zoë", 2, 4)])),
        ("past the text", json!([mention("user:zoe", "Zoë", 40, 4)])),
        ("overlapping", json!([mention("user:zoe", "Zoë", 3, 4), mention("user:zoe", "Zoë", 3, 4)])),
        ("no person", json!([{"name": "Zoë", "start": 3, "length": 4}])),
        ("not a list", json!({"person": "user:zoe"})),
        ("a length that is not a number", json!([{"person": "user:zoe", "name": "Zoë", "start": 3, "length": "4"}])),
    ] {
        assert!(s.execute("comment.add", &json!({"body": body, "mentions": mentions})).is_err(), "refused: {why}");
        assert!(s.execute("comment.reply", &json!({"id": id, "body": body, "mentions": mentions})).is_err(), "refused: {why}");
    }
    assert_eq!(threads(&mut s).len(), 1, "a refused command adds nothing");
}

// slide.review.comments/mentions: editing a comment without `mentions` keeps each mention its
// edit leaves alone (moving it with the text) and drops one the edit touches; with `mentions` the
// comment holds those.
#[test]
fn mentions_follow_edits_of_their_comment() {
    let mut s = new_deck();
    let body = "Ask @Bob and @Cy";
    let added =
        s.execute("comment.add", &json!({"body": body, "mentions": [mention("user:bob", "Bob", 4, 4), mention("user:cy", "Cy", 13, 3)]})).unwrap();
    let (id, head) = (added["id"].as_str().unwrap().to_owned(), added["comment"].as_str().unwrap().to_owned());
    let mentions = |s: &mut Session| threads(s)[0]["comments"][0].get("mentions").cloned().unwrap_or(json!([]));

    // Text typed before both moves both.
    s.execute("comment.edit", &json!({"id": id, "comment": head, "body": "Please ask @Bob and @Cy"})).unwrap();
    assert_eq!(mentions(&mut s), json!([mention("user:bob", "Bob", 11, 4), mention("user:cy", "Cy", 20, 3)]));
    // Text changed between them leaves the first and moves the second.
    s.execute("comment.edit", &json!({"id": id, "comment": head, "body": "Please ask @Bob, then @Cy"})).unwrap();
    assert_eq!(mentions(&mut s), json!([mention("user:bob", "Bob", 11, 4), mention("user:cy", "Cy", 22, 3)]));
    // An edit of a mention's own text drops it.
    s.execute("comment.edit", &json!({"id": id, "comment": head, "body": "Please ask @Rob, then @Cy"})).unwrap();
    assert_eq!(mentions(&mut s), json!([mention("user:cy", "Cy", 22, 3)]));
    // Undo brings the mention back with its text.
    s.execute("edit.undo", &json!({})).unwrap();
    assert_eq!(mentions(&mut s), json!([mention("user:bob", "Bob", 11, 4), mention("user:cy", "Cy", 22, 3)]));
    // Given mentions replace the comment's, checked against the new text.
    let given = json!([mention("user:dee", "Dee", 0, 4)]);
    s.execute("comment.edit", &json!({"id": id, "comment": head, "body": "@Dee instead", "mentions": given})).unwrap();
    assert_eq!(mentions(&mut s), given);
    assert!(s.execute("comment.edit", &json!({"id": id, "comment": head, "body": "No one", "mentions": given})).is_err());
    s.execute("comment.edit", &json!({"id": id, "comment": head, "body": "No one", "mentions": []})).unwrap();
    assert_eq!(mentions(&mut s), json!([]));
}

/// A deck as read from a .pptx with a legacy comment.
fn legacy_deck() -> SlideFile {
    let mut p = kition_slide_model::defaults::new_slide_file(None);
    Arc::make_mut(&mut p.slides[0]).comments = vec![Comment {
        author: "Bob Stone".into(),
        text: "Read".into(),
        date: "2026-09-09T14:21:45.983".into(),
        x: 20.0,
        y: 20.0,
        ..Default::default()
    }];
    p
}

/// Whether a saved package holds a part whose name starts with `prefix`.
fn has_part(bytes: &[u8], prefix: &str) -> bool {
    bytes.windows(prefix.len()).any(|w| w == prefix.as_bytes())
}

// slide.review.comments/mentions-saved: mentions survive a save as a .pptx with modern comments,
// one with legacy comments, the deck turning modern, and the KDM state (a .kslide).
#[test]
fn mentions_survive_saves_in_either_form_and_the_kdm_state() {
    let mut s = new_deck();
    let body = "@Bob Stone, see this";
    let added = s.execute("comment.add", &json!({"body": body, "mentions": [mention("user:bob", "Bob Stone", 0, 10)]})).unwrap();
    let id = added["id"].as_str().unwrap().to_owned();
    s.execute("comment.reply", &json!({"id": id, "body": "Seen, @Ann Lee", "mentions": [mention("user:ann", "Ann Lee", 6, 8)]})).unwrap();
    let before = said(&mut s, body);
    assert_eq!(said(&mut reopened(&s, "pptx"), body), by_name(before), "a modern .pptx keeps them, by name");
    // The KDM state keeps them too.
    s.version().unwrap();
    s.execute("comment.reply", &json!({"id": id, "body": "And @Cy", "mentions": [mention("user:cy", "Cy", 4, 3)]})).unwrap();
    let with_kdm_state = said(&mut s, body);
    assert_eq!(with_kdm_state.len(), 3);
    assert_eq!(said(&mut reopened(&s, "kslide"), body), with_kdm_state, "the KDM state keeps them");

    // A legacy deck stays legacy and keeps them.
    let mut s = Session::new();
    add_opened(&mut s, "deck.pptx", None, legacy_deck());
    s.set_identity(Some(("user:ann".into(), "Ann Lee".into())));
    let read = thread(&mut s, "Read")["id"].as_str().unwrap().to_owned();
    s.execute("comment.reply", &json!({"id": read, "body": "Thanks @Bob Stone", "mentions": [mention("user:bob", "Bob Stone", 7, 10)]})).unwrap();
    let bytes = save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
    assert!(has_part(&bytes, "ppt/comments/comment1.xml") && !has_part(&bytes, "ppt/comments/modernComment"), "saved with legacy comments");
    let before = said(&mut s, "Read");
    assert_eq!(said(&mut reopened(&s, "pptx"), "Read"), by_name(before.clone()), "a legacy .pptx keeps them, by name");
    // Resolved, the deck turns modern and keeps them.
    s.execute("comment.resolve", &json!({"id": read})).unwrap();
    let bytes = save_bytes(&s.doc().unwrap().doc, "pptx").unwrap();
    assert!(has_part(&bytes, "ppt/comments/modernComment"), "saved with modern comments");
    assert_eq!(said(&mut reopened(&s, "pptx"), "Read"), by_name(before), "turned modern, it keeps them, by name");
}
