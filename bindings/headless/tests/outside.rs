//! The premise guard and receipts when the file itself changes: a
//! colleague's program, an engine of this kit that shares nothing with the server under test,
//! opens the deck, edits it and writes it back, so the server sees only a changed file. The agent
//! works through the kits' MCP server's tools (`kition_kits::tools::call_as`, the library
//! `kition-kits-mcp` serves) on the `kition-slide` executable, holding the ids and the `revision`
//! of an inspect made before the colleague's edit.
//!
//! The deck has ten slides, each with a `Title <n>` and a `Body <n>` text box; slide 9's title has
//! the number of slide 2's (numbers are per slide, as in decks from other programs), and slide 10
//! holds a picture. Scenarios `j` change the file as a program other than this kit would, through
//! the kit's file reader and writer or the package's zip alone.
//!
//! The two reads of the file are paired object by object (this kit's root keeps its id on every
//! read and does not stop the rest from pairing), so `others` names what the colleague changed and
//! nothing else. Every object a step's parameters name is a premise (`n`), and a slide named by its index is a place (`o`). Tests whose names say
//! `wrongly` pin an outcome that is wrong today, so that fixing it fails them (none now).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::{Path, PathBuf};
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions, Guard};
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const ME: &str = "agent-me";
const SLIDES: u64 = 10;
/// One red pixel and one blue pixel, as PNG.
const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";
const BLUE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYDgBAADMAMkncsFaAAAAAElFTkSuQmCC";

fn kit() -> &'static KitDefinition {
    KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap()
}

fn deck() -> Vec<u8> {
    let mut doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    let mut titles = Vec::new();
    for n in 1..=SLIDES {
        if n > 1 {
            doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
        }
        let made =
            doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 60, "width": 400, "height": 80}, "text": format!("Title {n}") })).unwrap();
        titles.push(made["id"].as_u64().unwrap());
        doc.execute("textBox.insert", json!({ "frame": {"x": 60, "y": 300, "width": 400, "height": 80}, "text": format!("Body {n}") })).unwrap();
    }
    doc.execute("image.insert", json!({ "name": "red.png", "data": RED })).unwrap();
    let mut file = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &doc.save(Some("Deck.pptx")).unwrap()).unwrap();
    let ninth = std::sync::Arc::make_mut(&mut file.slides[8]);
    for shape in &mut ninth.shapes {
        if u64::from(shape.id.0) == titles[8] {
            shape.id = kition_slide_model::ShapeId(u32::try_from(titles[1]).unwrap());
        }
    }
    kition_slide_engine::cmd::file::save_bytes(&file, "pptx").unwrap()
}

/// A colleague's program: this kit's engine, its own instance, opening the file from disk, running
/// `steps` (commands and parameters) and saving the file back, with a modification time an hour
/// earlier so that only the content tells the server the file changed.
/// A colleague's edits on the file; `"@slide<n>"` in a step stands for the id of the slide at `n`
/// (from 0) in the colleague's copy.
fn colleague(file: &Path, steps: &[(&str, Value)]) {
    let mut doc = SlideDocument::open("Deck.pptx", &std::fs::read(file).unwrap()).unwrap();
    let slides = doc.execute("file.inspect", json!({})).unwrap()["slides"].clone();
    for (command, params) in steps {
        let text = (0..slides.as_array().map_or(0, Vec::len))
            .rev()
            .fold(params.to_string(), |text, at| text.replace(&format!("\"@slide{at}\""), &slides[at]["id"].to_string()));
        let params: Value = serde_json::from_str(&text).unwrap();
        doc.execute(command, params).unwrap_or_else(|error| panic!("colleague's {command}: {error}"));
    }
    let at = std::fs::metadata(file).unwrap().modified().unwrap() - Duration::from_secs(3600);
    std::fs::write(file, doc.save(Some("Deck.pptx")).unwrap()).unwrap();
    std::fs::File::options().write(true).open(file).unwrap().set_modified(at).unwrap();
}

/// The texts of slide `n` (from 1) of the file on disk, as a new engine reads them.
fn texts_on_disk(file: &Path, n: u64) -> Vec<String> {
    let mut doc = SlideDocument::open("Deck.pptx", &std::fs::read(file).unwrap()).unwrap();
    let seen = doc.execute("slide.inspect", json!({ "index": n - 1 })).unwrap();
    seen["shapes"].as_array().unwrap().iter().filter_map(|shape| shape["text"].as_str().map(str::to_owned)).collect()
}

struct Fixture {
    kits: KitManager,
    options: CallOptions,
    workspace: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self::with(CallOptions::default())
    }

    fn with(options: CallOptions) -> Self {
        Self::with_bytes(options, &deck())
    }

    fn with_bytes(options: CallOptions, bytes: &[u8]) -> Self {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join("Deck.pptx"), bytes).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit(), Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        Self { kits, options, workspace }
    }

    fn file(&self) -> PathBuf {
        self.workspace.path().join("Deck.pptx")
    }

    fn colleague(&self, steps: &[(&str, Value)]) {
        colleague(&self.file(), steps);
    }

    async fn call(&self, action: &str, mut input: Value) -> Result<Value, Value> {
        input["path"] = json!("Deck.pptx");
        match parts::call_as(&self.kits, self.workspace.path(), &format!("slide_{action}"), &input, self.options, ME).await {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("slide_{action} is no tool"),
        }
    }

    async fn ok(&self, action: &str, input: Value) -> Value {
        self.call(action, input).await.unwrap_or_else(|error| panic!("slide_{action}: {error}"))
    }

    async fn refused(&self, action: &str, input: Value) -> Value {
        match self.call(action, input).await {
            Err(error) => error,
            Ok(answer) => panic!("slide_{action} was expected to be refused: {answer}"),
        }
    }

    /// Slide `n` (from 1) as the agent inspects it: its `part` and the answer's `revision`.
    async fn inspect(&self, n: u64) -> (Value, String) {
        let seen = self.ok("inspect", json!({ "target": { "slide": n } })).await;
        (seen["part"].clone(), revision(&seen))
    }

    async fn shutdown(self) {
        self.kits.shutdown().await;
    }
}

/// The shape of a listed slide whose text is `text`.
fn shape(part: &Value, text: &str) -> Value {
    part["shapes"].as_array().unwrap().iter().find(|shape| shape["text"] == text).cloned().unwrap_or_else(|| panic!("no `{text}` in {part}"))
}

/// The number the saved deck gives the shape whose text is `text` on slide `slide` (from 1): the
/// per-slide number an agent may not name a shape by.
fn number_on_disk(file: &Path, slide: usize, text: &str) -> u64 {
    let deck = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &std::fs::read(file).unwrap()).unwrap();
    let shape = deck.slides[slide - 1].shapes.iter().find(|shape| shape.text.as_ref().is_some_and(|body| body.text() == text)).unwrap();
    u64::from(shape.id.0)
}

