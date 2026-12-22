//! The KHP Agent-ready phases (KHP `spec/conformance.md`) through kition-sdk's shared check
//! (`kition_headless::agent_ready`), against the backend `kition-slide` serves over the Kit
//! Protocol, on the fixtures in `conformance/`.
//!
//! kit.json still claims `basic`: `khp check` also asks that a diagnostic's target that names an
//! object is not drawn as the whole slide (KHP A24), and `file.render` draws the slide the object is
//! on. Everything else of the tier is kept here, so the manifest is read as if it claimed the tier.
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
    let mut claimed: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    claimed["level"] = "agent-ready".into();
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    if let Err(failures) = kition_headless::agent_ready::check(&claimed.to_string(), repo, kit) {
        panic!("{failures:#?}");
    }
}
