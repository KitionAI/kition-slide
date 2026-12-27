//! The scenarios of the comment sample generator (`main.rs`) and its gating test
//! (`tests/comment_samples.rs`): each one drives the engine through its commands, as a person or an
//! agent would, and saves the deck as a .pptx. Only Kition Slide's own output: an input a scenario
//! opens is a package Kition saved with comment parts written by hand from ISO/IEC 29500 §19.4 and
//! [MS-PPTX] put in.

use std::io::{Read, Write};

use kition_kit::KitDocument;
use kition_slide_engine::Origin;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

/// A saved deck, named after its scenario, with the comments the .pptx is to hold: those of the deck
/// when it was saved ([`summary`]), as such a file has a place for them.
pub struct Sample {
    pub name: String,
    pub bytes: Vec<u8>,
    pub comments: Value,
}

type Scenario = fn() -> Result<Vec<Sample>, String>;

/// Every scenario, by the name of its first file.
pub const MATRIX: &[(&str, Scenario)] = &[
    ("new-slide-comment", new_slide_comment),
    ("point-comment", point_comment),
    ("shape-comment", shape_comment),
    ("text-range-comment", text_range_comment),
    ("reply-chain", reply_chain),
    ("edited-comments", edited_comments),
    ("deleted-comments", deleted_comments),
    ("moved-comments", moved_comments),
    ("resolved-thread", resolved_thread),
    ("reopened-thread", reopened_thread),
    ("shape-moved", shape_moved),
    ("shape-deleted", shape_deleted),
    ("slides-reordered", slides_reordered),
    ("slides-duplicated", slides_duplicated),
    ("slides-deleted", slides_deleted),
    ("legacy-stays-legacy", legacy_stays_legacy),
    ("legacy-turns-modern", legacy_turns_modern),
    ("many-slides", many_slides),
    ("authors-cjk", authors_cjk),
    ("authors-emoji", authors_emoji),
    ("authors-rtl", authors_rtl),
    ("xml-special-characters", xml_special_characters),
    ("long-body", long_body),
    ("two-thousand-threads", two_thousand_threads),
    ("editor-role", editor_role),
    ("commenter-role", commenter_role),
    ("spec-legacy-threaded", spec_legacy_threaded),
    ("spec-modern-shape", spec_modern_shape),
    ("spec-modern-text", spec_modern_text),
    ("spec-both-forms", spec_both_forms),
    ("stale-anchor", stale_anchor),
    ("mentions-modern", mentions_modern),
    ("mentions-legacy", mentions_legacy),
    ("mentions-turn-modern", mentions_turn_modern),
];

pub fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Result<Value, String> {
    doc.execute(command, params).map_err(|error| format!("{command}: {error}"))
}

fn string(value: &Value, key: &str) -> Result<String, String> {
    value[key].as_str().map(str::to_owned).ok_or_else(|| format!("no `{key}` in {value}"))
}

/// Every comment thread of the deck as `comment.list` answers it, without what a save names anew
/// (ids, dates, points): the place of its slide in the deck, from 0 (null: its slide is gone),
/// whether it is resolved, whether what it was on is gone, its shape and text anchor, and its
/// comments' authors and bodies. A thread that names a slide the deck does not have, and does not
/// say that its place is gone, is an error.
pub fn summary(doc: &mut SlideDocument) -> Result<Value, String> {
    let slides = slide_ids(doc)?;
    let list = run(doc, "comment.list", json!({}))?;
    let threads = list["threads"].as_array().ok_or_else(|| format!("comment.list answered {list}"))?;
    let threads = threads.iter().map(|thread| {
        let anchor = &thread["anchor"];
        let page = slides.iter().position(|slide| *slide == anchor["page"]);
        let orphaned = thread["orphaned"] == true;
        if page.is_none() && !orphaned {
            return Err(format!("a thread is on no slide of the deck ({slides:?}): {thread}"));
        }
        let comments: Vec<Value> = thread["comments"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| json!([c["name"], c["body"], c.get("mentions").cloned().unwrap_or(json!([]))]))
            .collect();
        Ok(json!({
            "page": page,
            "resolved": thread["resolved"],
            "orphaned": orphaned,
            "onShape": anchor.get("ids").is_some(),
            "range": anchor.get("range").cloned().unwrap_or(Value::Null),
            "quote": anchor.get("quote").cloned().unwrap_or(Value::Null),
            "comments": comments,
        }))
    });
    Ok(Value::Array(threads.collect::<Result<Vec<Value>, String>>()?))
}

/// `threads` (as [`summary`] reads them) as a .pptx has a place for them: each comment on its
/// slide. A thread whose slide was deleted is not in the file, and one whose shape was deleted is on
/// its slide, on nothing there. Said of what is saved alone: a file read again is taken as it is.
fn in_a_pptx(threads: &Value) -> Value {
    let on_slides = threads.as_array().into_iter().flatten().filter(|thread| !thread["page"].is_null()).cloned();
    let held = on_slides.map(|mut thread| {
        if thread["orphaned"] == true {
            thread["orphaned"] = json!(false);
            thread["onShape"] = json!(false);
            thread["quote"] = Value::Null;
        }
        thread
    });
    Value::Array(held.collect())
}

/// `doc` saved as a .pptx named `name`.
fn save(doc: &mut SlideDocument, name: &str) -> Result<Sample, String> {
    let comments = in_a_pptx(&summary(doc)?);
    let bytes = doc.save(Some("deck.pptx"))?;
    Ok(Sample { name: name.to_owned(), bytes, comments })
}

/// The comments of `sample` opened again, every one, as [`summary`] reads them.
pub fn reopened(sample: &Sample) -> Result<Value, String> {
    let mut doc = SlideDocument::open(&format!("{}.pptx", sample.name), &sample.bytes)?;
    summary(&mut doc)
}

