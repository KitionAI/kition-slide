//! `kition-slide`: the Slide kit for Kition's agent. The same document the in-page
//! editor runs (`kition-slide-kit`), served headless over the Kit Protocol by
//! `kition-headless`, as the kit's `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`, `template.instantiate`, [`SlideFiles`]): a `.pptx`
//! Kition saved names its document id in Kition's custom XML part (S7), and opened it is that
//! document; one that names none (another program's) is a new document each time it opens, and
//! its fork is the same bytes.

use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_slide::SlideFiles;

/// Commands that use host-lent media or return export bytes in memory.
const SANDBOXED: &[&str] = kition_slide_kit::SANDBOXED;
/// `inspect()` keys about the editing session rather than the file.
const VOLATILE: &[&str] = kition_slide_kit::EDITOR_STATE;

fn main() -> std::process::ExitCode {
    // This process serves agents: its catalogue lists what an agent calls, one way each.
    kition_slide_kit::serve_agents_only();
    // Its fonts are files the kit brings, asked of the host once a deck's text needs one, as in a page.
    kition_slide_kit::fonts_from_package();
    let kit = KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, VOLATILE)
        .and_then(|kit| kit.with_resources(include_str!("../../../resources.lock.json")));
    let kit = match kit {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    let backend = Headless::<kition_slide_kit::SlideDocument>::with_kdm_state_port(kit.clone())
        .with_comment_members()
        .with_file_identity(FileIdentity::Embedded(std::sync::Arc::new(SlideFiles)));
    kition_headless::serve_backend(&kit, backend)
}
