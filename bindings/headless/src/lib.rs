//! What the `kition-slide` executable and its tests share: where a slide file keeps its document's
//! identity (`file.identity`, `file.fork`, `template.instantiate`).

/// Where a slide file keeps its document's identity (`file.identity`, `file.fork`).
pub struct SlideFiles;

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