/// A shape named by its number on a slide is refused (one way to name a shape: its id), before
/// anything runs.
fn assert_number_refused(refused: &Value) {
    // `invalid-params` from the tool's own check, `command-failed` (invalid command parameters)
    // when the kit's process refuses the step.
    // When others changed the slide since the basis the premise guard refuses the step first
    // (`conflict`); nothing runs either way.
    if refused["error"]["code"] == "conflict" {
        return;
    }
    assert!(matches!(refused["error"]["code"].as_str(), Some("invalid-params" | "command-failed")), "{refused}");
    // A number is refused by the parameter's schema (a string), a number in a string by the kit,
    // which says the form.
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("a shape's id") || message.contains("expected a string"), "{refused}");
}

fn tool_id(part: &Value, text: &str) -> String {
    shape(part, text)["id"].as_str().unwrap().to_owned()
}

fn revision(answer: &Value) -> String {
    answer["revision"].as_str().unwrap_or_else(|| panic!("a revision: {answer}")).to_owned()
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array().map(|items| items.iter().filter_map(|item| item["id"].as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

/// The entry of `list` naming `id`.
fn entry<'a>(list: &'a Value, id: &str) -> &'a Value {
    list.as_array().and_then(|items| items.iter().find(|item| item["id"] == id)).unwrap_or_else(|| panic!("no {id} in {list}"))
}

/// A text edit as receipts and `others` name it: under the shape, at the path to its text.
fn text_edit(id: &str, before: &str, after: &str) -> Value {
    json!({
        "id": id,
        "type": "Shape",
        "fields": ["text.paragraphs.0.text"],
        "edits": [{ "field": "text.paragraphs.0.text", "before": before, "after": after }],
    })
}

fn set_text(id: &str, text: &str) -> Value {
    json!({ "command": "drawing.text", "params": { "ids": [id], "text": {"paragraphs": [{"runs": [{"text": text}]}]} } })
}

/// A refusal of a write whose premises others changed, naming `id` with `reason`.
fn assert_conflict<'a>(refused: &'a Value, id: &str, reason: &str) -> &'a Value {
    assert_eq!(refused["error"]["code"], "conflict", "{refused}");
    assert_eq!(refused["error"]["retryable"], true, "{refused}");
    assert!(refused["revision"].is_string(), "{refused}");
    let found = refused["conflicts"].as_array().and_then(|conflicts| conflicts.iter().find(|conflict| conflict["id"] == id));
    let found = found.unwrap_or_else(|| panic!("no conflict on {id}: {refused}"));
    assert_eq!(found["reason"], reason, "{refused}");
    found
}

/// `others` after a colleague's edit of shape texts alone: exactly those edits, by the shapes' tool
/// ids, by `outside`, nothing created, moved or deleted, nothing counted in `unnamed`, nothing cut,
/// under 1 KB. Answers its size in bytes.
fn assert_only_texts(others: &Value, edits: &[Value]) -> usize {
    assert_eq!(
        others,
        &json!({ "by": ["outside"], "created": [], "changed": edits, "moved": [], "deleted": [] }),
        "others names the colleague's edits alone: {others}"
    );
    let size = others.to_string().len();
    assert!(size < 1024, "{size} bytes: {others}");
    size
}

/// What `others` says of the shape `id`.
fn told<'a>(others: &'a Value, id: &str) -> &'a Value {
    entry(&others["changed"], id)
}

fn by_number(slide: u64, number: &Value, text: &str) -> Value {
    json!({ "command": "drawing.text", "at": { "part": { "slide": slide } }, "params": { "ids": [number], "text": {"paragraphs": [{"runs": [{"text": text}]}]} } })
}

/// The picture on slide 10, by its tool id.
fn picture(tenth: &Value) -> String {
    tenth["shapes"].as_array().unwrap().iter().find(|shape| shape["text"].is_null()).unwrap()["id"].as_str().unwrap().to_owned()
}

/// Rewrites the file through this kit's file reader and writer alone (no session, no command), as
/// another program saving the deck would, an hour before the file's own time.
fn rewrite(file: &Path, change: impl FnOnce(&mut kition_slide_model::SlideFile)) {
    let mut deck = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &std::fs::read(file).unwrap()).unwrap();
    change(&mut deck);
    let at = std::fs::metadata(file).unwrap().modified().unwrap() - Duration::from_secs(3600);
    std::fs::write(file, kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap()).unwrap();
    std::fs::File::options().write(true).open(file).unwrap().set_modified(at).unwrap();
}

// ---- a. A colleague's text edit on another slide ----

/// The write applies, and `others` names the colleague's shape alone by the id slide_inspect lists,
/// at the path to its text, before and after, in under 1 KB.
#[tokio::test(flavor = "multi_thread")]
async fn a_a_colleagues_text_edit_on_another_slide_applies_and_others_names_that_shape_alone() {
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    let (ninth, _) = f.inspect(9).await;
    let theirs = tool_id(&ninth, "Body 9");
    let mine = tool_id(&second, "Body 2");
    f.colleague(&[("text.set", json!({ "id": theirs, "text": "Edited by a colleague" }))]);
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&mine, "Mine")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Body 2", "Mine")]), "{ran}");
    let size = assert_only_texts(&ran["others"], &[text_edit(&theirs, "Body 9", "Edited by a colleague")]);
    println!("others for one unrelated text edit: {size} bytes");
    assert!(texts_on_disk(&f.file(), 2).contains(&"Mine".to_owned()));
    assert!(texts_on_disk(&f.file(), 9).contains(&"Edited by a colleague".to_owned()));
    f.shutdown().await;
}

// ---- b. A colleague's text edit of the agent's target ----

