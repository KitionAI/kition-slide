//! A slide's notes page as its file has it (`Slide::notes_page`): the page's own shapes,
//! background and placeholders, around the notes, which are the slide's own. The page of a slide
//! with notes is kept with no paragraph in its notes placeholder, and the slide's are written
//! there. A page that is as this crate builds one is not kept.
//!
//! What the page names is written in it in place of the relationship id: the relationship's type,
//! a space, and `part:` with the part's name (a picture, a chart: one of the presentation's kept
//! parts, see [`crate::kept_parts::of_notes_page`]), `slide:` with the slide's id, or `link:` with
//! an address outside the file.

use std::sync::OnceLock;

use kition_slide_model::text::{TextBody, TextBodyExt as _};
use kition_slide_model::{KeptPart, KeptRel, Slide, SlideFile};

use crate::opc::{self, Limits, NS_A, NS_A14, NS_MC, NS_R, Package};
use crate::read::{Imp, MAX_NOTES_PAGE, Part, kept_part, map_rel_refs, slide_ref};
use crate::write::{Exp, Out, dml};
use crate::xml::{El, Node, W, parse};

fn is(node: &Node, local: &str) -> bool {
    matches!(node, Node::El(e) if e.is(local))
}

/// An empty placeholder has one paragraph. Further empty paragraphs are line breaks.
pub fn has_notes(notes: &TextBody) -> bool {
    notes.paragraphs.len() > 1 || notes.shows_text()
}

/// Whether `sp` is the placeholder that holds the notes.
pub(crate) fn is_notes(sp: &El) -> bool {
    let ph = sp.path(&["nvSpPr", "nvPr", "ph"]);
    sp.is("sp") && sp.child("txBody").is_some() && ph.is_some_and(|ph| matches!(ph.attr("type"), Some("body") | None))
}

fn child_mut<'a>(el: &'a mut El, local: &str) -> Option<&'a mut El> {
    el.elements_mut().find(|e| e.is(local))
}

fn shapes_mut(page: &mut El) -> Option<&mut El> {
    child_mut(child_mut(page, "cSld")?, "spTree")
}

/// The page's notes placeholder.
fn notes_of(page: &mut El) -> Option<&mut El> {
    shapes_mut(page)?.elements_mut().find(|sp| is_notes(sp))
}

/// The page `file` to keep for a slide with `notes`, and in `parts` the parts it names; none when
/// the part holds no notes page. `read` is the page as the notes were read from it, its
/// alternatives (`mc:AlternateContent`) resolved.
pub(crate) fn keep(imp: &mut Imp, part: &Part, file: &El, read: &El, notes: &TextBody, parts: &mut Vec<KeptPart>) -> Option<String> {
    if !file.is("notes") {
        return None;
    }
    let mut page = file.clone();
    if has_notes(notes) {
        if notes_of(&mut page).is_none() {
            page = read.clone();
        }
        let holder = notes_of(&mut page)?;
        holder.children.retain(|c| !is(c, "Fallback"));
        child_mut(holder, "txBody")?.children.retain(|c| !is(c, "p"));
    }
    let named = name_targets(&mut page, &part.rels, &mut |rel| {
        Some(if rel.external {
            format!("link:{}", rel.target)
        } else if rel.kind == "slide" {
            slide_ref(*imp.slide_by_part.get(&opc::norm(&rel.target))?)
        } else {
            format!("part:{}", keep_part(imp, rel, parts)?)
        })
    });
    if named == Named::Lost {
        log::warn!("pptx: {} names a part the file does not hold; the page is not kept", part.name);
        return None;
    }
    let kept = (named == Named::All).then(|| part.keep(&page)).filter(|kept| kept.len() <= MAX_NOTES_PAGE);
    let Some(kept) = kept else {
        imp.pkg.too_many("bytes in a slide's notes page", MAX_NOTES_PAGE);
        return None;
    };
    (Some(kept.as_str()) != own_page()).then_some(kept)
}

/// What became of the relationship ids of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    All,
    /// One names nothing the file holds.
    Lost,
    /// Their targets alone are more than a page is kept with.
    TooLong,
}