/// A new deck (`deck.pptx`) written as `name`, the person `me`.
fn new_deck(me: &str, name: &str) -> Result<SlideDocument, String> {
    let mut doc = SlideDocument::create("deck.pptx", 960, 540)?;
    doc.set_identity(me, name);
    Ok(doc)
}

/// A rectangle with `text` on the current slide; answers its id.
fn rect(doc: &mut SlideDocument, x: u32, text: &str) -> Result<Value, String> {
    Ok(run(doc, "shape.insert", json!({"preset": "rect", "frame": {"x": x, "y": 220, "width": 260, "height": 100}, "text": text}))?["id"].clone())
}

/// Starts a thread with `body` at `anchor`, whose `slide` says the slide by its place in the deck,
/// from 0; answers its id.
fn add(doc: &mut SlideDocument, body: &str, mut anchor: Value) -> Result<String, String> {
    if let Some(at) = anchor.as_object_mut().and_then(|members| members.remove("slide")) {
        anchor["page"] = page(doc, at.as_u64().and_then(|at| usize::try_from(at).ok()).ok_or_else(|| format!("no slide {at}"))?)?;
    }
    string(&run(doc, "comment.add", json!({"body": body, "anchor": anchor}))?, "id")
}

/// The id of the slide at `index`, as an anchor's `page` names it.
fn page(doc: &mut SlideDocument, index: usize) -> Result<Value, String> {
    slide_ids(doc)?.get(index).cloned().ok_or_else(|| format!("no slide {index}"))
}

/// Answers `body` in `thread`; answers the new comment's id.
fn reply(doc: &mut SlideDocument, thread: &str, body: &str) -> Result<String, String> {
    string(&run(doc, "comment.reply", json!({"id": thread, "body": body}))?, "id")
}

/// The id of the first comment of `thread`.
fn head_of(doc: &mut SlideDocument, thread: &str) -> Result<String, String> {
    let list = run(doc, "comment.list", json!({}))?;
    let found = list["threads"].as_array().into_iter().flatten().find(|t| t["id"] == thread);
    found.map(|t| string(&t["comments"][0], "id")).unwrap_or_else(|| Err(format!("no thread {thread}")))
}

/// The id of the thread whose first comment says `body`.
fn thread_saying(doc: &mut SlideDocument, body: &str) -> Result<String, String> {
    let list = run(doc, "comment.list", json!({}))?;
    let thread = list["threads"].as_array().into_iter().flatten().find(|t| t["comments"][0]["body"] == body);
    thread.map(|t| string(t, "id")).unwrap_or_else(|| Err(format!("no thread says {body:?}")))
}

/// A new deck with `count` slides (the first a title slide, the others blank), each with a
/// rectangle saying "Slide n"; answers the deck and the rectangles' ids.
fn deck_of(count: usize) -> Result<(SlideDocument, Vec<Value>), String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let mut shapes = vec![rect(&mut doc, 80, "Slide 1")?];
    for n in 2..=count {
        run(&mut doc, "slide.new", json!({"layout": "blank"}))?;
        shapes.push(rect(&mut doc, 80, &format!("Slide {n}"))?);
    }
    run(&mut doc, "slide.go", json!({"index": 0}))?;
    Ok((doc, shapes))
}

fn new_slide_comment() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    add(&mut doc, "Is this the final title?", json!({"slide": 0}))?;
    Ok(vec![save(&mut doc, "new-slide-comment")?])
}

fn point_comment() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    add(&mut doc, "Too close to the edge", json!({"slide": 0, "point": {"x": 840, "y": 470}}))?;
    Ok(vec![save(&mut doc, "point-comment")?])
}

fn shape_comment() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let shape = rect(&mut doc, 80, "Quarterly results")?;
    add(&mut doc, "Use the audited numbers", json!({"ids": [shape]}))?;
    Ok(vec![save(&mut doc, "shape-comment")?])
}

/// A thread on "lights" of "Northern lights", saved; then text typed before and in it and deleted
/// from it, saved again.
fn text_range_comment() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let shape = rect(&mut doc, 80, "Northern lights")?;
    add(&mut doc, "Say aurora here", json!({"ids": [shape], "range": {"start": 9, "end": 15}}))?;
    let before = save(&mut doc, "text-range-comment")?;
    run(&mut doc, "text.edit", json!({"id": shape, "at": [0, 0]}))?;
    run(&mut doc, "text.insert", json!({"text": "The "}))?;
    run(&mut doc, "text.edit", json!({"id": shape, "at": [0, 16]}))?;
    run(&mut doc, "text.insert", json!({"text": "XY"}))?;
    run(&mut doc, "text.select", json!({"anchor": [0, 16], "caret": [0, 18]}))?;
    run(&mut doc, "text.delete", json!({"direction": "backward"}))?;
    run(&mut doc, "text.edit", json!({"id": shape, "end": true}))?;
    run(&mut doc, "text.insert", json!({"text": " tonight"}))?;
    run(&mut doc, "text.exit", json!({}))?;
    Ok(vec![before, save(&mut doc, "text-range-after-edit")?])
}

/// A thread with three replies by three people.
fn reply_chain() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let thread = add(&mut doc, "Can we cut this slide?", json!({"slide": 0}))?;
    doc.set_identity("user:bob", "Bob Stone");
    reply(&mut doc, &thread, "I would keep it")?;
    doc.set_identity("user:cho", "Cho Park");
    reply(&mut doc, &thread, "Shorten it instead")?;
    doc.set_identity("user:ann", "Ann Lee");
    reply(&mut doc, &thread, "Agreed, shortening it")?;
    Ok(vec![save(&mut doc, "reply-chain")?])
}

