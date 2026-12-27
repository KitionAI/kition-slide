//! A new presentation from a given one (`KitTemplates 1.0`, engine rule E23): the engine's two
//! pure functions the SDK runs in a page and headless, `fork_file` (TI1) and `instantiate_format`
//! (TF2).
//!
//! - A `.kslide` embeds the presentation's KDM state: its fork is a copy under a new internal id
//!   with no history, and a new presentation made from it leaves the state's comment threads out
//!   unless they are kept (the SDK's `session::fork_embedded` and `session::instantiate_embedded`).
//! - A PowerPoint package (`.pptx`, and the template formats `.potx` and `.potm`, which are written
//!   as `.pptx`) carries no Kition id, so its fork is its bytes. A new presentation made from it is
//!   the presentation written again: the main part's content type is the presentation's (the
//!   package's `[Content_Types].xml` with it), the creation and modification times are `now`, the
//!   revision number starts again, the author and the title are the ones given (TI5), and its
//!   comments, legacy and modern, with their authors, are left out unless they are kept. A
//!   `.potm`'s VBA project cannot go into a `.pptx`: it is left out and reported as
//!   `macros_dropped` (TF3).

use kition_kit::template::{InstantiateFormatParams, InstantiatedFormat, Lossy, TemplateError, TemplateProperties};

use crate::kdm_model;

/// The manifest's PowerPoint formats a new presentation is written again from.
const POWERPOINT: [&str; 3] = ["pptx", "potx", "potm"];

/// The content types of a VBA project and the parts only it leads to.
const MACROS: &str = "application/vnd.ms-office.vbaProject";

/// The file `bytes` (manifest format `format`) as a new presentation (TI1).
pub(crate) fn fork_file(bytes: &[u8], format: &str) -> Result<Vec<u8>, String> {
    if format != "slide" {
        return Ok(bytes.to_vec());
    }
    kition_kit::session::fork_embedded(
        bytes,
        <kdm_model::SlideModel as kition_kit::session::KitModel>::schema(),
        crate::collab::embedded_kdm_state,
        crate::collab::replace_kdm_state,
    )
}

/// The file `bytes` (manifest format `format`) as the new presentation `params` asks for (TF2).
pub(crate) fn instantiate_format(bytes: &[u8], format: &str, params: &InstantiateFormatParams) -> Result<InstantiatedFormat, TemplateError> {
    if format == "slide" {
        return kition_kit::session::instantiate_embedded(
            bytes,
            format,
            params,
            <kdm_model::SlideModel as kition_kit::session::KitModel>::schema(),
            crate::collab::embedded_kdm_state,
            crate::collab::replace_kdm_state,
        );
    }
    let written = params.instantiates_as.as_deref().unwrap_or(format);
    if !POWERPOINT.contains(&format) {
        return Err(TemplateError::unsupported(format!("this kit reads no format {format}")));
    }
    if written != "pptx" {
        return Err(TemplateError::unsupported(format!("a new presentation is written as .pptx, not .{written}")));
    }
    let read = kition_slide_engine::cmd::file::read_document(&format!("template.{format}"), None, bytes)
        .map_err(|error| TemplateError::invalid(error.to_string()))?;
    let mut doc = (*read.doc).clone();
    let mut lossy = Vec::new();
    let before = doc.kept_parts.len();
    doc.kept_parts.retain(|part| !part.content_type.starts_with(MACROS) && !part.rel_type.ends_with("/vbaProject"));
    if doc.kept_parts.len() != before {
        lossy.push(Lossy {
            code: "macros_dropped".into(),
            detail: "The presentation's macros (its VBA project) are left out: a .pptx presentation cannot hold them.".into(),
        });
    }
    // TI4: nothing of the template's past.
    doc.props.created = params.now.clone();
    doc.props.modified = params.now.clone();
    doc.props.revision = 0;
    doc.props.last_modified_by.clear();
    // TI5: the author and the title, where the core properties hold them.
    let mut properties = TemplateProperties::default();
    if let Some(author) = &params.properties.author {
        doc.props.author = author.clone();
        properties.author = Some(author.clone());
    }
    if let Some(title) = &params.properties.title {
        doc.props.title = title.clone();
        properties.title = Some(title.clone());
    }
    if params.comments.is_drop() {
        doc.orphans.clear();
        for slide in &mut doc.slides {
            if !slide.comments.is_empty() {
                std::sync::Arc::make_mut(slide).comments.clear();
            }
        }
    }
    // What the new presentation does not change is as the template has it.
    let bytes = read.opened.new_from(&doc).map_err(|error| TemplateError::invalid(error.to_string()))?;
    Ok(InstantiatedFormat { bytes, format: "pptx".into(), lossy, properties })
}
