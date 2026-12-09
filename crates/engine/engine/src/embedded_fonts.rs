//! The fonts a deck carries (`SlideFile::embedded_fonts`), added to the font database before its
//! text is laid out, so text set in an embedded family is drawn with it. They are the document's
//! own bytes, so this holds in a session a host owns every file of, where the machine's fonts are
//! never read (`kition_slide_fonts::no_system_fonts`).

use std::sync::{Arc, Mutex, Weak};

use kition_slide_model::SlideFile;

/// The font bytes already added, by their allocation: a deck's copies share their media, so each
/// font is parsed once however often the deck is edited.
static ADDED: Mutex<Vec<Weak<Vec<u8>>>> = Mutex::new(Vec::new());

/// Adds every font `doc` embeds to the process's font database (a face it has already is left as
/// it is). Cheap when there is nothing new.
pub fn register(doc: &SlideFile) {
    if doc.embedded_fonts.is_empty() {
        return;
    }
    for (_, media) in &doc.embedded_fonts {
        let Some(item) = doc.media(*media) else { continue };
        if item.data.is_empty() {
            continue;
        }
        {
            let mut added = ADDED.lock().unwrap_or_else(|e| e.into_inner());
            added.retain(|weak| weak.strong_count() > 0);
            if added.iter().any(|weak| weak.upgrade().is_some_and(|data| Arc::ptr_eq(&data, &item.data))) {
                continue;
            }
            added.push(Arc::downgrade(&item.data));
        }
        kition_slide_fonts::FontDb::global().add_font(item.data.as_ref().clone());
    }
}
