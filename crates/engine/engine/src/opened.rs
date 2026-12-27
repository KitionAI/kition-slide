//! The PowerPoint file an open presentation was read from or last written to, kept in memory so that
//! a save writes what nobody changed as that file has it ([`kition_slide_pptx::export_over`]): the
//! very bytes of the slides, layouts and pictures no one touched, with what this kit does not read.
//! It is no part of the document, and a KDM state has none of it.

use std::cell::RefCell;
use std::sync::Arc;

use kition_office_core::original::Source;
use kition_slide_model::SlideFile;
use kition_slide_pptx::Names;

use crate::{EngineError, Result};

/// What is known of the file: what it calls its parts, and the presentation as it reads.
#[derive(Clone, Debug)]
struct Known {
    names: Names,
    doc: Arc<SlideFile>,
}

/// The file beside an open presentation; empty for a new one and one read from a `.kslide`.
#[derive(Debug, Default)]
pub struct Opened(RefCell<Source<Known>>);

impl Opened {
    /// For `doc`, read from the PowerPoint file `bytes`, whose parts are called `names`.
    pub fn read(bytes: &[u8], names: Names, doc: Arc<SlideFile>) -> Self {
        let format = names.format().to_owned();
        Opened(RefCell::new(Source::read(&format, bytes.to_vec(), Known { names, doc })))
    }

    /// The same file for `is`, the presentation it reads as under other numbers for its masters,
    /// layouts and media.
    #[must_use]
    pub fn numbered_as(&self, is: &Arc<SlideFile>) -> Self {
        let source = self.0.borrow();
        let Some(file) = source.file() else { return Opened::default() };
        let names = file.known.names.clone().numbered_as(&file.known.doc, is);
        Opened(RefCell::new(Source::read(&file.format, file.bytes.clone(), Known { names, doc: is.clone() })))
    }

    /// `doc` as a file in `format` (`pptx`, `potx`), over the file it was read from. The file is
    /// that one once the host says it was saved ([`Self::saved`]).
    pub fn write(&self, doc: &SlideFile, format: &str) -> Result<Vec<u8>> {
        let doc = crate::cmd::file::fitted(doc);
        let Some((bytes, names)) = self.over_file(&doc, format)? else { return crate::cmd::file::powerpoint(&doc, format) };
        let bytes = Arc::new(bytes);
        self.0.borrow_mut().give(format, bytes.clone(), Known { names, doc: Arc::new(doc) });
        Ok(bytes.to_vec())
    }

    /// [`Self::write`] for a copy beside the file, which the next save does not go over, also one made
    /// between a save and the host's word that it reached the file.
    pub fn copy(&self, doc: &SlideFile, format: &str) -> Result<Vec<u8>> {
        let doc = crate::cmd::file::fitted(doc);
        match self.over_file(&doc, format)? {
            Some((bytes, _)) => Ok(bytes),
            None => crate::cmd::file::powerpoint(&doc, format),
        }
    }

    /// `doc`, fitted, as a file in `format` over the one there is, with what that calls its parts.
    fn over_file(&self, doc: &SlideFile, format: &str) -> Result<Option<(Vec<u8>, Names)>> {
        let source = self.0.borrow();
        let Some(file) = source.file() else { return Ok(None) };
        let base = crate::cmd::file::fitted(&file.known.doc);
        kition_slide_pptx::export_over(doc, &base, file, &file.known.names, format).map(Some).map_err(|e| EngineError::Other(e.to_string()))
    }

    /// `doc`, made from the presentation of this file, as a new `.pptx`: the slides, layouts and
    /// pictures that are the same are the file's.
    pub fn new_from(&self, doc: &SlideFile) -> Result<Vec<u8>> {
        let source = self.0.borrow();
        let doc = crate::cmd::file::fitted(doc);
        let Some(file) = source.file() else { return crate::cmd::file::powerpoint(&doc, "pptx") };
        let base = crate::cmd::file::fitted(&file.known.doc);
        kition_slide_pptx::export_from(&doc, &base, file, &file.known.names, "pptx").map_err(|e| EngineError::Other(e.to_string()))
    }

    /// The bytes last written reached the file.
    pub fn saved(&mut self) {
        self.0.get_mut().saved();
    }
}
