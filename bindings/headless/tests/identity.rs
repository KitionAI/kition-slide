//! `file.identity` and `file.fork` (Kit Process Protocol section 5.6, KitModel M7a)
//! through the real `kition-slide` process. A `.kslide` holds its slides' content and document id
//! (S2, owner 2026-12-03): it, and a byte copy, are that document, and its fork is a copy under a
//! new id. A `.pptx` carries no Kition identity (document-data A1), whoever wrote it: `docId` is
//! `null` and it forks into the same bytes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kit_host::{HeadlessKit, LaunchOptions};
use kition_slide_kit::SlideDocument;

const LIMIT: Duration = Duration::from_secs(30);

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kition-slide-identity-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

async fn launch(dir: &Path) -> HeadlessKit {
    let mut options = LaunchOptions::new(env!("CARGO_BIN_EXE_kition-slide"));
    options.workspace = Some(dir.to_path_buf());
    HeadlessKit::launch(options).await.unwrap()
}

/// A new deck saved as `name` (`.kslide` or `.pptx`).
fn deck(name: &str) -> Vec<u8> {
    SlideDocument::create(name, 960, 540).unwrap().save(Some(name)).unwrap()
}

/// A `.pptx` as another program writes one: a new deck's package (no Kition part).
fn foreign_pptx() -> Vec<u8> {
    let bytes = deck("Plan.pptx");
    assert!(!holds_doc_id(&bytes), "no Kition part");
    bytes
}

#[tokio::test]
async fn a_kslide_is_its_document_and_a_pptx_without_an_id_forks_unchanged() {
    let dir = workspace("plain");
    let (kslide, pptx) = (deck("Plan.kslide"), foreign_pptx());
    let id = kition_slide_kit::kdm_model::kslide::open(&kslide, kition_kit::kdm::ActorId::random()).unwrap().doc_id().to_string();
    std::fs::write(dir.join("Plan.kslide"), &kslide).unwrap();
    std::fs::copy(dir.join("Plan.kslide"), dir.join("Copy.kslide")).unwrap();
    std::fs::write(dir.join("Plan.pptx"), &pptx).unwrap();
    let kit = launch(&dir).await;
    assert!(kit.serves("file.identity"), "{}", kit.capabilities());
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap();
    assert_eq!(kit.capabilities()["features"], manifest["headless"]["features"], "kit.json lists exactly the features kit.initialize answers");

    // A .kslide, and a byte copy of it, are its document; a .pptx without Kition's part and an
    // empty file carry none.
    for path in ["Plan.kslide", "Copy.kslide"] {
        assert_eq!(kit.identity(path, LIMIT).await.unwrap().doc_id.map(|id| id.to_string()), Some(id.clone()), "{path}");
    }
    assert_eq!(kit.identity("Plan.pptx", LIMIT).await.unwrap().doc_id, None);
    std::fs::write(dir.join("Empty.kslide"), b"").unwrap();
    assert_eq!(kit.identity("Empty.kslide", LIMIT).await.unwrap().doc_id, None);

    // A .kslide forks into a copy under a new id; the source is unchanged; the fork opens as a deck.
    let fork = kit.fork("Plan.kslide", "Fork.kslide", LIMIT).await.unwrap();
    let fork_id = fork.doc_id.map(|id| id.to_string()).expect("the fork has an id");
    assert_ne!(fork_id, id);
    assert_eq!(fork.name, "Fork.kslide");
    assert!(!fork.version.is_empty());
    let forked = std::fs::read(dir.join("Fork.kslide")).unwrap();
    assert_eq!(kition_slide_kit::kdm_model::kslide::open(&forked, kition_kit::kdm::ActorId::random()).unwrap().doc_id().to_string(), fork_id);
    assert_eq!(std::fs::read(dir.join("Plan.kslide")).unwrap(), kslide, "the source is unchanged");
    // A fork of the fork is another document again.
    let again = kit.fork("Fork.kslide", "Again.kslide", LIMIT).await.unwrap();
    let again_id = again.doc_id.map(|id| id.to_string()).expect("the fork has an id");
    assert!(again_id != fork_id && again_id != id);

    // A .pptx without an id forks into the same bytes, with no docId.
    let fork = kit.fork("Plan.pptx", "Fork.pptx", LIMIT).await.unwrap();
    assert_eq!(fork.doc_id, None);
    assert_eq!(std::fs::read(dir.join("Fork.pptx")).unwrap(), pptx, "a file without a KDM state forks unchanged");
    assert_eq!(std::fs::read(dir.join("Plan.pptx")).unwrap(), pptx, "the source is unchanged");
    for target in ["Fork.kslide", "Fork.pptx"] {
        let state = kit.open(target, true, LIMIT).await.unwrap();
        assert!(state["documentId"].is_string(), "the fork opens as a deck: {state}");
        kit.request("file.close", serde_json::json!({ "documentId": state["documentId"] }), LIMIT).await.unwrap();
    }

    // A fork never replaces a file.
    std::fs::write(dir.join("Taken.kslide"), b"mine").unwrap();
    let taken = kit.fork("Plan.kslide", "Taken.kslide", LIMIT).await.unwrap_err();
    assert_eq!(taken.reason(), Some("file_conflict"), "{taken}");
    assert_eq!(std::fs::read(dir.join("Taken.kslide")).unwrap(), b"mine", "the existing file is kept");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

/// A `.pptx` Kition saved (a new deck saved before any edit) carries no Kition identity
/// (document-data A1): it and a byte copy name no document, and its fork is the same bytes, with no
/// id, that open as a deck.
#[tokio::test]
async fn a_pptx_naming_its_document_is_that_document_and_forks_under_a_new_id() {
    let dir = workspace("pptx");
    let pptx = deck("Plan.pptx");
    assert!(!holds_doc_id(&pptx), "a new .pptx names no document");
    std::fs::write(dir.join("Plan.pptx"), &pptx).unwrap();
    std::fs::copy(dir.join("Plan.pptx"), dir.join("Copy.pptx")).unwrap();
    let kit = launch(&dir).await;
    for path in ["Plan.pptx", "Copy.pptx"] {
        assert_eq!(kit.identity(path, LIMIT).await.unwrap().doc_id, None, "{path}");
    }

    let fork = kit.fork("Plan.pptx", "Fork.pptx", LIMIT).await.unwrap();
    assert_eq!(fork.doc_id, None, "the fork names no document");
    assert_eq!(std::fs::read(dir.join("Fork.pptx")).unwrap(), pptx, "the fork is the same bytes");
    assert_eq!(std::fs::read(dir.join("Plan.pptx")).unwrap(), pptx, "the source is unchanged");
    let state = kit.open("Fork.pptx", true, LIMIT).await.unwrap();
    assert!(state["documentId"].is_string(), "the fork opens as a deck: {state}");
    kit.shutdown(Duration::from_secs(5)).await;
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether a package holds a Kition document id anywhere (a `<docId>` part).
fn holds_doc_id(package: &[u8]) -> bool {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    (0..zip.len()).any(|i| {
        let mut bytes = Vec::new();
        zip.by_index(i).unwrap().read_to_end(&mut bytes).unwrap();
        bytes.windows(b"<docId>".len()).any(|window| window == b"<docId>")
    })
}
