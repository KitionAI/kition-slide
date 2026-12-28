//! Package parts Kition does not model, written back as read (S6): custom XML data and its
//! properties, a revision log, a macro project, an add-in's part, a printer settings part, and
//! whatever else the package or the presentation names by a relationship this crate does not
//! write itself. Each keeps its name, content type, bytes and own relationships part, byte for
//! byte, and the relationship that named it (`kition_slide_model::KeptPart`).
//!
//! Not kept: what the writer makes afresh (the presentation and its masters, layouts, slides,
//! themes and properties, the document properties) and what would be wrong after a change (the
//! thumbnail, digital signatures).

use std::collections::HashSet;

use kition_slide_model::{KeptPart, SlideFile};

use crate::opc::{self, Package, PackageOut, RelsOut};
use crate::read::Imp;

/// The package relationships the writer makes itself, or leaves out on purpose.
const PACKAGE_MADE: &[&str] = &["officeDocument", "core-properties", "extended-properties", "custom-properties", "thumbnail"];
/// The presentation's relationships the writer makes itself.
const PRESENTATION_MADE: &[&str] =
    &["slideMaster", "slide", "notesMaster", "handoutMaster", "theme", "presProps", "viewProps", "commentAuthors", "authors", "font", "tags"];
/// At most this many parts are kept; a presentation with more is refused.
const MAX_KEPT: usize = 4096;

/// Whether `part` is one the writer makes afresh (so a kept part's relationship to it is not followed).
fn made(part: &str) -> bool {
    let part = opc::norm(part);
    [
        "ppt/slides/",
        "ppt/slidelayouts/",
        "ppt/slidemasters/",
        "ppt/notesslides/",
        "ppt/notesmasters/",
        "ppt/handoutmasters/",
        "ppt/theme/",
        "ppt/media/",
        "docprops/",
    ]
    .iter()
    .any(|dir| part.starts_with(dir))
        || part == "ppt/presentation.xml"
        || part.ends_with(".rels")
        || part == "[content_types].xml"
}

/// Whether `kept` is a part a slide's notes page names (`crate::notes_page`): it has the type of
/// that relationship, and nothing the parts written here are named `from`. It is written with the
/// page, under a name the writer gives it.
pub(crate) fn of_notes_page(kept: &KeptPart) -> bool {
    kept.from.is_empty() && !kept.rel_type.is_empty()
}

/// The parts of `pkg` to keep, named by the package's or the presentation's (`pres_path`)
/// relationships the writer does not make, and the parts their own relationships name in turn.
/// `skip` says which of them a reader models (the document id part, `crate::doc_id`).
pub(crate) fn read(pkg: &Package, pres_path: &str, imp: &mut Imp<'_>, skip: &dyn Fn(&str) -> bool) -> Vec<KeptPart> {
    let mut out: Vec<KeptPart> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut style_images = HashSet::new();
    let mut queue: Vec<(String, String, String)> = Vec::new();
    let is_signature = |ty: &str| ty.contains("digital-signature");
    for r in &pkg.rels("").items {
        if !r.external && !PACKAGE_MADE.contains(&r.kind.as_str()) && !is_signature(&r.ty) {
            queue.push((r.target.clone(), "package".into(), r.ty.clone()));
        }
    }
    for r in &pkg.rels(pres_path).items {
        if !r.external && !PRESENTATION_MADE.contains(&r.kind.as_str()) {
            if r.kind == "tableStyles" && !crate::tables::custom(pkg, &r.target) {
                continue;
            }
            queue.push((r.target.clone(), "presentation".into(), r.ty.clone()));
        }
    }
    let mut at = 0;
    while let Some((target, from, rel_type)) = queue.get(at).cloned() {
        at += 1;
        if out.len() >= MAX_KEPT {
            pkg.too_many("parts the kit does not edit", MAX_KEPT);
            break;
        }
        let key = opc::norm(&target);
        if (made(&target) && !style_images.contains(&key)) || skip(&target) || !seen.insert(key) || pkg.get(&target).is_none() {
            continue;
        }
        let Some(media) = imp.media_for(&target) else { continue };
        let name = pkg.original_name(&target).unwrap_or(&target).to_string();
        let content_type = pkg.content_type(&target).unwrap_or_default();
        let rels_name = opc::rels_path(&target);
        let rels = pkg.get(&rels_name).and_then(|b| std::str::from_utf8(b).ok()).map(str::to_owned);
        if rels.is_some() {
            for r in &pkg.rels(&target).items {
                if !r.external {
                    if rel_type.ends_with("/tableStyles") && r.kind == "image" && opc::norm(&r.target).starts_with("ppt/media/") {
                        style_images.insert(opc::norm(&r.target));
                    }
                    queue.push((r.target.clone(), String::new(), String::new()));
                }
            }
        }
        out.push(KeptPart { name, content_type, media, from, rel_type, rels });
    }
    out
}

pub(crate) fn table_styles(part: &KeptPart) -> bool {
    part.from == "presentation" && part.rel_type.ends_with("/tableStyles")
}

/// An image named by a kept part's own relationships, which keep the original path.
pub(crate) fn kept_image(part: &KeptPart) -> bool {
    part.from.is_empty() && part.rel_type.is_empty() && opc::norm(&part.name).starts_with("ppt/media/")
}

/// Writes those of `p`'s kept parts that `from` (the part `by`) names (`presentation`, else the package's and
/// those only another kept part names) into `pkg`, each under its own name with its own
/// relationships part, and the relationship that names it into `rels`. A part whose name the writer
/// used already is left out, and so are the parts of notes pages.
pub(crate) fn write(p: &SlideFile, pkg: &mut PackageOut, from: &str, by: &str, rels: &mut RelsOut) {
    for kept in p.kept_parts.iter().filter(|kept| !of_notes_page(kept) && (kept.from == "presentation") == (from == "presentation")) {
        if table_styles(kept) || kept_image(kept) {
            continue;
        }
        let name = kept.name.trim_start_matches('/');
        if name.is_empty() || made(name) || pkg.has_part(name) {
            log::warn!("pptx: kept part {name} is left out: the writer makes a part of that name");
            continue;
        }
        let Some(m) = p.media(kept.media) else { continue };
        let content_type = if kept.content_type.is_empty() { crate::mime_for(name).to_string() } else { kept.content_type.clone() };
        pkg.binary(name, &content_type, m.data.clone());
        if let Some(own) = &kept.rels {
            pkg.raw(&opc::rels_path(name), own.as_bytes().to_vec());
        }
        match kept.from.as_str() {
            "package" => {
                rels.add_new(&kept.rel_type, &opc::relative("", name), false);
            }
            "presentation" => {
                rels.add_new(&kept.rel_type, &opc::relative(by, name), false);
            }
            _ => {}
        }
    }
}