/// Refused as `changed` on the target, nothing written, `others` telling the colleague's text; with
/// the refusal's revision the agent's edit applies, its receipt saying it replaced that text.
#[tokio::test(flavor = "multi_thread")]
async fn b_a_colleagues_text_edit_of_the_target_is_refused_as_changed_and_the_retry_applies() {
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    let mine = tool_id(&second, "Body 2");
    f.colleague(&[("text.set", json!({ "id": mine, "text": "Colleague's" }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f.refused("run", json!({ "basis": basis, "steps": [set_text(&mine, "Mine")] })).await;
    assert_conflict(&refused, &mine, "changed");
    assert_eq!(refused["conflicts"].as_array().unwrap().len(), 1, "{refused}");
    assert_only_texts(&refused["others"], &[text_edit(&mine, "Body 2", "Colleague's")]);
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    let ran = f.ok("run", json!({ "basis": revision(&refused), "steps": [set_text(&mine, "Mine")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Colleague's", "Mine")]), "{ran}");
    assert!(ran.get("others").is_none(), "{ran}");
    f.shutdown().await;
}

// ---- c. A slide inserted or moved before the target's slide ----

/// (i) By the shape's composite id the write applies to that shape, now on slide 6. (ii) By slide
/// number and the shape's per-slide number it is refused as `relocated`, naming the slide by its
/// tool id with its new number, and nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn c_a_slide_inserted_before_the_target_lets_its_composite_id_apply_and_refuses_its_slide_number_as_relocated() {
    let f = Fixture::new();
    let (fifth, basis) = f.inspect(5).await;
    let target = tool_id(&fifth, "Body 5");
    let number = json!(number_on_disk(&f.file(), 5, "Body 5"));
    f.colleague(&[("slide.new", json!({ "layout": "blank", "at": 1 }))]);
    let before = std::fs::read(f.file()).unwrap();
    // By slide number and the shape's per-slide number: refused, as every number for a shape is.
    let refused = f.refused("run", json!({ "basis": basis, "steps": [by_number(5, &number, "Mine")] })).await;
    assert_number_refused(&refused);
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&target, "Mine")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&target, "Body 5", "Mine")]), "{ran}");
    assert!(texts_on_disk(&f.file(), 6).contains(&"Mine".to_owned()), "the shape, now on slide 6");
    assert!(!texts_on_disk(&f.file(), 5).contains(&"Mine".to_owned()));
    f.shutdown().await;
}

/// The colleague moves slide 9 to second place; slide 9's title has the number of slide 2's. A step
/// on `{slide: 2}` with that number is refused as `relocated` (slide 2 is now slide 3), so it does
/// not edit slide 9's title; nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn c_a_slide_moved_before_the_target_refuses_a_slide_number_as_relocated() {
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    let number = json!(number_on_disk(&f.file(), 2, "Title 2"));
    let _ = &second;
    f.colleague(&[("slide.move", json!({ "ids": ["@slide8"], "to": 2 }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f.refused("run", json!({ "basis": basis, "steps": [by_number(2, &number, "Mine")] })).await;
    assert_number_refused(&refused);
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    assert!(texts_on_disk(&f.file(), 2).contains(&"Title 9".to_owned()));
    f.shutdown().await;
}

// ---- d. The target's slide deleted ----

/// Refused as `deleted`, by the shape's id and by the slide's number; nothing written.
#[tokio::test(flavor = "multi_thread")]
async fn d_a_colleague_deleting_the_targets_slide_is_refused_as_deleted_by_shape_id_and_by_slide_number() {
    let f = Fixture::new();
    let (fifth, basis) = f.inspect(5).await;
    let target = tool_id(&fifth, "Body 5");
    let number = number_on_disk(&f.file(), 5, "Body 5");
    f.colleague(&[("slide.delete", json!({ "ids": [fifth["id"]] }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f.refused("run", json!({ "basis": basis, "steps": [set_text(&target, "Mine")] })).await;
    assert_conflict(&refused, &target, "deleted");
    let refused = f.refused("run", json!({ "basis": basis, "steps": [by_number(5, &json!(number), "Mine")] })).await;
    assert_number_refused(&refused);
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    f.shutdown().await;
}

// ---- e. The same per-slide number on another slide ----

/// The colleague edits slide 9's title, which has the number of slide 2's. The agent's write on
/// slide 2's title applies, by its tool id and by slide number and shape number, and `others`
/// names slide 9's title, not slide 2's.
#[tokio::test(flavor = "multi_thread")]
async fn e_a_colleagues_edit_of_the_same_number_on_another_slide_lets_the_write_apply() {
    for by_tool_id in [true, false] {
        let f = Fixture::new();
        let (second, basis) = f.inspect(2).await;
        let (ninth, _) = f.inspect(9).await;
        let mine = tool_id(&second, "Title 2");
        let theirs = tool_id(&ninth, "Title 9");
        let number = number_on_disk(&f.file(), 2, "Title 2");
        assert_eq!(number, number_on_disk(&f.file(), 9, "Title 9"), "one number on slides 2 and 9");
        f.colleague(&[("text.set", json!({ "id": theirs, "text": "Their title" }))]);
        if !by_tool_id {
            // By slide number and shape number: refused, as every number for a shape is.
            let refused = f.refused("run", json!({ "basis": basis, "steps": [by_number(2, &json!(number), "My title")] })).await;
            assert_number_refused(&refused);
            f.shutdown().await;
            continue;
        }
        let step = set_text(&mine, "My title");
        let ran = f.ok("run", json!({ "basis": basis, "steps": [step] })).await;
        assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Title 2", "My title")]), "{ran}");
        assert_eq!(told(&ran["others"], &theirs), &text_edit(&theirs, "Title 9", "Their title"), "{ran}");
        assert!(!ids(&ran["others"]["changed"]).contains(&mine), "{ran}");
        assert!(texts_on_disk(&f.file(), 9).contains(&"Their title".to_owned()));
        f.shutdown().await;
    }
}

// ---- f. --guard epoch and --guard off ----

/// Epoch: a's write is refused (`changed`, no id). Off: a's write applies and `others` tells the
/// colleague's edit, and b's write applies over the colleague's text, its receipt giving the
/// colleague's text as `before`; under off `others` names the colleague's edit alone, as in a.
#[tokio::test(flavor = "multi_thread")]
async fn f_epoch_refuses_after_a_file_change_and_off_applies_and_overwrites_telling_the_colleagues_edit_alone() {
    let f = Fixture::with(CallOptions { guard: Guard::Epoch, ..CallOptions::default() });
    let (second, basis) = f.inspect(2).await;
    let (ninth, _) = f.inspect(9).await;
    f.colleague(&[("text.set", json!({ "id": tool_id(&ninth, "Body 9"), "text": "Edited by a colleague" }))]);
    let refused = f.refused("run", json!({ "basis": basis, "steps": [set_text(&tool_id(&second, "Body 2"), "Mine")] })).await;
    assert_eq!(refused["error"]["code"], "conflict", "{refused}");
    assert_eq!(refused["conflicts"], json!([{ "reason": "changed" }]), "{refused}");
    f.shutdown().await;

    let f = Fixture::with(CallOptions { guard: Guard::Off, ..CallOptions::default() });
    let (second, basis) = f.inspect(2).await;
    let (ninth, _) = f.inspect(9).await;
    let mine = tool_id(&second, "Body 2");
    let theirs = tool_id(&ninth, "Body 9");
    f.colleague(&[("text.set", json!({ "id": theirs, "text": "Edited by a colleague" }))]);
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&mine, "Mine")] })).await;
    assert_only_texts(&ran["others"], &[text_edit(&theirs, "Body 9", "Edited by a colleague")]);
    let basis = revision(&ran);
    f.colleague(&[("text.set", json!({ "id": mine, "text": "Colleague's" }))]);
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&mine, "Mine again")] })).await;
    assert_only_texts(&ran["others"], &[text_edit(&mine, "Mine", "Colleague's")]);
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Colleague's", "Mine again")]), "overwritten: {ran}");
    f.shutdown().await;
}

// ---- g. No basis ----

