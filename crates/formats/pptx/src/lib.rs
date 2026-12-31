//! PPTX import and export: Office Open XML PresentationML / DrawingML, written from the public
//! ECMA-376 standard.
//!
//! [`import`] reads a package into the Kition Slide model, or refuses it: a save writes what was read
//! over the file, so a part of the presentation that is missing, malformed or over a size, depth or
//! count is an error that names it, never left out. [`export`] writes a valid package that opens
//! without a repair prompt.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod autofit_ext;
mod chart_ext;
mod clip_ext;
mod comments_ext;
mod custom_props;
mod diagram_ids;
mod doc_id;
mod font_faces_ext;
pub mod fontdata;
mod grammar;
mod kept_parts;
mod layout_id;
mod maps;
mod member_ids;
mod names;
pub mod notes_page;
mod opc;
mod picture_ext;
mod playback;
mod png;
pub(crate) mod read;
pub mod stored;
mod tables;
mod write;
mod xml;

use kition_slide_model::SlideFile;

pub use names::Names;
pub use write::{export_from, export_over};

/// The most paragraphs one text is read with.
pub const MAX_PARAGRAPHS: usize = 100_000;

/// The program a file Kition writes names (`docProps/app.xml`, `Application`).
pub(crate) const APPLICATION: &str = "Kition Slide";

/// Extension URI of the `p14` section list in `presentation.xml`.
pub(crate) const SECTION_EXT_URI: &str = "{521415D9-36F7-43E2-AB2F-B90AF26B5E84}";

#[derive(Debug, thiserror::Error)]
pub enum PptxError {
    #[error("not a PPTX file: {0}")]
    NotPptx(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("write failed: {0}")]
    Write(String),
    #[error("malformed XML: {0}")]
    Xml(String),
    /// More than the kit opens. A host tells the person by the words `too-large:` and
    /// `at most <n> MB`, so both stay in the text.
    #[error("too-large: {0}")]
    TooLarge(String),
    /// Something the presentation holds cannot be read. A host tells the person by the word
    /// `damaged:`, as for a `.kslide`.
    #[error("damaged: {0}")]
    Damaged(String),
}

/// Does this look like an OOXML package (zip with `[Content_Types].xml`)?
///
/// The part is looked up in the zip's central directory, not in the leading bytes: writers may
/// store it anywhere in the archive (some writers put it last, megabytes in).
pub fn sniff(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"PK") {
        return false;
    }
    zip::ZipArchive::new(std::io::Cursor::new(bytes)).map(|z| z.index_for_name("[Content_Types].xml").is_some()).unwrap_or(false)
}

/// Read a `.pptx` / `.potx` / `.ppsx` package.
pub fn import(bytes: &[u8]) -> Result<SlideFile, PptxError> {
    read::import(bytes)
}

/// Read a `.pptx` / `.potx` / `.ppsx` package, and what it calls its parts, for a save over it.
pub fn import_named(bytes: &[u8]) -> Result<(SlideFile, Names), PptxError> {
    read::import_named(bytes)
}

/// Write a `.pptx` package.
pub fn export(p: &SlideFile) -> Result<Vec<u8>, PptxError> {
    write::export(p)
}

/// Write a `.potx` package: a `.pptx` package with the template's main part.
pub fn export_template(p: &SlideFile) -> Result<Vec<u8>, PptxError> {
    write::export_template(p)
}

/// The notes master a file written from `p` reads back with when `p` has notes but no notes
/// master of its own (the writer then writes a default one), so a model can hold, before it is
/// saved, what its saved file opens as. Written and read with one slide
/// of `p` and its masters, without its media; `None` when that fails.
pub fn default_notes_master(p: &SlideFile) -> Option<kition_slide_model::Master> {
    let mut probe = p.clone();
    let mut slide = (**probe.slides.first()?).clone();
    slide.shapes.clear();
    slide.animations.clear();
    slide.timing = None;
    slide.comments.clear();
    slide.notes = kition_slide_model::text::TextBody::plain("-");
    probe.slides = vec![std::sync::Arc::new(slide)];
    probe.notes_master = None;
    probe.handout_master = None;
    probe.sections.clear();
    probe.custom_shows.clear();
    probe.media.clear();
    probe.embedded_fonts.clear();
    probe.embedded_font_rels.clear();
    let back = import(&export(&probe).ok()?).ok()?;
    back.notes_master.map(|master| (*master).clone())
}

/// Whether other programs show `chart` of a saved `.pptx` as one of another type (a waterfall as
/// columns): a chart part has no elements for its own. Opened again here it is what it was.
pub fn chart_of_another_type_there(chart: &kition_slide_model::Chart) -> bool {
    chart_ext::another_type_there(chart)
}

/// The number a zoom of kept `xml` has for the slide it shows: its presentation's own
/// ([`kition_slide_model::Slide::file_id`]).
pub fn zoomed_slide(xml: &str) -> Option<u32> {
    if !xml.contains("sldZmObj") {
        return None;
    }
    crate::xml::parse(xml.as_bytes()).ok()?.root.find("sldZmObj")?.u32("sldId")
}

/// The kept `xml` of a zoom naming no slide: its number is a slide's in the presentation it was read
/// from, and another slide may have it elsewhere. It is written as its picture.
pub fn zoom_to_none(xml: &str) -> Option<String> {
    let mut root = crate::xml::parse(xml.as_bytes()).ok()?.root;
    fn clear(el: &mut crate::xml::El, depth: usize) {
        if depth > crate::xml::MAX_DEPTH {
            return;
        }
        if el.is("sldZmObj") {
            el.set_attr("sldId", "0");
        }
        el.elements_mut().for_each(|child| clear(child, depth + 1));
    }
    clear(&mut root, 0);
    Some(root.to_xml())
}

/// Content type for a file name's extension.
pub(crate) fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "webp" => "image/webp",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "avi" => "video/x-msvideo",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "wma" => "audio/x-ms-wma",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "fntdata" => "application/x-fontdata",
        _ => "application/octet-stream",
    }
}