/// A thread's first comment and a reply, each edited by its author.
fn edited_comments() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let thread = add(&mut doc, "Chek the date", json!({"slide": 0}))?;
    let head = head_of(&mut doc, &thread)?;
    doc.set_identity("user:bob", "Bob Stone");
    let answer = reply(&mut doc, &thread, "Its fine")?;
    run(&mut doc, "comment.edit", json!({"id": answer, "body": "It is fine: 14 December"}))?;
    doc.set_identity("user:ann", "Ann Lee");
    run(&mut doc, "comment.edit", json!({"id": head, "body": "Check the date"}))?;
    Ok(vec![save(&mut doc, "edited-comments")?])
}

/// A reply and a whole thread deleted, two threads left.
fn deleted_comments() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let kept = add(&mut doc, "Kept thread", json!({"slide": 0, "point": {"x": 100, "y": 100}}))?;
    let gone = add(&mut doc, "Deleted thread", json!({"slide": 0, "point": {"x": 300, "y": 100}}))?;
    add(&mut doc, "Another kept thread", json!({"slide": 0, "point": {"x": 500, "y": 100}}))?;
    reply(&mut doc, &kept, "Kept reply")?;
    let answer = reply(&mut doc, &kept, "Deleted reply")?;
    run(&mut doc, "comment.delete", json!({"id": answer}))?;
    run(&mut doc, "comment.delete", json!({"id": gone}))?;
    Ok(vec![save(&mut doc, "deleted-comments")?])
}

/// Threads moved to another point, onto a shape, and to another slide.
fn moved_comments() -> Result<Vec<Sample>, String> {
    let (mut doc, shapes) = deck_of(2)?;
    let to_point = add(&mut doc, "Moved to a point", json!({"slide": 0, "point": {"x": 20, "y": 20}}))?;
    let to_shape = add(&mut doc, "Moved onto a shape", json!({"slide": 0, "point": {"x": 40, "y": 40}}))?;
    let to_slide = add(&mut doc, "Moved to slide 2", json!({"slide": 0}))?;
    run(&mut doc, "comment.move", json!({"id": to_point, "anchor": {"point": {"x": 600, "y": 400}}}))?;
    run(&mut doc, "comment.move", json!({"id": to_shape, "anchor": {"ids": [shapes[0]]}}))?;
    let second = page(&mut doc, 1)?;
    run(&mut doc, "comment.move", json!({"id": to_slide, "anchor": {"page": second, "ids": [shapes[1]]}}))?;
    Ok(vec![save(&mut doc, "moved-comments")?])
}

fn resolved_thread() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let thread = add(&mut doc, "Fix the typo", json!({"slide": 0}))?;
    doc.set_identity("user:bob", "Bob Stone");
    reply(&mut doc, &thread, "Fixed")?;
    run(&mut doc, "comment.resolve", json!({"id": thread}))?;
    add(&mut doc, "Still open", json!({"slide": 0, "point": {"x": 400, "y": 300}}))?;
    Ok(vec![save(&mut doc, "resolved-thread")?])
}

fn reopened_thread() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let thread = add(&mut doc, "Fix the typo", json!({"slide": 0}))?;
    run(&mut doc, "comment.resolve", json!({"id": thread}))?;
    doc.set_identity("user:bob", "Bob Stone");
    run(&mut doc, "comment.resolve", json!({"id": thread, "resolved": false}))?;
    reply(&mut doc, &thread, "Not fixed on slide 1 yet")?;
    Ok(vec![save(&mut doc, "reopened-thread")?])
}

fn shape_moved() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let shape = rect(&mut doc, 80, "Moves")?;
    add(&mut doc, "On the moving box", json!({"ids": [shape]}))?;
    run(&mut doc, "shape.move", json!({"ids": [shape], "dx": 300, "dy": 120}))?;
    Ok(vec![save(&mut doc, "shape-moved")?])
}

/// A thread on a shape that is then deleted.
fn shape_deleted() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let shape = rect(&mut doc, 80, "Deleted box")?;
    let kept = rect(&mut doc, 420, "Kept box")?;
    let thread = add(&mut doc, "On the deleted box", json!({"ids": [shape]}))?;
    reply(&mut doc, &thread, "A reply on it")?;
    add(&mut doc, "On the kept box", json!({"ids": [kept]}))?;
    run(&mut doc, "edit.delete", json!({"ids": [shape]}))?;
    Ok(vec![save(&mut doc, "shape-deleted")?])
}

/// Three slides, each with a thread on its slide and one on its shape.
fn three_commented_slides() -> Result<(SlideDocument, Vec<Value>), String> {
    let (mut doc, shapes) = deck_of(3)?;
    for (index, shape) in shapes.iter().enumerate() {
        add(&mut doc, &format!("On slide {}", index + 1), json!({"slide": index}))?;
        add(&mut doc, &format!("On the box of slide {}", index + 1), json!({"slide": index, "ids": [shape]}))?;
    }
    Ok((doc, shapes))
}

fn slide_ids(doc: &mut SlideDocument) -> Result<Vec<Value>, String> {
    let inspected = doc.inspect()?;
    let slides = inspected["slides"].as_array().ok_or_else(|| format!("no slides in {inspected}"))?;
    Ok(slides.iter().map(|slide| slide["id"].clone()).collect())
}

fn slides_reordered() -> Result<Vec<Sample>, String> {
    let (mut doc, _) = three_commented_slides()?;
    let ids = slide_ids(&mut doc)?;
    run(&mut doc, "slide.move", json!({"ids": [ids[2]], "to": 1}))?;
    Ok(vec![save(&mut doc, "slides-reordered")?])
}

