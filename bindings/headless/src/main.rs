//! `kition-slide`: the Slide kit for Kition's agent. The same document the in-page
//! editor runs (`kition-slide-kit`), served headless over the Kit Protocol by
//! `kition-headless`, as the kit's `kit.json` declares it, with the object model
//! (`model.describe`, `model.batch`) over the document's change exchange, and the identity a file
//! carries (`file.identity`, `file.fork`): a `.pptx` Kition saved names its document id in
//! Kition's custom XML part (S7), and opened it is that document; one that names none (another
//! program's) is a new document each time it opens, and its fork is the same bytes.

use kition_headless::{FileIdentity, Headless, KitInfo};

/// Commands that use host-lent media or return export bytes in memory.
const SANDBOXED: &[&str] = kition_slide_kit::SANDBOXED;
/// `inspect()` keys about the editing session rather than the file.
const VOLATILE: &[&str] = kition_slide_kit::EDITOR_STATE;

fn main() -> std::process::ExitCode {
    // This process serves agents: its catalogue lists what an agent calls, one way each.
    kition_slide_kit::serve_agents_only();
    let kit = match KitInfo::from_manifest(include_str!("../../../kit.json"), SANDBOXED, VOLATILE) {
        Ok(kit) => kit,
        Err(error) => {
            eprintln!("kit: {error}");
            return std::process::ExitCode::from(2);
        }
    };
    let backend = Headless::<kition_slide_kit::SlideDocument>::with_kdm_state_port(kit.clone())
        .with_file_identity(FileIdentity::Embedded(std::sync::Arc::new(SlideFiles)));
    kition_headless::serve_backend(&kit, backend)
}

/// Where a slide file keeps its document's identity (`file.identity`, `file.fork`).
struct SlideFiles;

fn unsupported(error: impl std::fmt::Display) -> kition_kit_server::RpcError {
    kition_kit_server::RpcError::kit_detail(kition_kit_server::ErrorReason::UnsupportedFormat, error.to_string())
}

impl kition_kit_server::EmbeddedKdmState for SlideFiles {
    fn schema(&self) -> std::sync::Arc<kition_kit::kdm::Schema> {
        <kition_slide_kit::kdm_model::SlideModel as kition_kit::session::KitModel>::schema()
    }

    fn kdm_state(&self, file: &[u8]) -> Result<Option<Vec<u8>>, kition_kit_server::RpcError> {
        kition_slide_kit::collab::embedded_kdm_state(file).map_err(unsupported)
    }

    fn replace(&self, file: &[u8], snapshot: &[u8]) -> Result<Vec<u8>, kition_kit_server::RpcError> {
        kition_slide_kit::collab::replace_kdm_state(file, snapshot).map_err(unsupported)
    }
}
