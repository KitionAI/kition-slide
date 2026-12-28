//! What the opened file calls its parts and their relationships, so that a save calls them the
//! same ([`crate::export_over`]): a slide keeps the name of its part when a slide before it goes,
//! and a new part takes a name the file does not use. In memory only, no part of the document.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use kition_slide_model::{LayoutId, MasterId, MediaId, ShapeId, SlideFile, SlideId, TagList};

use crate::opc::{self, Rel};

/// The names of a file's parts by what of the presentation they hold.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The extension the file has by what it says it is.
    pub(crate) format: &'static str,
    pub(crate) presentation: Option<String>,
    pub(crate) masters: HashMap<MasterId, String>,
    pub(crate) layouts: HashMap<LayoutId, String>,
    pub(crate) slides: HashMap<SlideId, String>,
    pub(crate) media: HashMap<MediaId, String>,
    /// The part of the pixel a clip without a picture is written with (`read::shapes`), no media item.
    pub(crate) placeholder: Option<String>,
    /// A chart's part, by the normalised name of the part that shows it and the chart's object there.
    pub(crate) charts: HashMap<(String, ShapeId), String>,
    /// The parts that hold a tag list, by the normalised name of the part that has it: which of two
    /// that say the same is which says nothing.
    pub(crate) tags: HashMap<(String, TagList), Vec<String>>,
    /// The parts the reader mended, by their normalised names: a save that writes anything writes them
    /// as the presentation has them now.
    pub(crate) mended: BTreeSet<String>,
    /// Every part of the file, by its normalised name.
    pub(crate) parts: HashSet<String>,
    /// The relationships of each part, by its normalised name.
    pub(crate) rels: HashMap<String, Vec<Rel>>,
}

impl Names {
    /// The extension the file has by what it says it is (`pptx`, `potx`), whatever it is called.
    pub fn format(&self) -> &str {
        self.format
    }

    /// These names for `is`, the presentation `was` with other numbers for its masters, layouts and
    /// media, in the same order.
    #[must_use]
    pub fn numbered_as(mut self, was: &SlideFile, is: &SlideFile) -> Names {
        fn moved<K: std::hash::Hash + Eq + Copy>(names: &mut HashMap<K, String>, pairs: impl Iterator<Item = (K, K)>) {
            *names = pairs.filter_map(|(was, is)| Some((is, names.get(&was)?.clone()))).collect();
        }
        moved(&mut self.masters, was.masters.iter().zip(&is.masters).map(|(was, is)| (was.id, is.id)));
        let layouts =
            |p: &SlideFile| -> Vec<LayoutId> { p.masters.iter().flat_map(|master| master.layouts.iter().map(|layout| layout.id)).collect() };
        moved(&mut self.layouts, layouts(was).into_iter().zip(layouts(is)));
        moved(&mut self.media, was.media.iter().zip(&is.media).map(|(was, is)| (was.id, is.id)));
        self
    }

    /// Whether the file has a part of this name.
    pub(crate) fn has(&self, part: &str) -> bool {
        self.parts.contains(&opc::norm(part))
    }

    /// The relationships the file gives `part`.
    pub(crate) fn rels(&self, part: &str) -> &[Rel] {
        self.rels.get(&opc::norm(part)).map_or(&[], Vec::as_slice)
    }

    /// The part the file's `part` leads to by its one relationship `is` holds of.
    pub(crate) fn only(&self, part: &str, is: impl Fn(&Rel) -> bool) -> Option<&String> {
        let mut found = self.rels(part).iter().filter(|r| !r.external && is(r));
        let one = found.next()?;
        found.next().is_none().then_some(&one.target)
    }

    /// Takes what the parts of the file say of one another in place of what was known of them.
    pub(crate) fn of_file<'a>(mut self, parts: impl Iterator<Item = (&'a str, &'a Arc<Vec<u8>>)>) -> Names {
        self.parts.clear();
        self.rels.clear();
        for (name, bytes) in parts {
            self.parts.insert(opc::norm(name));
            let Some(owner) = opc::owner_of(name) else { continue };
            match crate::xml::parse(bytes) {
                Ok(doc) => {
                    self.rels.insert(opc::norm(&owner), opc::rels_of(&doc.root, &owner).items);
                }
                Err(why) => log::warn!("pptx: {name}: {why}"),
            }
        }
        self
    }
}