fn slides_duplicated() -> Result<Vec<Sample>, String> {
    let (mut doc, _) = three_commented_slides()?;
    let ids = slide_ids(&mut doc)?;
    run(&mut doc, "slide.duplicate", json!({"ids": [ids[0], ids[1]]}))?;
    Ok(vec![save(&mut doc, "slides-duplicated")?])
}

fn slides_deleted() -> Result<Vec<Sample>, String> {
    let (mut doc, _) = three_commented_slides()?;
    let ids = slide_ids(&mut doc)?;
    run(&mut doc, "slide.delete", json!({"ids": [ids[1]]}))?;
    Ok(vec![save(&mut doc, "slides-deleted")?])
}

/// A deck read with legacy comments (a thread with replies through threading information) that
/// gets a new thread and a reply: it stays legacy.
fn legacy_stays_legacy() -> Result<Vec<Sample>, String> {
    let mut doc = SlideDocument::open("legacy.pptx", &legacy_package()?)?;
    doc.set_identity("user:dee", "Dee Grant");
    let thread = thread_saying(&mut doc, "One")?;
    reply(&mut doc, &thread, "A reply written in Kition")?;
    let added = add(&mut doc, "A thread written in Kition", json!({"slide": 1, "point": {"x": 200, "y": 150}}))?;
    reply(&mut doc, &added, "And its reply")?;
    Ok(vec![save(&mut doc, "legacy-stays-legacy")?])
}

/// The same legacy deck with a thread resolved and one put on a shape: every slide's comments
/// turn modern.
fn legacy_turns_modern() -> Result<Vec<Sample>, String> {
    let mut doc = SlideDocument::open("legacy.pptx", &legacy_package()?)?;
    doc.set_identity("user:dee", "Dee Grant");
    let thread = thread_saying(&mut doc, "One")?;
    run(&mut doc, "comment.resolve", json!({"id": thread}))?;
    let shape = run(&mut doc, "slide.inspect", json!({"index": 1}))?["shapes"][0]["id"].clone();
    add(&mut doc, "On the box of slide 2", json!({"slide": 1, "ids": [shape]}))?;
    Ok(vec![save(&mut doc, "legacy-turns-modern")?])
}

/// Thirty slides, each with one to three threads.
fn many_slides() -> Result<Vec<Sample>, String> {
    let (mut doc, shapes) = deck_of(30)?;
    for (index, shape) in shapes.iter().enumerate() {
        let thread = add(&mut doc, &format!("Slide {} needs a source", index + 1), json!({"slide": index}))?;
        if index % 2 == 0 {
            add(&mut doc, &format!("Box {} is off by a pixel", index + 1), json!({"slide": index, "ids": [shape]}))?;
        }
        if index % 3 == 0 {
            reply(&mut doc, &thread, "Added")?;
            run(&mut doc, "comment.resolve", json!({"id": thread}))?;
        }
    }
    Ok(vec![save(&mut doc, "many-slides")?])
}

/// A thread by each of `people` (principal, display name, what they say), each replying to the
/// one before.
fn people_say(file: &str, people: &[(&str, &str, &str)]) -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:host", "Host")?;
    let shape = rect(&mut doc, 80, people.first().map_or("", |p| p.2))?;
    let mut previous: Option<String> = None;
    for (at, (me, name, says)) in people.iter().enumerate() {
        doc.set_identity(me, name);
        let thread = add(&mut doc, says, json!({"slide": 0, "point": {"x": 60 + at * 120, "y": 60}}))?;
        if let Some(thread) = &previous {
            reply(&mut doc, thread, says)?;
        }
        previous = Some(thread);
    }
    add(&mut doc, people.first().map_or("", |p| p.2), json!({"ids": [shape]}))?;
    Ok(vec![save(&mut doc, file)?])
}

fn authors_cjk() -> Result<Vec<Sample>, String> {
    people_say(
        "authors-cjk",
        &[
            ("user:zhang", "张伟", "这一页的数据需要核对。"),
            ("user:sato", "佐藤花子", "グラフの凡例を確認してください。"),
            ("user:kim", "김민준", "제목을 더 짧게 해 주세요."),
        ],
    )
}

fn authors_emoji() -> Result<Vec<Sample>, String> {
    people_say(
        "authors-emoji",
        &[
            ("user:zoe", "Zoë 🦊", "Looks great 👍🏽 🎉"),
            ("user:dev", "👩‍💻 Dev Team", "Shipping it 🚀 — 🇯🇵 🏳️‍🌈"),
            ("user:astral", "𝒜𝓈𝓉𝓇𝒶𝓁", "Outside the basic plane: 𝄞 𐐷 🀄"),
        ],
    )
}

fn authors_rtl() -> Result<Vec<Sample>, String> {
    people_say(
        "authors-rtl",
        &[
            ("user:maryam", "مريم الأحمد", "يرجى مراجعة هذا العنوان."),
            ("user:noa", "נועה כהן", "צריך לעדכן את התאריך."),
            ("user:mixed", "Sam سام", "Mixed: 2026 عام and English, then עברית."),
        ],
    )
}

fn xml_special_characters() -> Result<Vec<Sample>, String> {
    people_say(
        "xml-special-characters",
        &[
            ("user:oneil", "O'Neil & \"Partners\" <QA>", "Fish & chips <b>not bold</b> \"quoted\" 'single' ]]> &amp; &#38; <!-- -->"),
            ("user:brackets", "<script>alert('x')</script>", "a < b > c & d; 5 > 3 && 2 < 4"),
            ("user:tabs", "Tab\tand line", "First line\nSecond line\twith a tab"),
        ],
    )
}

/// A thread whose body has 10,000 characters, and a reply as long.
fn long_body() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let sentence = "The quick brown fox jumps over the lazy dog; 敏捷的棕色狐狸跳过了懒狗。 ";
    let body: String = sentence.chars().cycle().take(10_000).collect();
    let thread = add(&mut doc, &body, json!({"slide": 0}))?;
    let answer: String = body.chars().rev().collect();
    reply(&mut doc, &thread, &answer)?;
    Ok(vec![save(&mut doc, "long-body")?])
}