/// Writes in `page` what each relationship id names, its type and `target` of it, in place of the
/// id. Many ids may name one long target: what they come to is counted before each is written.
fn name_targets(page: &mut El, rels: &opc::Rels, target: &mut dyn FnMut(&opc::Rel) -> Option<String>) -> Named {
    let mut room = MAX_NOTES_PAGE;
    let mut too_long = false;
    let named = map_rel_refs(page, &mut |id| {
        let rel = rels.get(id)?;
        // A slide is named by its number, whatever its part is called.
        let length = if rel.kind == "slide" && !rel.external { 0 } else { rel.target.len() };
        let Some(left) = room.checked_sub(rel.ty.len().saturating_add(length)) else {
            too_long = true;
            return None;
        };
        room = left;
        Some(format!("{} {}", rel.ty, target(rel)?))
    });
    match (named, too_long) {
        (true, _) => Named::All,
        (false, true) => Named::TooLong,
        (false, false) => Named::Lost,
    }
}

/// Adds the part `rel` names, and the parts that one names, to `parts`; its name there. A part
/// that is not in the file is none; one that names parts deeper than this refuses the file.
fn keep_part(imp: &mut Imp, rel: &opc::Rel, parts: &mut Vec<KeptPart>) -> Option<String> {
    let pkg = imp.pkg;
    if !pkg.has(&rel.target) {
        return None;
    }
    let Some((media, own)) = kept_part(imp, &rel.target) else {
        pkg.damaged(&format!("a notes page names the part {}, which cannot be kept", rel.target));
        return None;
    };
    let mut add = |target: &str, rel_type: &str, media, rels| {
        let name = pkg.original_name(target).unwrap_or(target).to_string();
        if !parts.iter().any(|p| p.name == name) {
            let content_type = pkg.content_type(target).unwrap_or_default();
            parts.push(KeptPart { name: name.clone(), content_type, media, from: String::new(), rel_type: rel_type.to_string(), rels });
        }
        name
    };
    for (r, kept) in pkg.rels(&rel.target).items.iter().zip(&own) {
        add(&r.target, &r.ty, kition_slide_model::style::rel_media(kept), None);
    }
    let rels = pkg.get(&opc::rels_path(&rel.target)).and_then(|b| std::str::from_utf8(b).ok()).map(str::to_owned);
    Some(add(&rel.target, &rel.ty, media, rels))
}

/// The page this crate builds for notes, as [`keep`] would keep it.
fn own_page() -> Option<&'static str> {
    static OWN: OnceLock<Option<String>> = OnceLock::new();
    let build = || {
        let mut p = SlideFile::default();
        std::sync::Arc::make_mut(p.slides.first_mut()?).notes = TextBody::plain("-");
        let pkg = Package::open_within(&crate::export(&p).ok()?, Limits::default()).ok()?;
        let name = "ppt/notesSlides/notesSlide1.xml";
        let mut doc = pkg.xml(name)?;
        let part = Part::new(&pkg, name, &doc);
        child_mut(notes_of(&mut doc.root)?, "txBody")?.children.retain(|c| !is(c, "p"));
        Some(part.keep(&doc.root))
    };
    OWN.get_or_init(build).as_deref()
}

