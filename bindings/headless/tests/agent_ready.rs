//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-slide` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_slide::SlideFiles;
use kition_slide_kit::{EDITOR_STATE, SANDBOXED, SlideDocument};

const MANIFEST: &str = include_str!("../../../kit.json");

fn kit() -> Headless<SlideDocument> {
    let info = KitInfo::from_manifest(MANIFEST, SANDBOXED, EDITOR_STATE).unwrap();
    Headless::<SlideDocument>::with_kdm_state_port(info).with_comment_members().with_file_identity(FileIdentity::Embedded(Arc::new(SlideFiles)))
}

#[test]
fn passes_the_shared_agent_ready_check() {
    kition_slide_kit::serve_agents_only();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Err(failures) = kition_headless::agent_ready::check(MANIFEST, repo, kit) {
        panic!("{failures:#?}");
    }
}