/// 2,000 threads on 20 slides by seven people: a third with a reply, a quarter resolved.
fn two_thousand_threads() -> Result<Vec<Sample>, String> {
    let (mut doc, _) = deck_of(20)?;
    for i in 0..2000usize {
        doc.set_identity(&format!("user:reviewer-{}", i % 7), &format!("Reviewer {}", i % 7));
        let thread = add(&mut doc, &format!("Thread {i}"), json!({"slide": i % 20, "point": {"x": 10 + (i / 20) % 90 * 10, "y": 10 + i % 20 * 20}}))?;
        if i % 3 == 0 {
            doc.set_identity("user:ann", "Ann Lee");
            reply(&mut doc, &thread, &format!("Reply {i}"))?;
        }
        if i % 4 == 0 {
            run(&mut doc, "comment.resolve", json!({"id": thread}))?;
        }
    }
    Ok(vec![save(&mut doc, "two-thousand-threads")?])
}

/// A person who may edit: adds, replies, resolves and deletes anyone's thread, beside an agent
/// that writes as itself.
fn editor_role() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:bob", "Bob Stone")?;
    let shape = rect(&mut doc, 80, "Plan")?;
    let bobs = add(&mut doc, "Bob's thread", json!({"ids": [shape]}))?;
    // The agent reads the threads and comments on the shape Bob's thread is on, by the id it reads.
    let agent = Origin::agent("agent:reviewer").with_label("Review agent");
    let threads = doc.execute_as("comment.list", json!({}), &agent)?;
    let on = threads["threads"][0]["anchor"]["ids"][0].clone();
    let said = doc.execute_as("comment.add", json!({"body": "The agent's review note", "anchor": {"ids": [on]}}), &agent)?;
    let agents = string(&said, "id")?;
    doc.set_identity("user:ann", "Ann Lee");
    let anns = add(&mut doc, "Ann's thread, to delete", json!({"slide": 0, "point": {"x": 500, "y": 300}}))?;
    doc.set_identity("user:bob", "Bob Stone");
    reply(&mut doc, &agents, "Bob answers the agent")?;
    run(&mut doc, "comment.resolve", json!({"id": agents}))?;
    run(&mut doc, "comment.delete", json!({"id": anns}))?;
    reply(&mut doc, &bobs, "Bob's own reply")?;
    Ok(vec![save(&mut doc, "editor-role")?])
}

/// A person who may only comment, on a KDM state of an editor's deck: their threads, replies and
/// resolution reach the editor's KDM state, which saves.
fn commenter_role() -> Result<Vec<Sample>, String> {
    let mut editor = SlideDocument::create("deck.kslide", 960, 540)?;
    editor.set_identity("user:ann", "Ann Lee");
    let shape = rect(&mut editor, 80, "Budget")?;
    let anns = add(&mut editor, "Ann asks for review", json!({"ids": [shape]}))?;
    let snapshot = editor.snapshot()?;
    let blobs = editor.blobs()?;
    let mut commenter = SlideDocument::open_with_kdm_state("deck.kslide", &[], &snapshot, &blobs)?;
    commenter.set_comment_only("user:cy");
    commenter.set_identity("user:cy", "Cy Commenter");
    if commenter.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 10, "y": 10, "width": 40, "height": 40}})).is_ok() {
        return Err("a commenter inserted a shape".into());
    }
    reply(&mut commenter, &anns, "Reviewed: the totals add up")?;
    let mine = add(&mut commenter, "Cy's own question", json!({"slide": 0, "point": {"x": 600, "y": 120}}))?;
    let answer = reply(&mut commenter, &mine, "Cy's follow-up")?;
    run(&mut commenter, "comment.edit", json!({"id": answer, "body": "Cy's follow-up, edited"}))?;
    run(&mut commenter, "comment.resolve", json!({"id": anns}))?;
    for _ in 0..3 {
        send(&mut commenter, &mut editor)?;
        send(&mut editor, &mut commenter)?;
    }
    Ok(vec![save(&mut editor, "commenter-role")?])
}

fn send(from: &mut SlideDocument, to: &mut SlideDocument) -> Result<(), String> {
    let since = to.version()?;
    let changes = from.export_changes(&since)?;
    to.add_blobs(&from.blobs_since(&since)?)?;
    to.import_changes(&changes)?;
    Ok(())
}

// ---- Packages with comment parts written by hand from ISO/IEC 29500 §19.4 and [MS-PPTX] ----

const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const P188: &str = "http://schemas.microsoft.com/office/powerpoint/2018/8/main";
const AC: &str = "http://schemas.microsoft.com/office/drawing/2013/main/command";
const PC: &str = "http://schemas.microsoft.com/office/powerpoint/2013/main/command";
const THREADING: &str = r#"<p:ext uri="{C676402C-5697-4E1C-873F-D02D1690AC5C}"><p15:threadingInfo xmlns:p15="http://schemas.microsoft.com/office/powerpoint/2012/main" timeZoneBias="-480"><p15:parentCm authorId="0" idx="PARENT"/></p15:threadingInfo></p:ext>"#;

fn parts(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|error| error.to_string())?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|error| error.to_string())?;
        out.push((entry.name().to_owned(), data));
    }
    Ok(out)
}

fn package(parts: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in parts {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).map_err(|error| error.to_string())?;
        zip.write_all(data).map_err(|error| error.to_string())?;
    }
    Ok(zip.finish().map_err(|error| error.to_string())?.into_inner())
}

