//! slide.review.comments/sample-matrix: the comment sample generator
//! (`examples/comment_samples`) runs its scenarios through the engine's commands, and each saved
//! .pptx opens again with the comments it was saved with, so the generator a conformance checker
//! reads cannot rot.

#[allow(dead_code)]
#[path = "../examples/comment_samples/scenarios.rs"]
mod scenarios;

/// The scenarios run here: one of each kind of anchor and edit, both forms of comment parts, the
/// two roles and the characters XML escapes. The rest (2,000 threads, 30 slides) are the
/// generator's own run.
const GATED: &[&str] = &[
    "new-slide-comment",
    "shape-comment",
    "text-range-comment",
    "reply-chain",
    "edited-comments",
    "deleted-comments",
    "moved-comments",
    "reopened-thread",
    "shape-deleted",
    "slides-reordered",
    "slides-duplicated",
    "slides-deleted",
    "legacy-stays-legacy",
    "legacy-turns-modern",
    "xml-special-characters",
    "authors-emoji",
    "editor-role",
    "commenter-role",
    "spec-modern-shape",
    "spec-modern-text",
    "spec-both-forms",
    "stale-anchor",
    "mentions-modern",
    "mentions-legacy",
    "mentions-turn-modern",
];

#[test]
fn the_sample_scenarios_save_decks_that_reopen_with_the_same_comments() {
    for name in GATED {
        let (_, scenario) = scenarios::MATRIX.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no scenario {name}"));
        let samples = scenario().unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!samples.is_empty(), "{name} saved nothing");
        for sample in &samples {
            assert!(sample.comments.as_array().is_some_and(|threads| !threads.is_empty()), "{}: no threads", sample.name);
            let again = scenarios::reopened(sample).unwrap_or_else(|error| panic!("{}: {error}", sample.name));
            assert_eq!(again, by_name(&sample.comments), "{} reopens with the comments it was saved with", sample.name);
        }
    }
}

/// `comments` as a .pptx holds them: it names a mentioned person by name only, so a mention read
/// back has its name as its person (a .pptx carries no user ids, e730185).
fn by_name(comments: &serde_json::Value) -> serde_json::Value {
    let mut comments = comments.clone();
    for thread in comments.as_array_mut().into_iter().flatten() {
        for comment in thread["comments"].as_array_mut().into_iter().flatten() {
            for mention in comment.get_mut(2).and_then(serde_json::Value::as_array_mut).into_iter().flatten() {
                mention["person"] = mention["name"].clone();
            }
        }
    }
    comments
}

/// A deck from elsewhere gets one reply and keeps every thread it had.
#[test]
fn an_input_deck_gets_one_reply_and_keeps_its_threads() {
    let base = scenarios::MATRIX.iter().find(|(n, _)| *n == "spec-legacy-threaded").map(|(_, s)| s).unwrap_or_else(|| panic!("scenario"));
    let input = base().unwrap_or_else(|error| panic!("{error}")).remove(0);
    let sample = scenarios::reply_to_input("legacy", &input.bytes).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(sample.name, "roundtrip-legacy");
    let before = input.comments.as_array().map_or(0, Vec::len);
    let threads = sample.comments.as_array().unwrap_or_else(|| panic!("threads"));
    assert_eq!(threads.len(), before);
    let first = threads[0]["comments"].as_array().unwrap_or_else(|| panic!("comments"));
    assert_eq!(first.last().unwrap_or_else(|| panic!("a reply"))[1], "A reply written in Kition");
    assert_eq!(scenarios::reopened(&sample).unwrap_or_else(|error| panic!("{error}")), sample.comments);
}