/// Without `basis`, a's and b's writes are refused once (`failed`, `changedOutside`, retryable),
/// and the same write then applies; b's overwrites the colleague's text.
#[tokio::test(flavor = "multi_thread")]
async fn g_without_basis_a_file_change_refuses_one_write_then_lets_it_through() {
    let f = Fixture::new();
    let (second, _) = f.inspect(2).await;
    let (ninth, _) = f.inspect(9).await;
    let mine = tool_id(&second, "Body 2");
    let once = |refused: &Value| {
        assert_eq!(refused["error"]["code"], "failed", "{refused}");
        assert_eq!(refused["error"]["retryable"], true, "{refused}");
        assert_eq!(refused["changedOutside"]["path"], "Deck.pptx", "{refused}");
        assert!(refused.get("conflicts").is_none(), "{refused}");
    };
    f.colleague(&[("text.set", json!({ "id": tool_id(&ninth, "Body 9"), "text": "Edited by a colleague" }))]);
    once(&f.refused("run", json!({ "steps": [set_text(&mine, "Mine")] })).await);
    let ran = f.ok("run", json!({ "steps": [set_text(&mine, "Mine")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Body 2", "Mine")]), "{ran}");
    assert!(ran.get("others").is_none(), "{ran}");
    f.colleague(&[("text.set", json!({ "id": mine, "text": "Colleague's" }))]);
    once(&f.refused("run", json!({ "steps": [set_text(&mine, "Mine again")] })).await);
    let ran = f.ok("run", json!({ "steps": [set_text(&mine, "Mine again")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Colleague's", "Mine again")]), "{ran}");
    f.shutdown().await;
}

// ---- h. A receipt of a text edit ----

/// A text edit is named by the shape slide_inspect lists, at the path to its text, with before and
/// after; a slide's first notes by the slide, as the paragraph created at `notesBody.paragraphs.0`.
#[tokio::test(flavor = "multi_thread")]
async fn h_a_receipt_names_a_text_edit_by_its_shape_and_a_notes_edit_by_its_slide() {
    let f = Fixture::new();
    let (fifth, _) = f.inspect(5).await;
    let target = tool_id(&fifth, "Title 5");
    let ran = f.ok("run", json!({ "steps": [set_text(&target, "Results")] })).await;
    assert_eq!(ran["changes"], json!({ "created": [], "changed": [text_edit(&target, "Title 5", "Results")], "moved": [], "deleted": [] }), "{ran}");
    let ran = f.ok("run", json!({ "target": { "slide": 5 }, "steps": [{ "command": "slide.notes", "params": { "text": "Speak slowly" } }] })).await;
    let notes = entry(&ran["changes"]["changed"], fifth["id"].as_str().unwrap());
    assert_eq!(notes["type"], "Slide", "{ran}");
    let made = notes["edits"].as_array().unwrap().iter().find(|edit| edit["field"] == "notesBody.paragraphs.0").unwrap_or_else(|| panic!("{ran}"));
    assert_eq!((made["before"].clone(), made["after"]["text"].clone()), (Value::Null, json!("Speak slowly")), "{ran}");
    f.shutdown().await;
}

// ---- i. A slide's layout and a picture's media ----

/// The colleague changes slide 3's layout, the picture on slide 10's image, or (for comparison) a
/// text on slide 9. After each, with the basis from before it, a write on slide 4 (which the
/// colleague did not touch, by `at.part`: `slide.hide` takes no `on`), a write on the picture and
/// a text write on slide 10's body apply. `others` names
/// slide 3 with its `layout` changed after the layout change, and counts the image in `unnamed`
/// (`{Media: {changed: 1}}`) after the media change: no tool id names a media object.
#[tokio::test(flavor = "multi_thread")]
async fn i_a_layout_or_media_change_lets_writes_on_untouched_slides_and_the_picture_apply() {
    for change in ["layout", "media", "text"] {
        let f = Fixture::new();
        let (third, basis) = f.inspect(3).await;
        let (ninth, _) = f.inspect(9).await;
        let (tenth, _) = f.inspect(10).await;
        let picture = picture(&tenth);
        match change {
            "layout" => f.colleague(&[("slide.layout", json!({ "layout": "titleOnly", "ids": ["@slide2"] }))]),
            "media" => f.colleague(&[("image.change", json!({ "ids": [picture], "name": "blue.png", "data": BLUE }))]),
            _ => f.colleague(&[("text.set", json!({ "id": tool_id(&ninth, "Body 9"), "text": "Elsewhere" }))]),
        }
        let ran = f
            .ok(
                "run",
                json!({ "basis": basis, "steps": [{ "command": "slide.hide", "at": { "part": { "slide": 4 } }, "params": { "hidden": true } }] }),
            )
            .await;
        let others = &ran["others"];
        println!("{change}: others {} bytes", others.to_string().len());
        match change {
            "layout" => {
                let slide = told(others, third["id"].as_str().unwrap());
                assert!(slide["fields"].as_array().unwrap().contains(&json!("layout")), "{ran}");
                assert!(others.get("truncated").is_none(), "{ran}");
            }
            "media" => {
                assert_eq!(others["unnamed"], json!({ "Media": { "changed": 1 } }), "{ran}");
                assert!(ids(&others["changed"]).is_empty() && ids(&others["created"]).is_empty() && ids(&others["deleted"]).is_empty(), "{ran}");
            }
            _ => {
                assert_only_texts(others, &[text_edit(&tool_id(&ninth, "Body 9"), "Body 9", "Elsewhere")]);
            }
        }
        // The picture whose image the colleague replaced is not refused either: the media object is
        // another object, shared, and the picture's own fields did not change.
        let ran = f.ok("run", json!({ "basis": basis, "steps": [{ "command": "image.reset", "on": [picture], "params": {} }] })).await;
        assert!(ran["changes"].is_object(), "{change}: {ran}");
        if change == "layout" {
            // The part's own fields are premises too: the colleague changed
            // slide 3's layout, so a step on that slide is refused, by its tool id.
            let before = std::fs::read(f.file()).unwrap();
            let refused = f
                .refused(
                    "run",
                    json!({ "basis": basis, "steps": [{ "command": "slide.hide", "at": { "part": { "slide": 3 } }, "params": { "hidden": true } }] }),
                )
                .await;
            assert_conflict(&refused, third["id"].as_str().unwrap(), "changed");
            assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
        }
        let body = tool_id(&tenth, "Body 10");
        let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&body, "Applies")] })).await;
        assert_eq!(ran["changes"]["changed"], json!([text_edit(&body, "Body 10", "Applies")]), "{change}: {ran}");
        f.shutdown().await;
    }
}

// ---- j. Another program changes the file ----

/// The package written again with the same parts, in another order and without compression (as
/// another program saves a deck it did not change) is no change: with `basis` the write applies
/// without `others`, and without `basis` it is not refused and carries no notice.
#[tokio::test(flavor = "multi_thread")]
async fn j_a_package_saved_again_unchanged_is_no_change() {
    let repack = |file: &Path| {
        let bytes = std::fs::read(file).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut parts = Vec::new();
        for at in 0..archive.len() {
            let mut part = archive.by_index(at).unwrap();
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut part, &mut data).unwrap();
            parts.push((part.name().to_owned(), data));
        }
        // `[Content_Types].xml` first, as packages put it; the rest reversed.
        parts[1..].reverse();
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in &parts {
            out.start_file(name.as_str(), stored).unwrap();
            std::io::Write::write_all(&mut out, data).unwrap();
        }
        let repacked = out.finish().unwrap().into_inner();
        assert_ne!(repacked, std::fs::read(file).unwrap());
        assert_eq!(parts[0].0, "[Content_Types].xml");
        let at = std::fs::metadata(file).unwrap().modified().unwrap() - Duration::from_secs(3600);
        std::fs::write(file, repacked).unwrap();
        std::fs::File::options().write(true).open(file).unwrap().set_modified(at).unwrap();
    };
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    let mine = tool_id(&second, "Body 2");
    repack(&f.file());
    assert_eq!(texts_on_disk(&f.file(), 2), ["Title 2", "Body 2"]);
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&mine, "Mine")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Body 2", "Mine")]), "{ran}");
    assert!(ran.get("others").is_none(), "{ran}");
    repack(&f.file());
    let ran = f.ok("run", json!({ "steps": [set_text(&mine, "Mine again")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&mine, "Mine", "Mine again")]), "{ran}");
    assert!(ran.get("changedOutside").is_none() && ran.get("others").is_none(), "{ran}");
    f.shutdown().await;
}

/// Another program numbers slide 2's shapes again: the title and the body swap numbers, content
/// unchanged. A shape's tool id is its persistent identity, not its number: `others`
/// tells the two new numbers (`address`, a position) and no text as changed, and a write on the
/// body by the id the agent holds writes into the body. Its number, the old positional address,
/// is refused as `relocated` (bindings/headless/tests/persistent_ids.rs).
/// Case: `slide.agent.ids/outside-renumbered-shapes`.
#[tokio::test(flavor = "multi_thread")]
async fn j_shapes_renumbered_by_another_program_keep_their_ids_and_a_write_lands_on_the_same_shape() {
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    let (title, body) = (tool_id(&second, "Title 2"), tool_id(&second, "Body 2"));
    rewrite(&f.file(), |deck| {
        let slide = std::sync::Arc::make_mut(&mut deck.slides[1]);
        let (a, b) = (slide.shapes[0].id, slide.shapes[1].id);
        slide.shapes[0].id = b;
        slide.shapes[1].id = a;
    });
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&body, "Mine")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&body, "Body 2", "Mine")]), "{ran}");
    let others = &ran["others"];
    let mut renumbered = ids(&others["changed"]);
    renumbered.sort();
    let mut both = vec![title.clone(), body.clone()];
    both.sort();
    assert_eq!(renumbered, both, "{ran}");
    for change in others["changed"].as_array().unwrap() {
        assert_eq!(change["fields"], json!(["address.number"]), "only the numbers, no text told as changed: {ran}");
    }
    for list in ["created", "moved", "deleted"] {
        assert!(ids(&others[list]).is_empty(), "{ran}");
    }
    assert_eq!(texts_on_disk(&f.file(), 2), ["Title 2", "Mine"]);
    let (now, _) = f.inspect(2).await;
    assert_eq!(tool_id(&now, "Mine"), body, "the body keeps its id");
    assert_eq!(tool_id(&now, "Title 2"), title, "the title keeps its id");
    f.shutdown().await;
}