fn text_of(parts: &[(String, Vec<u8>)], prefix: &str) -> Result<String, String> {
    let (_, data) = parts.iter().find(|(name, _)| name.starts_with(prefix)).ok_or_else(|| format!("no part {prefix}"))?;
    String::from_utf8(data.clone()).map_err(|error| error.to_string())
}

/// Puts `xml` in the first part whose name starts with `prefix`, or adds it as `prefix`.
fn put(parts: &mut Vec<(String, Vec<u8>)>, prefix: &str, xml: &str) {
    match parts.iter_mut().find(|(name, _)| name.starts_with(prefix)) {
        Some((_, data)) => *data = xml.as_bytes().to_vec(),
        None => parts.push((prefix.to_owned(), xml.as_bytes().to_vec())),
    }
}

/// Inserts `xml` before `before` in part `name`.
fn insert(parts: &mut [(String, Vec<u8>)], name: &str, before: &str, xml: &str) -> Result<(), String> {
    let text = text_of(parts, name)?;
    let at = text.rfind(before).ok_or_else(|| format!("no {before} in {name}"))?;
    let edited = format!("{}{xml}{}", &text[..at], &text[at..]);
    let (_, data) = parts.iter_mut().find(|(n, _)| n == name).ok_or_else(|| format!("no part {name}"))?;
    *data = edited.into_bytes();
    Ok(())
}

/// The value of the first `attribute="…"` after `after` in `xml`.
fn attribute(xml: &str, after: &str, attribute: &str) -> Result<String, String> {
    let rest = xml.split(after).nth(1).ok_or_else(|| format!("no {after} in {xml}"))?;
    let value = rest.split(&format!("{attribute}=\"")).nth(1).ok_or_else(|| format!("no {attribute} after {after}"))?;
    Ok(value.split('"').next().unwrap_or_default().to_owned())
}

/// Adds legacy comment part `xml` to slide `slide` (from 1) and the legacy authors part.
fn add_legacy(parts: &mut Vec<(String, Vec<u8>)>, slide: usize, xml: &str, authors: &str) -> Result<(), String> {
    let part = format!("ppt/comments/comment{slide}.xml");
    put(parts, &part, xml);
    insert(
        parts,
        &format!("ppt/slides/_rels/slide{slide}.xml.rels"),
        "</Relationships>",
        &format!(r#"<Relationship Id="rId9{slide:02}" Type="{R}/comments" Target="../comments/comment{slide}.xml"/>"#),
    )?;
    insert(
        parts,
        "[Content_Types].xml",
        "</Types>",
        &format!(r#"<Override PartName="/{part}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.comments+xml"/>"#),
    )?;
    if !parts.iter().any(|(name, _)| name == "ppt/commentAuthors.xml") {
        put(parts, "ppt/commentAuthors.xml", authors);
        insert(
            parts,
            "ppt/_rels/presentation.xml.rels",
            "</Relationships>",
            &format!(r#"<Relationship Id="rId900" Type="{R}/commentAuthors" Target="commentAuthors.xml"/>"#),
        )?;
        insert(
            parts,
            "[Content_Types].xml",
            "</Types>",
            r#"<Override PartName="/ppt/commentAuthors.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml"/>"#,
        )?;
    }
    Ok(())
}

fn legacy_authors() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmAuthorLst xmlns:a="{A}" xmlns:r="{R}" xmlns:p="{P}"><p:cmAuthor id="0" name="Ann Lee" initials="AL" lastIdx="3" clrIdx="0"/><p:cmAuthor id="1" name="Bob Stone" initials="BS" lastIdx="1" clrIdx="1"/></p:cmAuthorLst>"#
    )
}

/// A legacy comment `idx` by author 0 at (`x`, `y`) in the legacy unit, a reply to `parent`.
fn legacy_cm(author: u32, idx: u32, x: u32, y: u32, text: &str, parent: Option<u32>) -> String {
    let threading = parent.map(|parent| format!("<p:extLst>{}</p:extLst>", THREADING.replace("PARENT", &parent.to_string()))).unwrap_or_default();
    format!(
        r#"<p:cm authorId="{author}" dt="2026-09-09T14:2{idx}:45.983" idx="{idx}"><p:pos x="{x}" y="{y}"/><p:text>{text}</p:text>{threading}</p:cm>"#
    )
}

/// A deck of two slides, each with a rectangle, its comments in legacy parts: on slide 1 a thread
/// "One" with a reply and a reply to the reply (threading information), and a comment with an
/// extension Kition does not know; on slide 2 Bob's comment.
fn legacy_package() -> Result<Vec<u8>, String> {
    let (doc, _) = deck_of(2)?;
    let mut parts = parts(&doc.save(Some("deck.pptx"))?)?;
    let first = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmLst xmlns:a="{A}" xmlns:r="{R}" xmlns:p="{P}">{}{}{}<p:cm authorId="0" dt="2026-09-09T15:00:00.000" idx="4"><p:pos x="4000" y="2000"/><p:text>Kept extension</p:text><p:extLst><p:ext uri="{{FFFFFFFF-0000-0000-0000-000000000001}}"><x:mine xmlns:x="urn:example:kept" v="1"/></p:ext></p:extLst></p:cm></p:cmLst>"#,
        legacy_cm(0, 1, 1016, 762, "One", None),
        legacy_cm(0, 2, 10, 10, "Two", Some(1)),
        legacy_cm(0, 3, 10, 10, "Three", Some(2)),
    );
    let second = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmLst xmlns:a="{A}" xmlns:r="{R}" xmlns:p="{P}">{}</p:cmLst>"#,
        legacy_cm(1, 1, 2000, 1500, "Bob's note on slide 2", None)
    );
    add_legacy(&mut parts, 1, &first, &legacy_authors())?;
    add_legacy(&mut parts, 2, &second, &legacy_authors())?;
    package(&parts)
}