/// The slide's kept page with its notes in it. `None` when it has none, or one the notes cannot be
/// put in; the page is then built for them.
pub(crate) fn write(x: &mut Exp, o: &mut Out, s: &Slide) -> Option<Vec<u8>> {
    let mut page = parse(s.notes_page.as_deref()?.as_bytes()).ok()?.root;
    // The page of a slide that had no notes, with nothing on it but placeholders, says nothing the
    // built one does not.
    let was_empty = notes_of(&mut page).is_none_or(|sp| sp.child("txBody").is_some_and(|tx| tx.child("p").is_some()));
    if has_notes(&s.notes) && was_empty && !holds_more(&page) {
        return None;
    }
    if has_notes(&s.notes) {
        child_mut(notes_of(&mut page)?, "txBody")?.children.retain(|c| !is(c, "p"));
    }
    let named = map_rel_refs(&mut page, &mut |named| {
        let (ty, target) = named.split_once(' ')?;
        match target.split_once(':')? {
            ("link", address) => Some(o.rels.add(ty, address, true)),
            ("slide", _) => x.slide_rel(o, target),
            ("part", name) => {
                let rel = kept_rel(x.p, ty, name)?;
                x.kept_rel(o, &rel)
            }
            _ => None,
        }
    });
    if !named {
        log::warn!("pptx: {} is built again: its page names a part or slide the presentation no longer holds", o.name);
        return None;
    }
    let root = page.attrs.clone();
    let mut filled = |math: bool| {
        let mut w = W::frag();
        for (i, p) in s.notes.paragraphs.iter().enumerate() {
            dml::paragraph(&mut w, x, o, p, math, i);
        }
        if w.s.is_empty() {
            w.empty0("a:p");
        }
        let mut paragraphs = parse(format!("<x>{}</x>", w.s).as_bytes()).ok()?.root.children;
        for p in &mut paragraphs {
            let Node::El(p) = p else { continue };
            for (prefix, ns) in [("xmlns:a", NS_A), ("xmlns:r", NS_R)] {
                if !root.iter().any(|(k, v)| k == prefix && v == ns) {
                    p.set_attr(prefix, ns);
                }
            }
        }
        Some(paragraphs)
    };
    let math = dml::has_math(&s.notes);
    let (plain, equations) = (filled(false)?, if math { Some(filled(true)?) } else { None });
    if let Some(sp) = notes_of(&mut page)
        && sp.child("txBody").is_some_and(|tx| tx.child("p").is_none())
    {
        let with = |paragraphs: Vec<Node>| {
            let mut sp = sp.clone();
            if let Some(tx) = child_mut(&mut sp, "txBody") {
                tx.children.extend(paragraphs);
            }
            sp
        };
        let own = with(plain);
        *sp = match equations {
            None => own,
            // Equations, and plain text for readers without them.
            Some(equations) => El {
                name: "mc:AlternateContent".into(),
                attrs: vec![("xmlns:mc".into(), NS_MC.into())],
                children: vec![
                    Node::El(El {
                        name: "mc:Choice".into(),
                        attrs: vec![("xmlns:a14".into(), NS_A14.into()), ("Requires".into(), "a14".into())],
                        children: vec![Node::El(with(equations))],
                    }),
                    Node::El(El { name: "mc:Fallback".into(), attrs: vec![], children: vec![Node::El(own)] }),
                ],
            },
        };
    }
    let mut w = W::new();
    w.raw(&page.to_xml());
    Some(w.finish())
}

/// Whether the page has a background or anything on it but placeholders.
fn holds_more(page: &El) -> bool {
    let placeholder = |e: &El| e.is("sp") && e.path(&["nvSpPr", "nvPr", "ph"]).is_some();
    let Some(csld) = page.child("cSld") else { return false };
    csld.child("bg").is_some()
        || csld.child("spTree").is_some_and(|tree| tree.elements().any(|e| !matches!(e.local(), "nvGrpSpPr" | "grpSpPr") && !placeholder(e)))
}

/// Whether `part` is one only a slide's notes page names, or a part of that one.
pub fn is_part(part: &KeptPart) -> bool {
    crate::kept_parts::of_notes_page(part)
}

/// The part a notes page or another of its parts names `name`.
fn kept<'a>(parts: &'a [KeptPart], name: &str) -> Option<&'a KeptPart> {
    parts.iter().find(|kept| crate::kept_parts::of_notes_page(kept) && kept.name == name)
}

/// The kept part a page names in place of a relationship's id.
fn part_named(named: &str) -> Option<&str> {
    named.split_once(' ')?.1.strip_prefix("part:")
}

/// Those of the kept parts `all` that the notes page `page` names, and those they name.
pub fn parts(all: &[KeptPart], page: &str) -> Vec<KeptPart> {
    let Ok(mut page) = parse(page.as_bytes()) else { return vec![] };
    let mut names = vec![];
    map_rel_refs(&mut page.root, &mut |named| {
        names.extend(part_named(named).map(String::from));
        Some(named.to_string())
    });
    let mut found: Vec<KeptPart> = vec![];
    let mut at = 0;
    while let Some(name) = names.get(at).cloned() {
        at += 1;
        if found.iter().any(|part| part.name == name) {
            continue;
        }
        let Some(part) = kept(all, &name) else { continue };
        if let Some(rels) = part.rels.as_deref().and_then(|rels| parse(rels.as_bytes()).ok()) {
            names.extend(opc::rels_of(&rels.root, &name).items.into_iter().filter(|r| !r.external).map(|r| r.target));
        }
        found.push(part.clone());
    }
    found
}