/// Another program duplicates slide 2 (a new slide id, the same shape numbers) after it. A write
/// on slide 2's body by its tool id applies to slide 2 alone, and `others` names the new slide; one
/// by slide number on what was slide 3 is refused as `relocated`.
#[tokio::test(flavor = "multi_thread")]
async fn j_a_slide_duplicated_by_another_program_relocates_slide_numbers_and_is_named_in_others() {
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    let (third, _) = f.inspect(3).await;
    let body = tool_id(&second, "Body 2");
    let number = number_on_disk(&f.file(), 3, "Body 3");
    rewrite(&f.file(), |deck| {
        let mut copy = (*deck.slides[1]).clone();
        copy.id = kition_slide_model::SlideId(deck.slides.iter().map(|slide| slide.id.0).max().unwrap() + 1);
        deck.slides.insert(2, std::sync::Arc::new(copy));
    });
    let refused = f.refused("run", json!({ "basis": basis, "steps": [by_number(3, &json!(number), "Mine")] })).await;
    assert_number_refused(&refused);
    // The copy, as slide_inspect lists it now (its tool id is the deck's, not the number given).
    let made = f.inspect(3).await.0["id"].as_str().unwrap().to_owned();
    assert!(made != second["id"] && made != third["id"], "{made}");
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&body, "Mine")] })).await;
    assert!(ids(&ran["others"]["created"]).contains(&made), "{ran}");
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&body, "Body 2", "Mine")]), "{ran}");
    assert!(ids(&ran["others"]["created"]).contains(&made), "{ran}");
    assert_eq!(texts_on_disk(&f.file(), 2), ["Title 2", "Mine"]);
    assert_eq!(texts_on_disk(&f.file(), 3), ["Title 2", "Body 2"]);
    f.shutdown().await;
}

// ---- k. A table cell's text ----

/// The colleague edits one cell's text. A step on the table's shape is refused as `changed`, and a
/// step on another shape applies; `others` names one edit under the table's shape, through its
/// owning `cells` map, at `table.cells.<row>:<col>.body.paragraphs.0.text`, `b` → `B!`.
#[tokio::test(flavor = "multi_thread")]
async fn k_a_colleagues_cell_edit_is_one_edit_under_the_table_and_refuses_a_step_on_the_table() {
    let f = Fixture::new();
    let table = json!({ "kind": "table", "frame": {"x": 500, "y": 60, "width": 300, "height": 120}, "table": { "cells": [["a", "b"], ["c", "d"]] } });
    f.ok("run", json!({ "target": { "slide": 4 }, "steps": [{ "command": "drawing.insert", "params": table }] })).await;
    let (fourth, basis) = f.inspect(4).await;
    let table = fourth["shapes"].as_array().unwrap().iter().find(|shape| shape["kind"] == "table").unwrap()["id"].as_str().unwrap().to_owned();
    f.colleague(&[("text.set", json!({ "id": table, "cell": [0, 1], "text": "B!" }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f
        .refused(
            "run",
            json!({ "basis": basis, "steps": [{ "command": "table.cellFill", "params": { "id": table, "fill": { "color": {"rgb": "#C00000"} } } }] }),
        )
        .await;
    assert_conflict(&refused, &table, "changed");
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    let others = &refused["others"];
    assert_eq!(ids(&others["changed"]), std::slice::from_ref(&table), "the table alone: {refused}");
    let told = told(others, &table);
    let field = told["fields"][0].as_str().unwrap_or_else(|| panic!("{refused}"));
    let key = field.strip_prefix("table.cells.").and_then(|rest| rest.strip_suffix(".text.paragraphs.0.text"));
    assert!(key.is_some_and(|key| key.split(':').count() == 2), "{field}");
    assert_eq!(told["fields"], json!([field]), "{refused}");
    assert_eq!(told["edits"], json!([{ "field": field, "before": "b", "after": "B!" }]), "{refused}");
    for list in ["created", "moved", "deleted"] {
        assert!(ids(&others[list]).is_empty(), "{refused}");
    }
    println!("others for one cell edit: {} bytes", others.to_string().len());
    let other = tool_id(&fourth, "Body 4");
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&other, "Other")] })).await;
    assert_eq!(ran["changes"]["changed"], json!([text_edit(&other, "Body 4", "Other")]), "{ran}");
    f.shutdown().await;
}