/// A new deck with a rectangle saying "Northern lights" and a modern thread on it, saved; answers
/// its parts, the slide's id in the presentation and the rectangle's id and creation id as the
/// comment part names them.
fn modern_base() -> Result<(Vec<(String, Vec<u8>)>, String, String, String), String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    run(&mut doc, "slide.layout", json!({"layout": "blank"}))?;
    let shape = rect(&mut doc, 80, "Northern lights")?;
    add(&mut doc, "placeholder", json!({"ids": [shape]}))?;
    let parts = parts(&doc.save(Some("deck.pptx"))?)?;
    let cm = text_of(&parts, "ppt/comments/modernComment_")?;
    let sld = attribute(&cm, "<pc:sldMk", "sldId")?;
    let sp = attribute(&cm, "<ac:spMk", "id")?;
    let creation = attribute(&cm, "<ac:spMk", "creationId")?;
    Ok((parts, sld, sp, creation))
}

fn modern_authors() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:authorLst xmlns:a="{A}" xmlns:r="{R}" xmlns:p188="{P188}"><p188:author id="{{11111111-2222-3333-4444-555555555555}}" name="Ann Lee" initials="AL" userId="ann@example.com" providerId="AD"/><p188:author id="{{66666666-7777-8888-9999-000000000000}}" name="Bob Stone" initials="BS" userId="Bob Stone" providerId="None"/></p188:authorLst>"#
    )
}

fn modern_package(cms: &str) -> Result<Vec<u8>, String> {
    let (mut parts, _, _, _) = modern_base()?;
    put(&mut parts, "ppt/authors.xml", &modern_authors());
    put(
        &mut parts,
        "ppt/comments/modernComment_",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:cmLst xmlns:a="{A}" xmlns:r="{R}" xmlns:p188="{P188}">{cms}</p188:cmLst>"#
        ),
    );
    package(&parts)
}

/// The hash [MS-ODRAWXML] 1.3.9.1 gives a text: over its UTF-16 code units, `h * 33 + unit`.
fn context_hash(text: &str) -> u32 {
    text.encode_utf16().fold(0u32, |h, unit| h.wrapping_mul(33).wrapping_add(u32::from(unit)))
}

/// `bytes` opened and saved as `name`, with nothing changed.
fn round_trip(name: &str, bytes: &[u8]) -> Result<Vec<Sample>, String> {
    let mut doc = SlideDocument::open(&format!("{name}.pptx"), bytes)?;
    Ok(vec![save(&mut doc, name)?])
}

fn spec_legacy_threaded() -> Result<Vec<Sample>, String> {
    round_trip("spec-legacy-threaded", &legacy_package()?)
}

/// A modern thread on a shape, closed, with a reply, a body of two paragraphs, people from an
/// identity provider and none, and an extension Kition does not know.
fn spec_modern_shape() -> Result<Vec<Sample>, String> {
    let (_, sld, sp, creation) = modern_base()?;
    let cm = format!(
        r#"<p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000" status="closed"><ac:deMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="0" sldId="{sld}"/><ac:spMk id="{sp}" creationId="{creation}"/></ac:deMkLst><p188:pos x="1270000" y="635000"/><p188:replyLst><p188:reply id="{{AAAAAAAA-0000-0000-0000-000000000003}}" authorId="{{66666666-7777-8888-9999-000000000000}}" created="2026-10-19T09:30:00.000"><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>Agreed</a:t></a:r></a:p></p188:txBody></p188:reply></p188:replyLst><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" b="1"/><a:t>Line one</a:t></a:r></a:p><a:p><a:r><a:rPr lang="en-US"/><a:t>Line two</a:t></a:r></a:p></p188:txBody><p188:extLst><p:ext xmlns:p="{P}" uri="{{C1D0A4AA-0000-0000-0000-000000000004}}"><x:mine xmlns:x="urn:example:kept"/></p:ext></p188:extLst></p188:cm>"#
    );
    round_trip("spec-modern-shape", &modern_package(&cm)?)
}

/// A modern thread on "lights" of the rectangle's text, with its text's context (its length and
/// hash, [MS-ODRAWXML] 2.29.3.22 and 1.3.9.1, of the text with a paragraph mark after each
/// paragraph), and an active one on the slide.
fn spec_modern_text() -> Result<Vec<Sample>, String> {
    let (_, sld, sp, creation) = modern_base()?;
    let hash = context_hash("Northern lights\r");
    let cm = format!(
        r#"<p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000"><ac:txMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="1234" sldId="{sld}"/><ac:spMk id="{sp}" creationId="{creation}"/><ac:txMk cp="9" len="6"><ac:context len="16" hash="{hash}"/></ac:txMk></ac:txMkLst><p188:pos x="0" y="0"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>On lights</a:t></a:r></a:p></p188:txBody></p188:cm><p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000002}}" authorId="{{66666666-7777-8888-9999-000000000000}}" created="2026-10-19T09:10:00.000" status="active"><pc:sldMkLst xmlns:pc="{PC}"><pc:docMk/><pc:sldMk cId="0" sldId="{sld}"/></pc:sldMkLst><p188:pos x="1270000" y="635000"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>On the slide</a:t></a:r></a:p></p188:txBody></p188:cm>"#
    );
    round_trip("spec-modern-text", &modern_package(&cm)?)
}

/// A text anchor read with a creation id its shape does not have and a context that does not
/// describe its text: saved, it names the shape's creation id and the context of its text.
fn stale_anchor() -> Result<Vec<Sample>, String> {
    let (_, sld, sp, _) = modern_base()?;
    let cm = format!(
        r#"<p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000"><ac:txMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="0" sldId="{sld}"/><ac:spMk id="{sp}" creationId="{{BBBBBBBB-0000-0000-0000-000000000002}}"/><ac:txMk cp="0" len="8"><ac:context len="99" hash="1"/></ac:txMk></ac:txMkLst><p188:pos x="0" y="0"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>On Northern</a:t></a:r></a:p></p188:txBody></p188:cm>"#
    );
    round_trip("stale-anchor", &modern_package(&cm)?)
}

