//! Media in a deck as an agent works on it: the headless `kition-slide` executable under the kits'
//! server (`kition-kits`).
//!
//! Cases: `regressions/issue-checked-runs-with-media`, `regressions/issue-files-by-workspace-path`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;

use kition_kit::KitDocument;
use kition_kit_server::protocol::base64;
use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

/// A red pixel, as PNG.
const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";

/// A tenth of a second of silence, as WAV.
fn tone() -> Vec<u8> {
    let (rate, samples) = (8000u32, 800u32);
    let mut wav = Vec::from(*b"RIFF");
    wav.extend((36 + samples * 2).to_le_bytes());
    wav.extend(*b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1u16, 1].into_iter().flat_map(u16::to_le_bytes));
    wav.extend([rate, rate * 2].into_iter().flat_map(u32::to_le_bytes));
    wav.extend([2u16, 16].into_iter().flat_map(u16::to_le_bytes));
    wav.extend(*b"data");
    wav.extend((samples * 2).to_le_bytes());
    wav.resize(wav.len() + samples as usize * 2, 0);
    wav
}

struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
}

impl Fixture {
    /// A workspace with an empty deck at each of `decks`, a picture at each of `pictures`, and a
    /// sound (`assets/tone.wav`).
    fn new(decks: &[&str], pictures: &[&str]) -> Self {
        let kit = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let write = |path: &str, bytes: &[u8]| {
            let file = workspace.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        };
        for deck in decks {
            write(deck, &SlideDocument::create("Deck.pptx", 960, 540).unwrap().save(Some("Deck.pptx")).unwrap());
        }
        for picture in pictures {
            write(picture, &base64::decode(RED).unwrap());
        }
        write("assets/tone.wav", &tone());
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(kit, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        Self { kits, workspace }
    }

    async fn call(&self, action: &str, input: Value) -> Result<Value, Value> {
        match parts::call_as(&self.kits, self.workspace.path(), &format!("slide_{action}"), &input, CallOptions::default(), "agent-me").await {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("slide_{action} is no tool"),
        }
    }

    async fn revision(&self, deck: &str) -> String {
        let seen = self.call("inspect", json!({ "path": deck })).await.unwrap();
        seen["revision"].as_str().unwrap_or_else(|| panic!("a revision: {seen}")).to_owned()
    }

    /// The pictures' bytes in the `.pptx` at `deck`.
    fn pictures(&self, deck: &str) -> usize {
        let file = std::fs::File::open(self.workspace.path().join(deck)).unwrap();
        zip::ZipArchive::new(file).unwrap().file_names().filter(|name| name.starts_with("ppt/media/")).count()
    }
}

fn picture(path: &str) -> Value {
    json!({ "command": "drawing.insert", "params": {
        "kind": "picture", "picture": { "path": path }, "frame": { "x": 60, "y": 60, "width": 100, "height": 80 }
    } })
}

fn text(words: &str) -> Value {
    json!({ "command": "drawing.insert", "params": {
        "kind": "textBox", "frame": { "x": 60, "y": 200, "width": 300, "height": 40 }, "text": { "paragraphs": [{ "runs": [{ "text": words }] }] }
    } })
}

/// A run with `basis` plans its steps on a copy of the deck first. The copy was refused for a deck
/// that held media once the session had an edit to undo, so every such run of two steps or more was.
#[tokio::test(flavor = "multi_thread")]
async fn a_checked_run_of_several_steps_follows_an_edit_of_a_deck_with_media() {
    let deck = "deck.pptx";
    let f = Fixture::new(&[deck], &["assets/a.png"]);
    f.call("run", json!({ "path": deck, "steps": [picture("assets/a.png")] })).await.unwrap();
    // Saved edits, then unsaved ones, are there to undo.
    for save in [true, false, true] {
        let basis = f.revision(deck).await;
        let mut named = text("Named");
        named["as"] = json!("box");
        let fill = json!({ "command": "drawing.format", "params": { "ids": ["$box"], "fill": { "color": { "rgb": "#FFEE00" } } } });
        let ran = f.call("run", json!({ "path": deck, "basis": basis, "save": save, "steps": [named, fill, text("Third")] })).await;
        let ran = ran.unwrap_or_else(|refused| panic!("{refused}"));
        assert_eq!(ran["completed"].as_array().map(Vec::len), Some(3), "{ran}");
    }
    // The plan reads a file as the run does, and what it finds wrong is said of the step.
    let basis = f.revision(deck).await;
    let ran = f.call("run", json!({ "path": deck, "basis": basis, "steps": [picture("assets/a.png"), text("Beside it")] })).await;
    assert!(ran.is_ok(), "{ran:?}");
    assert_eq!(f.pictures(deck), 1, "the same picture is stored once");
    f.kits.shutdown().await;
}

/// An agent names a file by its path in the workspace (KHP A29), whatever folder the deck is in,
/// with and without `basis`; the kit asks its host for it from the deck's folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_named_by_its_workspace_path_whatever_the_decks_folder() {
    for deck in ["deck.pptx", "pptx/deck.pptx", "pptx/2026/deck.pptx"] {
        let f = Fixture::new(&[deck], &["assets/a.png", "pptx/media/b.png"]);
        for path in ["assets/a.png", "pptx/media/b.png"] {
            f.call("run", json!({ "path": deck, "steps": [picture(path)] })).await.unwrap_or_else(|refused| panic!("{path} in {deck}: {refused}"));
            let basis = f.revision(deck).await;
            let checked = json!({ "path": deck, "basis": basis, "steps": [text("Beside it"), picture(path)] });
            f.call("run", checked).await.unwrap_or_else(|refused| panic!("{path} in {deck}, with a basis: {refused}"));
        }
        let sound = json!({ "command": "audio.insert", "params": { "path": "assets/tone.wav" } });
        f.call("run", json!({ "path": deck, "steps": [sound] })).await.unwrap_or_else(|refused| panic!("a sound in {deck}: {refused}"));
        let absolute = f.workspace.path().join("assets/a.png");
        f.call("run", json!({ "path": deck, "steps": [picture(absolute.to_str().unwrap())] })).await.unwrap();

        let step = picture("assets/a.png");
        let batch = json!({ "path": deck, "ops": [{ "op": "command", "id": step["command"], "params": step["params"] }] });
        match parts::call_as_environment(&f.kits, f.workspace.path(), "slide_batch", &batch, CallOptions::default(), "agent-me").await {
            Some(Ok(_)) => {}
            refused => panic!("a batch in {deck}: {refused:?}"),
        }

        // One form: a path from the deck's folder names nothing, and one through `..` is refused.
        let missing = f.call("run", json!({ "path": deck, "steps": [picture("media/b.png")] })).await.unwrap_err();
        let said = missing["error"]["message"].as_str().unwrap();
        assert!(said.contains("media/b.png") && !said.contains("../"), "the file as the agent named it: {said}");
        let refused = f.call("run", json!({ "path": deck, "steps": [picture("../assets/a.png")] })).await.unwrap_err();
        assert_eq!(refused["error"]["code"], "not-allowed", "{refused}");
        f.kits.shutdown().await;
    }
}
