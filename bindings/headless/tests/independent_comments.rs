//! A thread is named by its id, `thread:<KDM object id>`, never by its place (review.rs::find_thread).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use kition_slide_model::SlideFile;
use serde_json::{Value, json};

const NAME: &str = "Comments.pptx";

struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
        for slide in 0..3 {
            if slide > 0 {
                doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
            }
            let page = doc.execute("slide.inspect", json!({"index": slide})).unwrap()["id"].clone();
            for index in 0..3 {
                doc.execute(
                    "comment.add",
                    json!({"anchor": {"page": page}, "body": format!("Thread {slide}:{index}"), "author": "reader", "name": "Reader",
                        "created": format!("2026-11-13T10:00:0{index}Z")}),
                )
                .unwrap();
            }
        }
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(NAME), doc.save(Some(NAME)).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        Self { kits, workspace }
    }

    fn file(&self) -> PathBuf {
        self.workspace.path().join(NAME)
    }

    fn deck(&self) -> SlideFile {
        kition_slide_engine::cmd::file::open_slide_file(NAME, &std::fs::read(self.file()).unwrap()).unwrap()
    }

    fn rewrite(&self, change: impl FnOnce(&mut SlideFile)) {
        let mut deck = self.deck();
        change(&mut deck);
        let modified = std::fs::metadata(self.file()).unwrap().modified().unwrap() - Duration::from_secs(3600);
        std::fs::write(self.file(), kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap()).unwrap();
        std::fs::File::options().write(true).open(self.file()).unwrap().set_modified(modified).unwrap();
    }

    async fn call(&self, action: &str, mut params: Value) -> Result<Value, Value> {
        params["path"] = json!(NAME);
        match parts::call_as(&self.kits, self.workspace.path(), &format!("slide_{action}"), &params, CallOptions::default(), "comment-reader").await {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("missing slide_{action}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_named_by_its_id_is_that_thread_whatever_changed_beside_it() {
    for command in ["comment.reply", "comment.delete", "comment.resolve"] {
        for related in [true, false] {
            let f = Fixture::new();
            let seen = f.call("inspect", json!({"target": {"slide": 3}})).await.unwrap();
            let basis = seen["revision"].as_str().unwrap();
            let target = f.deck().slides[2].comments[1].id.clone();
            f.rewrite(|deck| {
                if related {
                    // Another thread on the same slide goes: the named one moves up a place.
                    Arc::make_mut(&mut deck.slides[2]).comments.remove(0);
                } else {
                    Arc::make_mut(&mut deck.slides[0]).name = "Colleague's unrelated name".into();
                }
            });
            let mut params = json!({"id": format!("thread:{target}")});
            if command == "comment.reply" {
                params["body"] = json!("My reply");
            }
            let result =
                f.call("run", json!({"basis": basis, "steps": [{"command": command, "params": params, "at": {"part": {"slide": 3}}}]})).await;
            f.kits.shutdown().await;
            result.unwrap_or_else(|error| panic!("{command} {params} (related {related}): {error}"));
            let deck = f.deck();
            let thread = deck.slides[2].comments.iter().find(|thread| thread.id == target);
            match command {
                "comment.reply" => assert_eq!(thread.unwrap().replies.last().unwrap().text, "My reply"),
                "comment.resolve" => assert!(thread.unwrap().resolved),
                "comment.delete" => assert!(thread.is_none()),
                _ => unreachable!(),
            }
            // Only the named thread changed: the other threads of the slide are as they were.
            let left = if related { 2 } else { 3 };
            assert_eq!(deck.slides[2].comments.len(), left - usize::from(command == "comment.delete"));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_named_by_its_place_or_its_bare_id_is_refused() {
    let f = Fixture::new();
    let target = f.deck().slides[2].comments[1].id.clone();
    let before = std::fs::read(f.file()).unwrap();
    for id in ["@2:1".to_owned(), target.clone(), format!("comment:{target}")] {
        let result = f.call("run", json!({"steps": [{"command": "comment.resolve", "params": {"id": id}, "at": {"part": {"slide": 3}}}]})).await;
        assert!(result.is_err(), "{id} names no thread: a thread's id is thread:<id>");
        assert_eq!(std::fs::read(f.file()).unwrap(), before, "a refusal wrote bytes");
    }
    f.kits.shutdown().await;
}

/// The people a comment mentions are rewritten and deleted with it: when they changed since the
/// basis, with the same words, neither is done over them.
#[tokio::test(flavor = "multi_thread")]
async fn a_comment_whose_mentions_changed_since_is_neither_edited_nor_deleted() {
    for command in ["comment.edit", "comment.delete"] {
        let f = Fixture::new();
        f.rewrite(|deck| Arc::make_mut(&mut deck.slides[2]).comments[1].text = "Ask @Ann".into());
        let seen = f.call("inspect", json!({"target": {"slide": 3}})).await.unwrap();
        let basis = seen["revision"].as_str().unwrap();
        f.rewrite(|deck| {
            Arc::make_mut(&mut deck.slides[2]).comments[1].mentions =
                vec![kition_slide_model::CommentMention { person: "Ann".into(), name: "Ann".into(), start: 4, length: 4 }];
        });
        let deck = f.deck();
        let comment = &deck.slides[2].comments[1];
        assert_eq!((comment.text.as_str(), comment.mentions.len()), ("Ask @Ann", 1), "only the mention is new");
        let mut params = json!({"id": format!("comment:{}", comment.head)});
        if command == "comment.edit" {
            params["body"] = json!("Ask @Ann today");
        }
        let before = std::fs::read(f.file()).unwrap();
        let result = f.call("run", json!({"basis": basis, "steps": [{"command": command, "params": params}]})).await;
        let error = result.expect_err("written over another writer's mention");
        assert_eq!(error["error"]["code"], "conflict", "{command}: {error}");
        assert_eq!(std::fs::read(f.file()).unwrap(), before, "a refusal wrote bytes");
        f.kits.shutdown().await;
    }
}