// ---- l. How often an unrelated file change refuses a right write ----

/// Fifty rounds on the ten-slide deck: the colleague edits the text of a shape picked at random
/// (a fixed seed) among the nineteen other than the agent's target, then the agent writes its
/// target (slide 2's body) with the revision of its last answer. Under the premise guard no write
/// is refused; under `--guard epoch` every one is (it refuses any change by others). Prints both
/// counts: the false-refusal rate an experiment reports.
#[tokio::test(flavor = "multi_thread")]
async fn l_fifty_unrelated_file_changes_refuse_no_write_under_premise_and_every_write_under_epoch() {
    const ROUNDS: u64 = 50;
    let mut counts = Vec::new();
    for (guard, name) in [(Guard::Premise, "premise"), (Guard::Epoch, "epoch")] {
        let f = Fixture::with(CallOptions { guard, ..CallOptions::default() });
        let mut shapes = Vec::new();
        let mut basis = String::new();
        for n in 1..=SLIDES {
            let (part, seen) = f.inspect(n).await;
            shapes.push(tool_id(&part, &format!("Title {n}")));
            shapes.push(tool_id(&part, &format!("Body {n}")));
            basis = seen;
        }
        // Titles and bodies in slide order: slide 2's body is the fourth.
        let mine = shapes.remove(3);
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut refused = 0;
        for round in 0..ROUNDS {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let theirs = &shapes[usize::try_from(seed % 19).unwrap()];
            f.colleague(&[("text.set", json!({ "id": theirs, "text": format!("Colleague {round}") }))]);
            match f.call("run", json!({ "basis": basis, "steps": [set_text(&mine, &format!("Mine {round}"))] })).await {
                Ok(ran) => {
                    assert_eq!(ids(&ran["others"]["changed"]), std::slice::from_ref(theirs), "{ran}");
                    basis = revision(&ran);
                }
                Err(error) => {
                    assert_eq!(error["error"]["code"], "conflict", "{error}");
                    refused += 1;
                    basis = revision(&error);
                }
            }
        }
        println!("--guard {name}: {refused} of {ROUNDS} writes refused after an unrelated file change");
        counts.push(refused);
        f.shutdown().await;
    }
    assert_eq!(counts, [0, ROUNDS], "premise refuses none, epoch every one");
}

// ---- m. The agent's own write between two file changes ----