/// Puts `parts`, the kept parts the notes page `page` names in another presentation, into `p`,
/// which holds their media already; the page as it names them here. A presentation's parts are
/// known by their names: where `p` has another part of one of those names, all of these are kept
/// in a folder of their own.
pub fn bring(p: &mut SlideFile, page: &str, parts: &[KeptPart]) -> String {
    let bytes = |p: &SlideFile, part: &KeptPart| p.media(part.media).map(|m| (m.data.clone(), m.link.clone()));
    let free = |p: &SlideFile, part: &KeptPart| match p.kept_parts.iter().find(|here| here.name == part.name) {
        None => true,
        Some(here) => KeptPart { media: part.media, ..here.clone() } == *part && bytes(p, here) == bytes(p, part),
    };
    let mut folder = String::new();
    let mut placed = parts.to_vec();
    for n in 1..=p.kept_parts.len() + 1 {
        if placed.iter().all(|part| free(p, part)) {
            break;
        }
        folder = format!("copy{n}/");
        placed = parts.iter().map(|part| in_folder(&folder, part)).collect();
    }
    for part in placed {
        if !p.kept_parts.iter().any(|here| here.name == part.name) {
            p.kept_parts.push(part);
        }
    }
    let Some(mut doc) = (!folder.is_empty()).then(|| parse(page.as_bytes()).ok()).flatten() else { return page.to_string() };
    map_rel_refs(&mut doc.root, &mut |named| {
        Some(match (part_named(named), named.split_once(' ')) {
            (Some(name), Some((ty, _))) => format!("{ty} part:{folder}{name}"),
            _ => named.to_string(),
        })
    });
    doc.root.to_xml()
}

/// `part` in `folder`. A relative name of its relationships finds the part beside its own there;
/// one from the package's root is given the folder.
fn in_folder(folder: &str, part: &KeptPart) -> KeptPart {
    let rels = part.rels.as_deref().map(|rels| {
        let Ok(mut doc) = parse(rels.as_bytes()) else { return rels.to_string() };
        for rel in doc.root.elements_mut().filter(|rel| rel.attr("TargetMode").is_none_or(|mode| !mode.eq_ignore_ascii_case("external"))) {
            if let Some(target) = rel.attr("Target").and_then(|target| target.strip_prefix('/')).map(|target| format!("/{folder}{target}")) {
                rel.set_attr("Target", &target);
            }
        }
        doc.root.to_xml()
    });
    KeptPart { name: format!("{folder}{}", part.name), rels, ..part.clone() }
}

/// The relationship of type `ty` to the kept part `name`, with that part's own.
fn kept_rel(p: &SlideFile, ty: &str, name: &str) -> Option<KeptRel> {
    let find = |name: &str| kept(&p.kept_parts, name);
    let rel = |id: &str, ty: &str, kept: &KeptPart, rels| KeptRel { id: id.into(), rel_type: ty.into(), media: kept.media.key(), rels };
    let kept = find(name)?;
    let own = match &kept.rels {
        None => vec![],
        Some(rels) => {
            let doc = parse(rels.as_bytes()).ok()?;
            let own = opc::rels_of(&doc.root, name).items;
            own.iter().filter_map(|r| Some(rel(&r.id, &r.ty, find(&r.target)?, vec![]))).collect()
        }
    };
    Some(rel("", ty, kept, own))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// Each link was written out in full before the page was measured: a page of a few kilobytes
    /// came to gigabytes.
    #[test]
    fn a_page_of_many_links_to_one_long_address_stops_growing_at_the_limit() {
        let links = "<a:hlinkClick r:id=\"rId1\"/>".repeat(10_000);
        let whole = parse(format!("<p:notes>{links}</p:notes>").as_bytes()).unwrap().root;
        let page = |address: &str| {
            let rels = format!(
                "<Relationships><Relationship Id=\"rId1\" Type=\"urn:hyperlink\" Target=\"{address}\" TargetMode=\"External\"/></Relationships>"
            );
            let rels = opc::rels_of(&parse(rels.as_bytes()).unwrap().root, "ppt/notesSlides/notesSlide1.xml");
            let mut page = whole.clone();
            let named = name_targets(&mut page, &rels, &mut |rel| Some(format!("link:{}", rel.target)));
            (named, page.to_xml().len() - whole.to_xml().len())
        };
        assert_eq!(page("https://a.example").0, Named::All);
        let (named, grown) = page(&format!("https://a.example/{}", "x".repeat(100 << 10)));
        assert_eq!(named, Named::TooLong);
        assert!(grown <= MAX_NOTES_PAGE, "the page grew by {grown} bytes");
    }
}