/// One slide whose comments are in both a modern and a legacy part (the same comment in each,
/// and one only in the legacy part).
fn spec_both_forms() -> Result<Vec<Sample>, String> {
    let (_, sld, _, _) = modern_base()?;
    let cm = format!(
        r#"<p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000" status="active"><pc:sldMkLst xmlns:pc="{PC}"><pc:docMk/><pc:sldMk cId="0" sldId="{sld}"/></pc:sldMkLst><p188:pos x="1270000" y="635000"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Check</a:t></a:r></a:p></p188:txBody></p188:cm>"#
    );
    let mut parts = parts(&modern_package(&cm)?)?;
    let legacy = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmLst xmlns:a="{A}" xmlns:r="{R}" xmlns:p="{P}"><p:cm authorId="0" dt="2026-10-19T09:00:00.000" idx="1"><p:pos x="800" y="400"/><p:text>Check</p:text></p:cm><p:cm authorId="0" dt="2026-10-19T09:05:00.000" idx="2"><p:pos x="10" y="10"/><p:text>Only here</p:text></p:cm></p:cmLst>"#
    );
    add_legacy(&mut parts, 1, &legacy, &legacy_authors())?;
    round_trip("spec-both-forms", &package(&parts)?)
}

/// A mention of `name` (principal `person`) where `body` says "@" + `name`, in UTF-16 units.
fn mention(body: &str, person: &str, name: &str) -> Result<Value, String> {
    let said = format!("@{name}");
    let at = body.find(&said).ok_or_else(|| format!("{body:?} does not say {said:?}"))?;
    Ok(json!({"person": person, "name": name, "start": body[..at].encode_utf16().count(), "length": said.encode_utf16().count()}))
}

/// A thread mentioning two people (one with a CJK name, after an emoji), a reply mentioning its
/// author, and the first comment edited, its mentions given again where the new text has them.
fn mentions_modern() -> Result<Vec<Sample>, String> {
    let mut doc = new_deck("user:ann", "Ann Lee")?;
    let shape = rect(&mut doc, 80, "Budget")?;
    let body = "🙂 @张伟 and @Bob Stone: check the totals";
    let mentions = json!([mention(body, "user:zhang", "张伟")?, mention(body, "user:bob", "Bob Stone")?]);
    let added = run(&mut doc, "comment.add", json!({"body": body, "anchor": {"ids": [shape]}, "mentions": mentions}))?;
    let thread = string(&added, "id")?;
    let head = head_of(&mut doc, &thread)?;
    doc.set_identity("user:bob", "Bob Stone");
    let answer = "Checked, @Ann Lee";
    run(&mut doc, "comment.reply", json!({"id": thread, "body": answer, "mentions": [mention(answer, "user:ann", "Ann Lee")?]}))?;
    doc.set_identity("user:ann", "Ann Lee");
    let edited = format!("Please: {body}");
    let again = json!([mention(&edited, "user:zhang", "张伟")?, mention(&edited, "user:bob", "Bob Stone")?]);
    run(&mut doc, "comment.edit", json!({"id": head, "body": edited, "mentions": again}))?;
    Ok(vec![save(&mut doc, "mentions-modern")?])
}

/// A legacy deck given a reply that mentions people: it stays legacy.
fn mentions_legacy() -> Result<Vec<Sample>, String> {
    let mut doc = SlideDocument::open("legacy.pptx", &legacy_package()?)?;
    doc.set_identity("user:dee", "Dee Grant");
    let thread = thread_saying(&mut doc, "One")?;
    let body = "@Ann Lee & @Bob Stone, see <this>";
    run(
        &mut doc,
        "comment.reply",
        json!({"id": thread, "body": body, "mentions": [mention(body, "user:ann", "Ann Lee")?, mention(body, "user:bob", "Bob Stone")?]}),
    )?;
    Ok(vec![save(&mut doc, "mentions-legacy")?])
}

/// The same reply, then the thread resolved: the deck turns modern with its mentions.
fn mentions_turn_modern() -> Result<Vec<Sample>, String> {
    let mut doc = SlideDocument::open("legacy.pptx", &legacy_package()?)?;
    doc.set_identity("user:dee", "Dee Grant");
    let thread = thread_saying(&mut doc, "One")?;
    let body = "Resolving, @Ann Lee";
    run(&mut doc, "comment.reply", json!({"id": thread, "body": body, "mentions": [mention(body, "user:ann", "Ann Lee")?]}))?;
    run(&mut doc, "comment.resolve", json!({"id": thread}))?;
    Ok(vec![save(&mut doc, "mentions-turn-modern")?])
}

/// A deck from elsewhere (`name`, `bytes`) opened, given one new reply (or, without threads, one
/// new thread on its first slide), and saved as `roundtrip-<name>`.
pub fn reply_to_input(name: &str, bytes: &[u8]) -> Result<Sample, String> {
    let mut doc = SlideDocument::open(&format!("{name}.pptx"), bytes)?;
    doc.set_identity("user:kition-reviewer", "Kition Reviewer");
    let list = run(&mut doc, "comment.list", json!({}))?;
    match list["threads"].as_array().and_then(|threads| threads.first()) {
        Some(thread) => {
            reply(&mut doc, &string(thread, "id")?, "A reply written in Kition")?;
        }
        None => {
            add(&mut doc, "A thread written in Kition", json!({"slide": 0}))?;
        }
    }
    save(&mut doc, &format!("roundtrip-{name}"))
}