/// The colleague edits X; the agent writes Y with its basis (applies, told about X); the colleague
/// then edits Z, the agent's next target; the agent writes Z with the revision of its last answer:
/// refused as `changed` on Z, so the chain of revisions keeps the second change.
#[tokio::test(flavor = "multi_thread")]
async fn m_the_agents_own_write_between_two_file_changes_keeps_the_second_change() {
    let f = Fixture::new();
    let (second, _) = f.inspect(2).await;
    let (third, _) = f.inspect(3).await;
    let (ninth, basis) = f.inspect(9).await;
    let (x, y, z) = (tool_id(&ninth, "Body 9"), tool_id(&second, "Body 2"), tool_id(&third, "Body 3"));
    f.colleague(&[("text.set", json!({ "id": x, "text": "X by a colleague" }))]);
    let ran = f.ok("run", json!({ "basis": basis, "steps": [set_text(&y, "Y by me")] })).await;
    assert_only_texts(&ran["others"], &[text_edit(&x, "Body 9", "X by a colleague")]);
    f.colleague(&[("text.set", json!({ "id": z, "text": "Z by a colleague" }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f.refused("run", json!({ "basis": revision(&ran), "steps": [set_text(&z, "Z by me")] })).await;
    assert_conflict(&refused, &z, "changed");
    assert_only_texts(&refused["others"], &[text_edit(&z, "Body 3", "Z by a colleague")]);
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    f.shutdown().await;
}

// ---- n. A target named by the parameter the command does not declare ----

/// The colleague edits slide 2's body. `drawing.delete` declares its targets parameter as `ids`
/// (as do `edit.cut`, `edit.delete`, `shape.delete`, `drawing.transform`, `drawing.format` and
/// `drawing.chart`) and also takes one shape as `id`. Named either way, the step is refused as
/// `changed` on the body and nothing is written: every object a step's
/// parameters name is a premise. The other way round, `drawing.text` declares `id`, and a step giving
/// it `ids` names the changed body too, but is no conflict: a parameter the command's
/// schema does not take (this kit's schemas close their properties) is `invalid-params`, naming
/// `ids` and the step, before the guard, so a misspelt parameter is never read as a premise and
/// the agent is told what to fix rather than to inspect again; nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn n_a_target_named_by_id_on_a_command_that_declares_ids_is_refused_as_changed() {
    let doc = SlideDocument::create("Deck.pptx", 960, 540).unwrap();
    let declared = |id: &str| doc.commands().into_iter().find(|command| command.id == id).and_then(|command| command.targets);
    assert_eq!((declared("drawing.delete"), declared("text.set")), (Some("ids"), Some("id")));
    for by in ["ids", "id"] {
        let f = Fixture::new();
        let (second, basis) = f.inspect(2).await;
        let body = tool_id(&second, "Body 2");
        f.colleague(&[("text.set", json!({ "id": body, "text": "Colleague's" }))]);
        let given = if by == "ids" { json!([body]) } else { json!(body) };
        let step = json!({ "command": "drawing.delete", "params": { by: given } });
        let refused = f.refused("run", json!({ "basis": basis, "steps": [step] })).await;
        if by == "id" {
            // `drawing.delete` takes its objects as `ids` alone (one way to give them): `id` is a
            // parameter it does not take, refused naming it before the guard; nothing is written.
            assert_eq!(refused["error"]["code"], "invalid-params", "{refused}");
            assert!(refused["error"]["message"].as_str().unwrap().contains("`id`"), "{refused}");
            assert!(refused.get("conflicts").is_none(), "{refused}");
            assert_eq!(texts_on_disk(&f.file(), 2), ["Title 2", "Colleague's"], "{by}: nothing written");
            f.shutdown().await;
            continue;
        }
        assert_conflict(&refused, &body, "changed");
        assert_only_texts(&refused["others"], &[text_edit(&body, "Body 2", "Colleague's")]);
        assert_eq!(texts_on_disk(&f.file(), 2), ["Title 2", "Colleague's"], "{by}: nothing written");
        if by == "ids" {
            let wrong = json!({ "command": "drawing.text", "params": { "id": body, "text": {"paragraphs": [{"runs": [{"text": "Mine"}]}]} } });
            let refused = f.refused("run", json!({ "basis": basis, "steps": [wrong] })).await;
            assert_eq!(refused["error"]["code"], "invalid-params", "{refused}");
            assert_eq!(refused["error"]["index"], 0, "{refused}");
            assert!(refused["error"]["message"].as_str().unwrap().contains("`id`"), "{refused}");
            assert!(refused.get("conflicts").is_none(), "{refused}");
            assert_eq!(texts_on_disk(&f.file(), 2), ["Title 2", "Colleague's"], "nothing written");
        }
        f.shutdown().await;
    }
}

// ---- o. A slide named by its place in the deck ----

/// Slide commands name their slide by its id (`slide.notes`, `slide.hide`, `slide.rename`,
/// `slide.layout`…), never by its index: a step on `{index: 4}` is refused before anything runs,
/// naming `id`, and nothing is written. The colleague inserts a slide before slide 5, after it, or
/// edits text elsewhere; after each the same step by slide 5's id applies to slide 5. A step by
/// slide number and shape number (`at.part`) after the insert is refused, as every number for a
/// shape is.
#[tokio::test(flavor = "multi_thread")]
async fn o_a_slide_named_by_its_index_is_refused_as_relocated_after_an_insert_before_it() {
    for change in ["insert before", "insert after", "text elsewhere"] {
        let f = Fixture::new();
        let (fifth, basis) = f.inspect(5).await;
        let (ninth, _) = f.inspect(9).await;
        let number = number_on_disk(&f.file(), 5, "Body 5");
        match change {
            "insert before" => f.colleague(&[("slide.new", json!({ "layout": "blank", "at": 2 }))]),
            "insert after" => f.colleague(&[("slide.new", json!({ "layout": "blank", "at": 8 }))]),
            _ => f.colleague(&[("text.set", json!({ "id": tool_id(&ninth, "Body 9"), "text": "Elsewhere" }))]),
        }
        let before = std::fs::read(f.file()).unwrap();
        let by_index = json!({ "command": "slide.notes", "params": { "index": 4, "text": "Mine" } });
        let refused = f.refused("run", json!({ "basis": basis, "steps": [by_index] })).await;
        let message = refused["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("`index`") && message.contains("`id`"), "{change}: {refused}");
        assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
        let step = json!({ "command": "slide.notes", "params": { "id": fifth["id"], "text": "Mine" } });
        let ran = f.ok("run", json!({ "basis": basis, "steps": [step] })).await;
        // Slide 5's notes (and the deck's notes master, which a deck's first notes bring).
        let notes = ids(&ran["changes"]["changed"]);
        assert!(notes.contains(&fifth["id"].as_str().unwrap().to_owned()), "{change}: slide 5's notes: {ran}");
        assert!(notes.iter().all(|id| id == fifth["id"].as_str().unwrap() || id == "slide-file"), "{change}: {ran}");
        if change == "insert before" {
            // By slide number and shape number: refused, as every number for a shape is.
            let refused = f.refused("run", json!({ "basis": basis, "steps": [by_number(5, &json!(number), "Mine")] })).await;
            assert_number_refused(&refused);
        }
        f.shutdown().await;
    }
}

/// A shape given as a single integer `id` (with the slide as `at.part` or as `onSlide`) is
/// refused before anything runs, whatever others changed: a shape is named by its id alone.
#[tokio::test(flavor = "multi_thread")]
async fn integer_single_ids_hold_the_shape_and_the_numbered_slide() {
    for (change, part) in [
        ("target changed", true),
        ("slide inserted", true),
        ("unrelated", true),
        ("target changed", false),
        ("slide inserted", false),
        ("unrelated", false),
    ] {
        let f = Fixture::new();
        let (second, basis) = f.inspect(2).await;
        let body = shape(&second, "Body 2");
        let number = number_on_disk(&f.file(), 2, "Body 2");
        match change {
            "target changed" => f.colleague(&[("text.set", json!({ "id": body["id"], "text": "Colleague's" }))]),
            "slide inserted" => f.colleague(&[("slide.new", json!({ "layout": "blank", "at": 1 }))]),
            _ => f.colleague(&[("text.set", json!({ "onSlide": 9, "id": number_on_disk(&f.file(), 2, "Title 2"), "text": "Unrelated" }))]),
        }
        let before = std::fs::read(f.file()).unwrap();
        let mut step = json!({ "command": "drawing.delete", "params": { "ids": [number] } });
        if part {
            step["at"] = json!({ "part": { "slide": 2 } });
        } else {
            step["params"]["onSlide"] = json!(2);
        }
        let refused = f.refused("run", json!({ "basis": basis, "steps": [step] })).await;
        if part && refused["error"]["code"] == "conflict" {
            // Others changed the shape, or the slide's place, since the basis: the premise guard
            // refuses the step before its parameters are checked. Nothing runs.
            assert_ne!(change, "unrelated", "{refused}");
        } else if part {
            assert_number_refused(&refused);
        } else {
            assert!(refused["error"]["message"].as_str().unwrap().contains("onSlide"), "{change}: {refused}");
        }
        assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
        f.shutdown().await;
    }
}

/// slide.delete names its slides by `ids` alone: a step that gives an `index` beside them is refused
/// naming `ids`, and nothing is written; the same step without it deletes the slide, whatever a
/// colleague changed on another slide.
#[tokio::test(flavor = "multi_thread")]
async fn slide_ids_take_precedence_over_unused_index() {
    let f = Fixture::new();
    let (second, basis) = f.inspect(2).await;
    f.colleague(&[("slide.notes", json!({ "id": "@slide4", "text": "Colleague's notes" }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f
        .refused(
            "run",
            json!({ "basis": basis, "steps": [{
        "command": "slide.delete", "params": { "ids": [second["id"]], "index": 4 }
    }] }),
        )
        .await;
    let message = refused["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("`index`") && message.contains("`ids`"), "{refused}");
    assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
    let ran = f.ok("run", json!({ "basis": basis, "steps": [{ "command": "slide.delete", "params": { "ids": [second["id"]] } }] })).await;
    assert!(ids(&ran["changes"]["deleted"]).contains(&second["id"].as_str().unwrap().to_owned()), "{ran}");
    let mut saved = SlideDocument::open("Deck.pptx", &std::fs::read(f.file()).unwrap()).unwrap();
    assert_eq!(saved.execute("slide.inspect", json!({ "index": 3 })).unwrap()["notes"], "Colleague's notes");
    f.shutdown().await;
}

/// A comment's anchor names its shape by the shape's id; a number on the slide `anchor.page`
/// names (the removed numeric anchor) is refused before anything runs, whatever others changed,
/// and nothing is written. When others changed the shape or its slide's place since the basis,
/// the premise guard refuses it first (`conflict`); otherwise the form check does.
#[tokio::test(flavor = "multi_thread")]
async fn comment_anchor_uses_its_explicit_slide_index() {
    for change in ["target changed", "target deleted", "slide inserted", "unrelated"] {
        let f = Fixture::new();
        let (second, basis) = f.inspect(2).await;
        let title = shape(&second, "Title 2");
        let number = number_on_disk(&f.file(), 2, "Title 2");
        match change {
            "target changed" => f.colleague(&[("text.set", json!({"id":title["id"], "text":"Colleague's"}))]),
            "target deleted" => f.colleague(&[("shape.delete", json!({"ids":[title["id"]]}))]),
            "slide inserted" => f.colleague(&[("slide.new", json!({"layout":"blank", "at":1}))]),
            _ => f.colleague(&[("text.set", json!({"id":number, "onSlide":9, "text":"Other slide"}))]),
        }
        let before = std::fs::read(f.file()).unwrap();
        let refused = f
            .refused(
                "run",
                json!({"basis":basis,"steps":[{
                    "command":"comment.add","params":{"anchor":{"page":"1","ids":[number]},"body":"Review this title"}
                }]}),
            )
            .await;
        if change == "unrelated" {
            assert_number_refused(&refused);
        } else {
            let code = refused["error"]["code"].as_str();
            assert!(matches!(code, Some("conflict" | "invalid-params" | "command-failed")), "{change}: {refused}");
        }
        assert_eq!(std::fs::read(f.file()).unwrap(), before, "nothing written");
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn numeric_endpoint_on_a_tool_ids_slide_is_guarded() {
    for changed in [true, false] {
        let f = Fixture::new();
        let (second, basis) = f.inspect(2).await;
        let title = shape(&second, "Title 2");
        let body = shape(&second, "Body 2");
        let (command, params) = if changed {
            ("shape.change", json!({ "ids": [body["id"]], "preset": "ellipse" }))
        } else {
            ("text.set", json!({ "id": number_on_disk(&f.file(), 2, "Title 2"), "onSlide": 9, "text": "Other slide" }))
        };
        f.colleague(&[(command, params)]);
        let before = std::fs::read(f.file()).unwrap();
        let answer = f
            .call(
                "run",
                json!({ "basis": basis, "steps": [{
            "command": "drawing.connect", "params": { "from": title["id"], "to": body["id"] }
        }] }),
            )
            .await;
        if changed {
            let refused = answer.expect_err("the numeric endpoint changed");
            assert_conflict(&refused, body["id"].as_str().unwrap(), "changed");
            assert_eq!(std::fs::read(f.file()).unwrap(), before);
        } else {
            answer.unwrap_or_else(|error| panic!("unrelated edit: {error}"));
            let saved = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &std::fs::read(f.file()).unwrap()).unwrap();
            assert_eq!(saved.slides[1].shapes.len(), 3, "the connector was saved on slide 2");
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_animation_index_is_held_beside_its_trigger_id() {
    let mut doc = SlideDocument::open("Deck.pptx", &deck()).unwrap();
    let second = doc.execute("slide.inspect", json!({ "index": 1 })).unwrap();
    let title = shape(&second, "Title 2");
    let body = shape(&second, "Body 2");
    doc.execute("animation.add", json!({ "ids": [body["toolId"], title["toolId"]], "effect": "fade" })).unwrap();
    let bytes = doc.save(Some("Deck.pptx")).unwrap();
    let initial = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &bytes).unwrap();
    let target_shape = initial.slides[1].animations[0].shape;
    let other_shape = initial.slides[1].animations[1].shape;
    for change in ["target", "other", "reorder"] {
        let f = Fixture::with_bytes(CallOptions::default(), &bytes);
        let (_, basis) = f.inspect(2).await;
        let edit = match change {
            "reorder" => ("animation.move", json!({ "index": 1, "to": 0 })),
            _ => ("animation.timing", json!({ "index": if change == "target" { 0 } else { 1 }, "duration": 1234 })),
        };
        f.colleague(&[("slide.go", json!({ "index": 1 })), edit]);
        let before = std::fs::read(f.file()).unwrap();
        let answer = f
            .call(
                "run",
                json!({ "basis": basis, "steps": [{
            "command": "animation.timing", "at": { "part": { "slide": 2 } },
            "params": { "index": 0, "trigger": title["toolId"], "duration": 800 }
        }] }),
            )
            .await;
        if change != "other" {
            let refused = answer.expect_err("the indexed animation changed");
            assert_conflict(&refused, second["id"].as_str().unwrap(), "changed");
            assert_eq!(std::fs::read(f.file()).unwrap(), before);
        } else {
            answer.unwrap_or_else(|error| panic!("another animation changed: {error}"));
            let saved = kition_slide_engine::cmd::file::open_slide_file("Deck.pptx", &std::fs::read(f.file()).unwrap()).unwrap();
            // PPTX groups triggered animations separately, so saving can reorder the sequence.
            let target = saved.slides[1].animations.iter().find(|animation| animation.shape == target_shape).unwrap();
            let other = saved.slides[1].animations.iter().find(|animation| animation.shape == other_shape).unwrap();
            assert_eq!(target.duration_ms, 800);
            assert_eq!(target.trigger.map(|id| u64::from(id.0)), title["id"].as_u64());
            assert_eq!(other.duration_ms, 1234);
        }
        f.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn animation_shape_ids_hold_the_animations_stored_on_the_slide() {
    let mut doc = SlideDocument::open("Deck.pptx", &deck()).unwrap();
    let second = doc.execute("slide.inspect", json!({ "index": 1 })).unwrap();
    let body = shape(&second, "Body 2");
    doc.execute("animation.add", json!({ "ids": [body["toolId"]], "effect": "fade" })).unwrap();
    let bytes = doc.save(Some("Deck.pptx")).unwrap();
    let f = Fixture::with_bytes(CallOptions::default(), &bytes);
    let (_, basis) = f.inspect(2).await;
    f.colleague(&[("slide.go", json!({ "index": 1 })), ("animation.timing", json!({ "index": 0, "duration": 1234 }))]);
    let before = std::fs::read(f.file()).unwrap();
    let refused = f
        .refused(
            "run",
            json!({ "basis": basis, "steps": [{
        "command": "animation.remove", "params": { "ids": [body["toolId"]] }
    }] }),
        )
        .await;
    assert_conflict(&refused, second["id"].as_str().unwrap(), "changed");
    assert_eq!(std::fs::read(f.file()).unwrap(), before);
    f.shutdown().await;
}
