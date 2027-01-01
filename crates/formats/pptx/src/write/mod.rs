//! PPTX export: [`SlideFile`] → package.

mod chart;
pub(crate) mod dml;
pub(crate) mod shapes;
mod theme;
pub(crate) mod timing;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use kition_office_core::original::{self, File, Rules, Saved};
use kition_slide_geom::Xfrm;
use kition_slide_model::text::{Paragraph, TextBody};
use kition_slide_model::{
    Background, Comment, Layout, LayoutId, Master, MediaId, PhType, Placeholder, Shape, ShapeId, Slide, SlideFile, SlideId, defaults,
};

use crate::PptxError;
use crate::names::Names;
use crate::opc::{self, NS_A, NS_P, NS_P14, NS_R, PackageOut, RelsOut};
use crate::xml::{A, W};

const CT_PRES: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
/// The main part of a PowerPoint template (`.potx`).
const CT_TEMPLATE: &str = "application/vnd.openxmlformats-officedocument.presentationml.template.main+xml";
const CT_SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
const CT_LAYOUT: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
const CT_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml";
const CT_NOTES_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
const CT_HANDOUT_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.handoutMaster+xml";
const CT_NOTES: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
const CT_PRES_PROPS: &str = "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml";
const CT_VIEW_PROPS: &str = "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml";
const CT_TABLE_STYLES: &str = "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml";
const CT_CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.presentationml.comments+xml";
const CT_AUTHORS: &str = "application/vnd.openxmlformats-officedocument.presentationml.commentAuthors+xml";
const CT_CUSTOM: &str = "application/vnd.openxmlformats-officedocument.custom-properties+xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const CT_APP: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
const CT_TAGS: &str = "application/vnd.openxmlformats-officedocument.presentationml.tags+xml";

/// Export state.
pub struct Exp<'a> {
    pub p: &'a SlideFile,
    pub pkg: PackageOut,
    refused: Option<PptxError>,
    media_parts: HashMap<MediaId, String>,
    n_image: u32,
    n_media: u32,
    n_chart: u32,
    n_embed: u32,
    n_tags: u32,
    n_font: u32,
    n_diagram: u32,
    /// What the file the slides were read from calls its parts.
    names: &'a Names,
    /// What this package calls them.
    written: Names,
    /// The names given to parts, written yet or not.
    given: HashSet<String>,
    /// How many parts of the same tags in the same part are written.
    tags_written: HashMap<(String, kition_slide_model::TagList), usize>,
    /// Kept parts whose own relationships are written already.
    rels_written: HashSet<String>,
    pub slide_parts: HashMap<SlideId, String>,
    pub table_styles: Vec<String>,
    placeholder: Option<String>,
    /// The slide's font faces by (slot, typeface).
    faces: HashMap<(&'a str, &'a str), &'a kition_slide_model::FontFace>,
    /// Each slide's `p:sldId/@id`, in slide order (see [`slide_ids`]).
    sld_ids: Vec<u32>,
}

/// The `p:sldId` ids: the id the file gave a slide that could not keep it as its own
/// (`Slide::file_id`) when it is valid (256 up to 2^31 − 1) and no earlier slide's; else the
/// slide's own id when it is valid and not taken; else the next free id above all of them. A file
/// read numbers its slides by them again.
fn slide_ids(p: &SlideFile) -> Vec<u32> {
    const MAX: u32 = 2_147_483_647;
    let valid = |id: u32| (256..=MAX).contains(&id);
    let mut used = std::collections::HashSet::new();
    let mut ids: Vec<Option<u32>> = p.slides.iter().map(|s| s.file_id.filter(|&i| valid(i) && used.insert(i))).collect();
    for (id, s) in ids.iter_mut().zip(&p.slides) {
        if id.is_none() {
            *id = Some(s.id.0).filter(|&i| valid(i) && used.insert(i));
        }
    }
    let highest = p.slides.iter().flat_map(|s| [Some(s.id.0), s.file_id]).flatten().filter(|&i| valid(i)).max();
    let mut next = highest.map_or(256, |m| m.saturating_add(1));
    ids.into_iter()
        .map(|id| {
            id.unwrap_or_else(|| {
                while next > MAX || used.contains(&next) {
                    next = if next > MAX { 256 } else { next + 1 };
                }
                used.insert(next);
                next
            })
        })
        .collect()
}

/// A part being written: its name and relationships.
pub struct Out {
    pub name: String,
    pub rels: RelsOut,
    /// Whether it is a chart, whose parts are its own ([`Exp::chart_part`]).
    chart: bool,
}

fn ext_for(content_type: &str, name: &str, data: &[u8]) -> String {
    let by_ct = match content_type {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpeg",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "image/svg+xml" => "svg",
        "image/x-emf" | "image/emf" => "emf",
        "image/x-wmf" | "image/wmf" => "wmf",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "video/quicktime" => "mov",
        "video/x-ms-wmv" => "wmv",
        "video/x-msvideo" => "avi",
        "video/webm" => "webm",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "audio/x-ms-wma" => "wma",
        "audio/ogg" => "ogg",
        "audio/flac" => "flac",
        _ => "",
    };
    if !by_ct.is_empty() {
        return by_ct.to_string();
    }
    if data.starts_with(b"\x89PNG") {
        return "png".into();
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        return "jpeg".into();
    }
    if data.starts_with(b"GIF8") {
        return "gif".into();
    }
    let e = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()) { e } else { "bin".into() }
}

/// The part name for a media item named `name` in folder `dir`: its own name when that is a plain
/// file name with extension `ext` that no part has yet, so the file read again names the item as
/// it was; else `numbered(n)` for the next `n` of `counter` that no part has. `.jpg` is `.jpeg`.
fn part_name(free: impl Fn(&str) -> bool, dir: &str, name: &str, ext: &str, counter: &mut u32, numbered: impl Fn(u32) -> String) -> String {
    let plain = !name.is_empty()
        && name.len() <= 96
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !name.starts_with('.')
        && name
            .rsplit_once('.')
            .is_some_and(|(stem, e)| !stem.is_empty() && (e.eq_ignore_ascii_case(ext) || ext == "jpeg" && e.eq_ignore_ascii_case("jpg")));
    if plain {
        let own = format!("{dir}/{name}");
        if free(&own) {
            return own;
        }
    }
    loop {
        *counter += 1;
        let candidate = numbered(*counter);
        if free(&candidate) || *counter == u32::MAX {
            return candidate;
        }
    }
}

/// What a chart's style part and its colour style part are called, by their relationship's type.
fn chart_style(ty: &str) -> Option<&'static str> {
    if ty.ends_with("/chartStyle") {
        Some("style")
    } else if ty.ends_with("/chartColorStyle") {
        Some("colors")
    } else {
        None
    }
}

/// [`Exp::free`] where a counter of the same [`Exp`] is written meanwhile.
macro_rules! free {
    ($x:expr) => {
        |name: &str| !$x.pkg.has_part(name) && !$x.names.has(name) && !$x.given.contains(&opc::norm(name))
    };
}

impl<'a> Exp<'a> {
    /// The part `name` to write, whose relationships keep the ids the file gives them.
    fn out(&self, name: &str) -> Out {
        Out { name: name.to_string(), rels: RelsOut::of(name, self.names.rels(name)), chart: false }
    }
    /// Whether a new part may be called `name`: none written has that name, and none of the file's.
    fn free(&self, name: &str) -> bool {
        free!(self)(name)
    }
    /// The name of a part: `kept`, what the file calls it, else the first of `numbered` from `n` that
    /// is free.
    fn named(&mut self, kept: Option<&String>, n: usize, numbered: impl Fn(usize) -> String) -> String {
        let name = match kept.filter(|name| !self.given.contains(&opc::norm(name))) {
            Some(name) => name.clone(),
            None => (n..).map(numbered).find(|name| self.free(name)).unwrap_or_default(),
        };
        self.given.insert(opc::norm(&name));
        name
    }
    /// The name of the theme of the part `of`, else a new one from `n`.
    fn theme_name(&mut self, of: &str, n: usize) -> String {
        let names = self.names;
        self.named(names.only(of, |r| r.kind == "theme"), n, |n| format!("ppt/theme/theme{n}.xml"))
    }
    /// The name of the one part `of` leads to as its `kind`; `usual` where the file has none.
    fn sole(&mut self, of: &str, kind: &str, usual: &str) -> String {
        let names = self.names;
        let (stem, ext) = usual.rsplit_once('.').unwrap_or((usual, "xml"));
        self.named(names.only(of, |r| r.kind == kind), 0, |n| if n == 0 { usual.to_string() } else { format!("{stem}{n}.{ext}") })
    }
    /// The name the file has for the part of a media item.
    fn media_name(&self, id: MediaId) -> Option<String> {
        self.names.media.get(&id).filter(|name| !self.pkg.has_part(name)).cloned()
    }
    /// Notes the part of a media item.
    fn media_is(&mut self, id: MediaId, part: &str) {
        self.media_parts.insert(id, part.to_string());
        self.written.media.insert(id, part.to_string());
    }
    /// What a media item is called, with the size of its bytes, where its part has another name: a
    /// new part's name has no spaces and no letters but a to z, and no two parts have one name.
    pub fn own_name(&self, id: MediaId) -> Option<crate::picture_ext::Called<'a>> {
        let item = self.p.media(id)?;
        let part = self.media_parts.get(&id)?;
        (opc::file_of(part) != item.name && crate::picture_ext::is_name(&item.name)).then_some((item.name.as_str(), item.data.len()))
    }
    fn media_part(&mut self, id: MediaId) -> Option<String> {
        if let Some(p) = self.media_parts.get(&id) {
            return Some(p.clone());
        }
        let m = self.p.media(id)?;
        if m.data.is_empty() {
            // An image the file had no bytes for: a transparent pixel under the item's own name,
            // which reads back as an image with no bytes (`read::media_for`), so the deck read again
            // holds the item as it was and a reader shows nothing in its place.
            if m.link.is_some() || !m.content_type.starts_with("image/") {
                return None;
            }
            let ext = ext_for(&m.content_type, &m.name, &m.data);
            let name = self
                .media_name(id)
                .unwrap_or_else(|| part_name(free!(self), "ppt/media", &m.name, &ext, &mut self.n_image, |n| format!("ppt/media/image{n}.{ext}")));
            self.pkg.binary(&name, &m.content_type, crate::png::transparent_1x1());
            self.media_is(id, &name);
            return Some(name);
        }
        let ext = ext_for(&m.content_type, &m.name, &m.data);
        let ct = if m.content_type.is_empty() || !m.content_type.contains('/') {
            crate::mime_for(&format!("x.{ext}")).to_string()
        } else {
            m.content_type.clone()
        };
        let name = if let Some(name) = self.media_name(id) {
            name
        } else if ct.starts_with("image/") {
            part_name(free!(self), "ppt/media", &m.name, &ext, &mut self.n_image, |n| format!("ppt/media/image{n}.{ext}"))
        } else {
            part_name(free!(self), "ppt/media", &m.name, &ext, &mut self.n_media, |n| format!("ppt/media/media{n}.{ext}"))
        };
        self.pkg.binary(&name, &ct, m.data.clone());
        self.media_is(id, &name);
        Some(name)
    }
    /// A relationship from `o` to a media item (embedded part, or external link).
    pub fn media_rel(&mut self, o: &mut Out, id: MediaId, kind: &str) -> Option<String> {
        let m = self.p.media(id)?;
        if let Some(link) = m.link.clone().filter(|_| m.data.is_empty()) {
            return Some(o.rels.add(kind, &link, true));
        }
        let part = self.media_part(id)?;
        Some(o.rels.add(kind, &opc::relative(&o.name, &part), false))
    }
    pub fn media_rel_new(&mut self, o: &mut Out, id: MediaId, kind: &str) -> Option<String> {
        let m = self.p.media(id)?;
        if m.data.is_empty() {
            return None;
        }
        let part = self.media_part(id)?;
        Some(o.rels.add(kind, &opc::relative(&o.name, &part), false))
    }
    /// The face attributes of a typeface where the DrawingML element `element` (`latin`, `buFont`…)
    /// names it, if the slide knows them.
    pub fn font_face(&self, element: &str, typeface: &str) -> Option<&kition_slide_model::FontFace> {
        self.faces.get(&(kition_slide_model::FontFace::slot_of_element(element)?, typeface)).copied()
    }
    /// A tiny transparent PNG for pictures whose image is missing.
    pub fn placeholder_rel(&mut self, o: &mut Out) -> String {
        let part = match &self.placeholder {
            Some(p) => p.clone(),
            None => {
                let kept = self.names.placeholder.clone().filter(|name| !self.pkg.has_part(name));
                let name =
                    kept.unwrap_or_else(|| part_name(free!(self), "ppt/media", "", "png", &mut self.n_image, |n| format!("ppt/media/image{n}.png")));
                self.pkg.binary(&name, "image/png", crate::png::transparent_1x1());
                self.placeholder = Some(name.clone());
                self.written.placeholder = Some(name.clone());
                name
            }
        };
        o.rels.add("image", &opc::relative(&o.name, &part), false)
    }
    /// A relationship from kept XML to its part or external link. Pictures can share a part.
    pub fn kept_rel(&mut self, o: &mut Out, r: &kition_slide_model::KeptRel) -> Option<String> {
        let ty = r.rel_type.as_str();
        if !ty.starts_with("http") || ty.ends_with("/slide") || ty.ends_with("/slideLayout") {
            return None;
        }
        let m = self.p.media(kition_slide_model::style::rel_media(r))?;
        if m.data.is_empty() {
            let link = m.link.clone()?;
            return Some(o.rels.add(ty, &link, true));
        }
        // Images (an SVG original, an HD Photo layer) go to ppt/media.
        let image = ty.ends_with("/image") || ty.ends_with("/hdphoto");
        let part = if image {
            self.media_part(kition_slide_model::style::rel_media(r))?
        } else if o.chart {
            self.chart_part(&o.name, r)?
        } else {
            self.embedded_part(kition_slide_model::style::rel_media(r), ty)?
        };
        self.part_rels(&part, &r.rels);
        Some(o.rels.add(ty, &opc::relative(&o.name, &part), false))
    }
    /// The part of the slide kept XML names in place of a relationship ([`crate::read::slide_ref`]).
    pub fn kept_slide(&self, named: &str) -> Option<&String> {
        self.slide_parts.get(&SlideId(named.strip_prefix("slide:")?.parse().ok()?))
    }
    /// A relationship from `o` to that slide.
    pub fn slide_rel(&self, o: &mut Out, named: &str) -> Option<String> {
        let part = self.kept_slide(named)?;
        Some(o.rels.add("slide", &opc::relative(&o.name, part), false))
    }
    /// A kept part's own relationships (`KeptRel::rels`), by the ids its bytes use, written once.
    fn part_rels(&mut self, part: &str, rels: &[kition_slide_model::KeptRel]) {
        if rels.is_empty() || !self.rels_written.insert(part.to_string()) {
            return;
        }
        let mut out = RelsOut::default();
        for r in rels {
            let Some(m) = self.p.media(kition_slide_model::style::rel_media(r)) else { continue };
            if m.data.is_empty() {
                if let Some(link) = m.link.clone() {
                    out.items.push((r.id.clone(), r.rel_type.clone(), link, true));
                }
                continue;
            }
            let ty = r.rel_type.as_str();
            let target = if ty.ends_with("/image") || ty.ends_with("/hdphoto") {
                self.media_part(kition_slide_model::style::rel_media(r))
            } else {
                self.embedded_part(kition_slide_model::style::rel_media(r), ty)
            };
            if let Some(target) = target {
                out.items.push((r.id.clone(), r.rel_type.clone(), opc::relative(part, &target), false));
            }
        }
        self.pkg.rels(part, &out);
    }
    /// [`Self::kept_rel`] for a diagram data part, whose bytes name its drawing by the
    /// relationship id `old` of the slide it was read from: written naming it `new`, its id here.
    pub fn kept_diagram_data(&mut self, o: &mut Out, r: &kition_slide_model::KeptRel, old: &str, new: &str) -> Option<String> {
        let m = self.p.media(kition_slide_model::style::rel_media(r))?;
        let data = if old == new {
            m.data.clone()
        } else {
            let mut doc = crate::xml::parse(&m.data).ok()?;
            crate::stored::drawing_reference(&mut doc.root, new, 0);
            Arc::new(doc.root.to_xml().into_bytes())
        };
        let ct = if m.content_type.contains('/') {
            m.content_type.clone()
        } else {
            "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml".to_string()
        };
        let name = self
            .media_name(m.id)
            .unwrap_or_else(|| part_name(free!(self), "ppt/diagrams", &m.name, "xml", &mut self.n_diagram, |n| format!("ppt/diagrams/data{n}.xml")));
        self.pkg.binary(&name, &ct, data);
        self.written.media.entry(m.id).or_insert_with(|| name.clone());
        self.part_rels(&name, &r.rels);
        Some(o.rels.add(&r.rel_type, &opc::relative(&o.name, &name), false))
    }
    fn embedded_part(&mut self, id: MediaId, ty: &str) -> Option<String> {
        // Each editable object owns its parts, including a chart's workbook and styles.
        let kind = ty.rsplit('/').next().unwrap_or("");
        if kind.starts_with("diagram") || matches!(kind, "chartEx" | "chart" | "oleObject" | "package") || chart_style(ty).is_some() {
            let name = self.embed(id, ty, self.media_name(id))?;
            self.written.media.entry(id).or_insert_with(|| name.clone());
            return Some(name);
        }
        if let Some(p) = self.media_parts.get(&id) {
            return Some(p.clone());
        }
        let name = self.embed(id, ty, self.media_name(id))?;
        self.media_is(id, &name);
        Some(name)
    }
    /// The part `r` of the chart `chart` names, its workbook, style or colours, which it shares with no
    /// other: PowerPoint does not open a file in which two charts name one. The file's chart keeps the
    /// name its part has there; a copy's gets one no part has.
    fn chart_part(&mut self, chart: &str, r: &kition_slide_model::KeptRel) -> Option<String> {
        let names = self.names;
        let kept = names.only(chart, |known| known.ty == r.rel_type).filter(|name| !self.pkg.has_part(name)).cloned();
        self.embed(kition_slide_model::style::rel_media(r), &r.rel_type, kept)
    }
    /// Writes a media item as a part a relationship of the type `ty` names, called `kept`, else as its
    /// kind of part is.
    fn embed(&mut self, id: MediaId, ty: &str, kept: Option<String>) -> Option<String> {
        let m = self.p.media(id)?;
        let style = chart_style(ty);
        let ext = if style.is_some() { "xml".to_string() } else { ext_for(&m.content_type, &m.name, &m.data) };
        let ct = if m.content_type.contains('/') { m.content_type.clone() } else { crate::mime_for(&format!("x.{ext}")).to_string() };
        let name = if let Some(name) = kept {
            if ty.ends_with("/tags") || style.is_some() {
                self.pkg.xml_part(&name, &ct, m.data.clone());
            } else {
                self.pkg.binary(&name, &ct, m.data.clone());
            }
            name
        } else if ty.ends_with("/chartUserShapes") {
            let name = part_name(free!(self), "ppt/drawings", &m.name, "xml", &mut self.n_embed, |n| format!("ppt/drawings/drawing{n}.xml"));
            self.pkg.xml_part(&name, &ct, m.data.clone());
            name
        } else if ty.contains("/diagram") {
            // Diagram parts (data, layout, quickStyle, colors, drawing) in their usual parts.
            let stem: String = m.name.chars().take_while(|c| c.is_ascii_alphabetic()).take(32).collect();
            let stem = if stem.is_empty() { "diagram" } else { stem.as_str() };
            let name = part_name(free!(self), "ppt/diagrams", &m.name, &ext, &mut self.n_diagram, |n| format!("ppt/diagrams/{stem}{n}.{ext}"));
            self.pkg.binary(&name, &ct, m.data.clone());
            name
        } else if ty.ends_with("/font") {
            let name = part_name(free!(self), "ppt/fonts", &m.name, &ext, &mut self.n_font, |n| format!("ppt/fonts/font{n}.{ext}"));
            self.pkg.binary(&name, &ct, m.data.clone());
            name
        } else if ty.ends_with("/tags") {
            let name = self.tags_name();
            self.pkg.xml_part(&name, &ct, m.data.clone());
            name
        } else if let Some(stem) = style {
            let name = part_name(free!(self), "ppt/charts", &m.name, &ext, &mut self.n_embed, |n| format!("ppt/charts/{stem}{n}.xml"));
            self.pkg.xml_part(&name, &ct, m.data.clone());
            name
        } else {
            let stem: String = m
                .name
                .rsplit_once('.')
                .map_or(m.name.as_str(), |(s, _)| s)
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .take(64)
                .collect();
            // Numbered afresh (`Workbook1` is written as `Workbook<n>`, not `Workbook1<n>`).
            let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit());
            let stem = if stem.is_empty() { "object" } else { stem };
            let name = part_name(free!(self), "ppt/embeddings", &m.name, &ext, &mut self.n_embed, |n| format!("ppt/embeddings/{stem}{n}.{ext}"));
            self.pkg.binary(&name, &ct, m.data.clone());
            name
        };
        Some(name)
    }
    /// A name for a new tag list part.
    fn tags_name(&mut self) -> String {
        part_name(free!(self), "", "", "", &mut self.n_tags, |n| format!("ppt/tags/tag{n}.xml"))
    }
    /// A tag list part and a relationship from `o` to it.
    pub fn tags_rel(&mut self, o: &mut Out, tags: &kition_slide_model::TagList) -> String {
        let holds = (opc::norm(&o.name), tags.clone());
        let written = self.tags_written.entry(holds.clone()).or_default();
        let kept = self.names.tags.get(&holds).and_then(|names| names.get(*written)).filter(|name| !self.pkg.has_part(name));
        *written += 1;
        let name = kept.cloned().unwrap_or_else(|| self.tags_name());
        self.written.tags.entry(holds).or_default().push(name.clone());
        let mut w = W::new();
        root_open(&mut w, "p:tagLst", A::new());
        for (k, v) in tags {
            w.empty("p:tag", A::new().a("name", k).a("val", v));
        }
        w.close("p:tagLst");
        self.pkg.xml_part(&name, CT_TAGS, w.finish());
        o.rels.add_new("tags", &opc::relative(&o.name, &name), false)
    }
    /// The part of the chart the object `shape` of `o` shows, and a relationship from `o` to it.
    pub fn chart_rel(&mut self, o: &mut Out, shape: kition_slide_model::ShapeId, c: &kition_slide_model::Chart) -> String {
        let shown = (opc::norm(&o.name), shape);
        let kept = self.names.charts.get(&shown).filter(|name| !self.pkg.has_part(name));
        let name = kept.cloned().unwrap_or_else(|| part_name(free!(self), "", "", "", &mut self.n_chart, |n| format!("ppt/charts/chart{n}.xml")));
        self.written.charts.insert(shown, name.clone());
        let mut co = Out { chart: true, ..self.out(&name) };
        let mut xml = chart::chart_xml(c, self, &mut co);
        // A chart without a kept part is written from the model: the formatting the writer leaves
        // out (axis scales and formats, label positions, series' lines and markers) is patched in.
        if c.kept.xml.is_none()
            && let Ok(text) = std::str::from_utf8(&xml)
            && let Some(formatted) = kition_slide_model::chart::formatted_part(text, c)
        {
            xml = formatted.into_bytes();
        }
        // A chart without a workbook of its data (one made here, or whose data were edited) gets
        // one, so Edit Data in a presentation app opens them as cells.
        if let Ok(text) = std::str::from_utf8(&xml)
            && !kition_office_core::chart::codec::has_workbook(text)
            && let Ok(spec) = kition_office_core::chart::codec::read(text)
        {
            const PLACEHOLDER: &str = "rIdKitionData";
            if let Ok(bound) = kition_office_core::chart::codec::bind_workbook(text, PLACEHOLDER) {
                // Numbered as the other embedded parts are, so no name is taken twice.
                let book = part_name(free!(self), "", "", "", &mut self.n_embed, |n| format!("ppt/embeddings/Microsoft_Excel_Worksheet{n}.xlsx"));
                let rid = co.rels.add(kition_office_core::chart::workbook::PACKAGE_REL, &opc::relative(&name, &book), false);
                self.pkg.binary(&book, kition_office_core::chart::workbook::XLSX_CONTENT_TYPE, kition_office_core::chart::workbook::workbook(&spec));
                xml = bound.replace(&format!(r#"r:id="{PLACEHOLDER}""#), &format!(r#"r:id="{rid}""#)).into_bytes();
            }
        }
        // Its style and colour style parts, one of each per chart.
        for r in c.kept.rels.iter().filter(|r| chart_style(&r.rel_type).is_some()) {
            if self.p.media(kition_slide_model::style::rel_media(r)).is_none_or(|m| m.data.is_empty()) {
                continue;
            }
            let Some(part) = self.chart_part(&name, r) else { continue };
            co.rels.add(&r.rel_type, &opc::relative(&name, &part), false);
        }
        self.pkg.xml_part(&name, CT_CHART, crate::chart_ext::put(xml, c));
        self.pkg.rels(&name, &co.rels);
        o.rels.add_new("chart", &opc::relative(&o.name, &name), false)
    }
}

fn root_open(w: &mut W, tag: &str, extra: A) {
    let mut a = A::new().a("xmlns:a", NS_A).a("xmlns:r", NS_R).a("xmlns:p", NS_P);
    a.v.extend(extra.v);
    w.open(tag, a);
}

fn background(w: &mut W, x: &mut Exp, o: &mut Out, bg: &Background) {
    w.open0("p:bg");
    match bg {
        Background::Fill { fill } => {
            w.open0("p:bgPr");
            match fill {
                kition_slide_model::Fill::Background | kition_slide_model::Fill::Group => w.empty0("a:noFill"),
                f => dml::fill(w, x, o, f),
            }
            w.empty0("a:effectLst");
            w.close("p:bgPr");
        }
        Background::ThemeStyle { index, color } => {
            let idx = 1000 + (*index).clamp(1, 3);
            w.open("p:bgRef", A::new().a("idx", idx));
            dml::color(w, color);
            w.close("p:bgRef");
        }
    }
    w.close("p:bg");
}

/// `p:custDataLst` naming a tag list part for each of `tags`.
pub fn cust_data(w: &mut W, x: &mut Exp, o: &mut Out, tags: &[kition_slide_model::TagList]) {
    if tags.is_empty() {
        return;
    }
    w.open0("p:custDataLst");
    for t in tags {
        let rid = x.tags_rel(o, t);
        w.empty("p:tags", A::new().a("r:id", rid));
    }
    w.close("p:custDataLst");
}

fn csld(
    w: &mut W,
    x: &mut Exp,
    o: &mut Out,
    name: &str,
    bg: Option<&Background>,
    list: &[Shape],
    tags: &[kition_slide_model::TagList],
) -> shapes::IdMap {
    w.open("p:cSld", A::new().o("name", (!name.is_empty()).then_some(name)));
    if let Some(bg) = bg {
        background(w, x, o, bg);
    }
    w.open0("p:spTree");
    shapes::tree_header(w);
    let mut ids = shapes::IdMap::build(list);
    {
        let mut cx = shapes::Ctx { ids: &mut ids, written: Default::default() };
        shapes::shapes(w, x, o, &mut cx, list, 0);
    }
    w.close("p:spTree");
    cust_data(w, x, o, tags);
    w.close("p:cSld");
    ids
}

const CLR_KEYS: [(&str, &str); 12] = [
    ("bg1", "lt1"),
    ("tx1", "dk1"),
    ("bg2", "lt2"),
    ("tx2", "dk2"),
    ("accent1", "accent1"),
    ("accent2", "accent2"),
    ("accent3", "accent3"),
    ("accent4", "accent4"),
    ("accent5", "accent5"),
    ("accent6", "accent6"),
    ("hlink", "hlink"),
    ("folHlink", "folHlink"),
];

fn clr_map(w: &mut W, map: &kition_slide_model::ColorMap) {
    use kition_slide_color::SchemeSlot;
    let mut a = A::new();
    for (k, d) in CLR_KEYS {
        let v = kition_office_core::drawingml::scheme_slot_from_ooxml(k)
            .map(|from| map.map(from))
            .filter(|to| SchemeSlot::SCHEME.contains(to))
            .map_or(d, kition_office_core::drawingml::scheme_slot_ooxml);
        a = a.a(k, v);
    }
    w.empty("p:clrMap", a);
}

/// A slide's or layout's `p:clrMapOvr`: its own colour mapping, else its master's.
fn clr_map_ovr(w: &mut W, raw_ext: Option<&str>) {
    let own = kition_slide_model::theme::color_map_override(raw_ext)
        .and_then(|_| crate::xml::parse(raw_ext?.as_bytes()).ok())
        .map(|first| first.root.to_xml());
    w.open0("p:clrMapOvr");
    match own {
        Some(own) => w.raw(&own),
        None => w.empty0("a:masterClrMapping"),
    }
    w.close("p:clrMapOvr");
}

fn ext_list(w: &mut W, raw: Option<&str>) {
    let Some(raw) = raw.filter(|r| !r.trim().is_empty()) else { return };
    // Only keep well-formed extension elements.
    let Ok(d) = crate::xml::parse(format!("<x>{raw}</x>").as_bytes()) else { return };
    let exts: Vec<String> = d.root.elements().filter(|e| e.is("ext") && e.has_attr("uri")).map(|e| e.to_xml()).collect();
    if exts.is_empty() {
        return;
    }
    w.open0("p:extLst");
    for e in exts {
        w.raw(&e);
    }
    w.close("p:extLst");
}

/// Strip an `<p:extLst>` wrapper (masters/layouts keep the whole element).
fn ext_children(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let d = crate::xml::parse(raw.as_bytes()).ok()?;
    if d.root.is("extLst") {
        let ns = d.ns_decls();
        return Some(d.root.elements().map(|e| crate::read::keep_xml(e, &ns)).collect());
    }
    Some(raw.to_string())
}

fn notes_master_shapes(size: kition_slide_geom::Size) -> Vec<Shape> {
    let (w, h) = (size.width, size.height);
    let mk = |id: u32, name: &str, kind: PhType, idx: u32, x: f64, y: f64, ww: f64, hh: f64| Shape {
        id: ShapeId(id),
        name: name.into(),
        xfrm: Some(Xfrm::new(x, y, ww, hh)),
        ph: Some(Placeholder { kind, idx, size: (kind != PhType::SlideImage).then(|| "quarter".to_string()), ..Default::default() }),
        text: (kind != PhType::SlideImage).then(TextBody::default),
        ..Default::default()
    };
    let mut img = mk(4, "Slide Image Placeholder 3", PhType::SlideImage, 2, w * 0.125, h * 0.125, w * 0.75, h * 0.375);
    img.fill = Some(kition_slide_model::Fill::None);
    img.line = Some(kition_slide_model::Line::solid(kition_slide_model::Color::from(kition_slide_color::Rgba::BLACK), 1.0));
    let mut body = mk(5, "Notes Placeholder 4", PhType::Body, 3, w * 0.1, h * 0.53, w * 0.8, h * 0.36);
    if let Some(t) = body.text.as_mut() {
        t.paragraphs = vec![Paragraph::plain("Click to edit Master text styles")];
    }
    vec![
        mk(2, "Header Placeholder 1", PhType::Header, 0, 0.0, 0.0, w * 0.43, h * 0.05),
        mk(3, "Date Placeholder 2", PhType::Date, 1, w * 0.57, 0.0, w * 0.43, h * 0.05),
        img,
        body,
        mk(6, "Footer Placeholder 5", PhType::Footer, 4, 0.0, h * 0.95, w * 0.43, h * 0.05),
        mk(7, "Slide Number Placeholder 6", PhType::SlideNum, 5, w * 0.57, h * 0.95, w * 0.43, h * 0.05),
    ]
}

fn notes_style() -> kition_slide_model::text::ListStyle {
    let mut ls = kition_slide_model::text::ListStyle::default();
    for i in 0..9u8 {
        ls.set(
            i,
            kition_slide_model::text::LevelStyle {
                para: kition_slide_model::text::ParaProps {
                    margin_left: Some(36.0 * i as f64),
                    align: Some(kition_slide_model::text::Align::Left),
                    ..Default::default()
                },
                run: kition_slide_model::text::RunProps {
                    font_size: Some(12.0),
                    font_family: Some("+mn-lt".into()),
                    fill: Some(kition_slide_model::Fill::solid(kition_slide_model::Color::theme(kition_slide_color::SchemeSlot::Text1))),
                    ..Default::default()
                },
            },
        );
    }
    ls
}

fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b.iter().take(4).all(|c| c.is_ascii_digit())
        && b.get(4) == Some(&b'-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "-:.+TZ".contains(c))
}

/// A copy of the slide file with every slide pointing at a layout that exists.
fn sanitized(p: &SlideFile) -> std::borrow::Cow<'_, SlideFile> {
    let mut need = p.masters.is_empty() || p.masters.iter().any(|m| m.layouts.is_empty());
    need |= p.slides.iter().any(|s| p.layout(s.layout).is_none());
    if !need {
        return std::borrow::Cow::Borrowed(p);
    }
    let mut q = p.clone();
    if q.masters.is_empty() {
        let (m, next) = defaults::build_master(q.slide_size, Default::default(), q.next_id.max(1));
        q.next_id = next;
        q.masters.push(Arc::new(m));
    }
    for m in q.masters.iter_mut() {
        if m.layouts.is_empty() {
            let id = LayoutId(q.next_id.saturating_add(1));
            q.next_id = id.0;
            Arc::make_mut(m).layouts.push(Layout {
                id,
                name: "Blank".into(),
                kind: kition_slide_model::LayoutType::Blank,
                show_master_shapes: true,
                ..Default::default()
            });
        }
    }
    let first = q.masters.first().and_then(|m| m.layouts.first()).map(|l| l.id).unwrap_or_default();
    let ok: Vec<LayoutId> = q.masters.iter().flat_map(|m| m.layouts.iter().map(|l| l.id)).collect();
    for s in q.slides.iter_mut() {
        if !ok.contains(&s.layout) {
            Arc::make_mut(s).layout = first;
        }
    }
    std::borrow::Cow::Owned(q)
}

pub fn export(p: &SlideFile) -> Result<Vec<u8>, PptxError> {
    export_package(p, CT_PRES, &Names::default())?.0.finish()
}

/// The presentation as a PowerPoint template (`.potx`): the same package with the template's main
/// part.
pub fn export_template(p: &SlideFile) -> Result<Vec<u8>, PptxError> {
    export_package(p, CT_TEMPLATE, &Names::default())?.0.finish()
}

/// How much of the file a save unpacks: as the reader does.
const UNPACKED: original::Limits = original::Limits { total: opc::MAX_TOTAL, parts: opc::MAX_ENTRIES };
/// What is wrong once a slide changed: the picture of the first one. (Signatures always are.)
const NEVER: &[&str] = &["thumbnail"];

/// How the file and the kit's writing go together. `own`: the parts that must be the kit's.
fn rules(own: &BTreeSet<String>) -> Rules<'_> {
    Rules { never: NEVER, own, grammar: crate::grammar::of }
}

/// The content type of the presentation part of a file with the extension `format`.
fn main_type(format: &str) -> &'static str {
    if format.eq_ignore_ascii_case("potx") { CT_TEMPLATE } else { CT_PRES }
}

/// The presentation as a file, over the file it was read from: what nobody changed is as the file
/// has it. `base` is the presentation as that file reads and `names` what the file calls its parts;
/// the answer has the names of the new file's.
pub fn export_over<K>(p: &SlideFile, base: &SlideFile, file: &File<K>, names: &Names, format: &str) -> Result<(Vec<u8>, Names), PptxError> {
    let (base, _) = export_package(base, main_type(&file.format), names)?;
    let (now, mut called) = export_package(p, main_type(format), names)?;
    called.format = if format.eq_ignore_ascii_case("potx") { "potx" } else { "pptx" };
    let (base, now) = (base.into_parts(), now.into_parts());
    // The reader's mending is no change.
    let mended = if file.format == format && base.alike(&now) { &BTreeSet::new() } else { &names.mended };
    match original::save(file, format, &base, &now, UNPACKED, &rules(mended)) {
        Saved::Same => Ok((file.bytes.to_vec(), names.clone())),
        Saved::Parts(parts) => {
            let bytes = pack(&parts)?;
            Ok((bytes, called.of_file(parts.names().filter_map(|name| Some((name, parts.get(name)?))))))
        }
    }
}

/// A new presentation `p` made from the file that reads as `base`: its slides, layouts and pictures
/// are the file's where they are the same, and what tells of the file itself (its properties, who
/// commented in it) is `p`'s alone.
pub fn export_from<K>(p: &SlideFile, base: &SlideFile, file: &File<K>, names: &Names, format: &str) -> Result<Vec<u8>, PptxError> {
    let (base, _) = export_package(base, main_type(&file.format), names)?;
    let (now, _) = export_package(p, main_type(format), names)?;
    let now = now.into_parts();
    let own = names.rels("").iter().filter(|r| !r.external).map(|r| opc::norm(&r.target)).chain(names.mended.iter().cloned()).collect();
    match original::Parts::unpack_like(&file.bytes, UNPACKED, &now) {
        Ok(theirs) => pack(&original::over(&theirs, &base.into_parts(), &now, &rules(&own))),
        Err(_) => pack(&now),
    }
}

fn pack(parts: &original::Parts) -> Result<Vec<u8>, PptxError> {
    opc::check_output(parts.names().filter_map(|name| parts.get(name).map(|data| data.len())), opc::MAX_TOTAL)?;
    let file = parts.pack().map_err(|e| PptxError::Write(e.to_string()))?;
    if opc::large_xml(parts.names().filter_map(|name| parts.get(name)).map(|data| &data[..]), opc::MAX_XML_PART) {
        opc::check_opens(&file, opc::Limits::default())?;
    }
    Ok(file)
}

/// The package of `p` with the presentation part's content type `main`, its parts called as `names`
/// says, and what it calls them.
fn export_package(p: &SlideFile, main: &str, names: &Names) -> Result<(PackageOut, Names), PptxError> {
    let p = sanitized(p);
    let p: &SlideFile = &p;
    let mut x = Exp {
        p,
        pkg: PackageOut::default(),
        refused: None,
        media_parts: HashMap::new(),
        n_image: 0,
        n_media: 0,
        n_chart: 0,
        n_embed: 0,
        n_tags: 0,
        n_font: 0,
        n_diagram: 0,
        names,
        written: Names::default(),
        given: HashSet::new(),
        tags_written: HashMap::new(),
        rels_written: HashSet::new(),
        slide_parts: HashMap::new(),
        table_styles: vec![],
        placeholder: None,
        faces: p.font_faces.iter().map(|f| ((f.slot.as_str(), f.typeface.as_str()), f)).collect(),
        sld_ids: slide_ids(p),
    };
    // Reserve the names in the table styles' relationships before numbering slide pictures.
    for part in p.kept_parts.iter().filter(|part| crate::kept_parts::kept_image(part)) {
        let Some(media) = p.media(part.media).filter(|m| !m.data.is_empty()) else {
            return Err(PptxError::Write(format!("the table style picture {} is missing", part.name)));
        };
        x.pkg.binary(&part.name, &media.content_type, media.data.clone());
        x.media_is(media.id, &part.name);
    }
    let mut slide_names = vec![];
    for (i, s) in p.slides.iter().enumerate() {
        let name = x.named(names.slides.get(&s.id), i + 1, |n| format!("ppt/slides/slide{n}.xml"));
        x.slide_parts.insert(s.id, name.clone());
        slide_names.push(name);
    }
    let pres_name = x.named(names.presentation.as_ref(), 0, |n| match n {
        0 => "ppt/presentation.xml".to_string(),
        n => format!("ppt/presentation{n}.xml"),
    });
    let mut pres = x.out(&pres_name);

    // Masters, themes and layouts.
    let mut master_rids = vec![];
    let mut layout_parts: HashMap<LayoutId, String> = HashMap::new();
    let mut n_layout = 0;
    let mut first_theme = None;
    let mut big_id: u64 = 2_147_483_648;
    for (mi, m) in p.masters.iter().enumerate() {
        let mname = x.named(names.masters.get(&m.id), mi + 1, |n| format!("ppt/slideMasters/slideMaster{n}.xml"));
        x.written.masters.insert(m.id, mname.clone());
        let tname = x.theme_name(&mname, mi + 1);
        first_theme.get_or_insert_with(|| tname.clone());
        let mut mo = x.out(&mname);
        let mut lrids = vec![];
        for l in &m.layouts {
            n_layout += 1;
            let lname = x.named(names.layouts.get(&l.id), n_layout, |n| format!("ppt/slideLayouts/slideLayout{n}.xml"));
            x.written.layouts.insert(l.id, lname.clone());
            layout_parts.insert(l.id, lname.clone());
            let rid = mo.rels.add("slideLayout", &opc::relative(&mname, &lname), false);
            lrids.push(rid);
            let mut lo = x.out(&lname);
            lo.rels.add("slideMaster", &opc::relative(&lname, &mname), false);
            let xml = layout_xml(&mut x, &mut lo, l);
            x.pkg.xml_part(&lname, CT_LAYOUT, xml);
            x.pkg.rels(&lname, &lo.rels);
        }
        mo.rels.add("theme", &opc::relative(&mname, &tname), false);
        let mut to = x.out(&tname);
        let txml = theme::theme_xml(&mut x, &mut to, &m.theme);
        x.pkg.xml_part(&tname, CT_THEME, txml);
        x.pkg.rels(&tname, &to.rels);
        let master_id = big_id;
        big_id += 1;
        let mut layout_ids = vec![];
        for rid in lrids {
            layout_ids.push((big_id, rid));
            big_id += 1;
        }
        let xml = master_xml(&mut x, &mut mo, m, &layout_ids);
        x.pkg.xml_part(&mname, CT_MASTER, xml);
        x.pkg.rels(&mname, &mo.rels);
        master_rids.push((master_id, pres.rels.add("slideMaster", &opc::relative(&pres_name, &mname), false)));
    }

    // Notes master when any slide has notes, or the file had one: its own shapes, background,
    // colour map and notes text style, else the defaults.
    let has_notes = p.notes_master.is_some() || p.slides.iter().any(|s| crate::notes_page::has_notes(&s.notes) || s.notes_page.is_some());
    let kept = names.only(&pres_name, |r| r.kind == "notesMaster");
    let notes_master = x.named(kept, 1, |n| format!("ppt/notesMasters/notesMaster{n}.xml"));
    let notes_master = notes_master.as_str();
    let mut notes_master_rid = None;
    if has_notes {
        let tname = x.theme_name(notes_master, p.masters.len() + 1);
        let mut no = x.out(notes_master);
        no.rels.add("theme", &opc::relative(notes_master, &tname), false);
        let theme = p.notes_master.as_ref().map(|m| m.theme.clone()).or_else(|| p.masters.first().map(|m| m.theme.clone())).unwrap_or_default();
        let mut to = x.out(&tname);
        let txml = theme::theme_xml(&mut x, &mut to, &theme);
        x.pkg.xml_part(&tname, CT_THEME, txml);
        x.pkg.rels(&tname, &to.rels);
        let mut w = W::new();
        root_open(&mut w, "p:notesMaster", A::new());
        let own = p.notes_master.as_deref();
        let bg = own
            .and_then(|m| m.background.clone())
            .unwrap_or(Background::ThemeStyle { index: 1, color: kition_slide_model::Color::theme(kition_slide_color::SchemeSlot::Background1) });
        let shapes = own.map(|m| m.shapes.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| notes_master_shapes(p.notes_size));
        csld(&mut w, &mut x, &mut no, "", Some(&bg), &shapes, &[]);
        clr_map(&mut w, &own.map(|m| m.color_map).unwrap_or_default());
        if let Some(hf) = own.and_then(|m| m.hf.as_deref()) {
            w.raw(hf);
        }
        let style = own.map(|m| m.body_style.clone()).filter(|s| !s.is_empty()).unwrap_or_else(notes_style);
        dml::list_style(&mut w, &mut x, &mut no, "p:notesStyle", &style);
        w.close("p:notesMaster");
        x.pkg.xml_part(notes_master, CT_NOTES_MASTER, w.finish());
        x.pkg.rels(notes_master, &no.rels);
        notes_master_rid = Some(pres.rels.add("notesMaster", &opc::relative(&pres_name, notes_master), false));
    }

    // The file's handout master: its theme, background, shapes, colour map and switches.
    let mut handout_master_rid = None;
    if let Some(m) = p.handout_master.as_deref() {
        let kept = names.only(&pres_name, |r| r.kind == "handoutMaster");
        let name = x.named(kept, 1, |n| format!("ppt/handoutMasters/handoutMaster{n}.xml"));
        let name = name.as_str();
        let tname = x.theme_name(name, p.masters.len() + 1 + usize::from(has_notes));
        let mut ho = x.out(name);
        ho.rels.add("theme", &opc::relative(name, &tname), false);
        let mut to = x.out(&tname);
        let txml = theme::theme_xml(&mut x, &mut to, &m.theme);
        x.pkg.xml_part(&tname, CT_THEME, txml);
        x.pkg.rels(&tname, &to.rels);
        let mut w = W::new();
        root_open(&mut w, "p:handoutMaster", A::new());
        let bg = m
            .background
            .clone()
            .unwrap_or(Background::ThemeStyle { index: 1, color: kition_slide_model::Color::theme(kition_slide_color::SchemeSlot::Background1) });
        csld(&mut w, &mut x, &mut ho, "", Some(&bg), &m.shapes, &[]);
        clr_map(&mut w, &m.color_map);
        if let Some(hf) = m.hf.as_deref() {
            w.raw(hf);
        }
        w.close("p:handoutMaster");
        x.pkg.xml_part(name, CT_HANDOUT_MASTER, w.finish());
        x.pkg.rels(name, &ho.rels);
        handout_master_rid = Some(pres.rels.add("handoutMaster", &opc::relative(&pres_name, name), false));
    }

    // Comment authors. A slide any of whose comments came from a modern comment part, or whose
    // threads are resolved or anchored to shapes (which the legacy form cannot say), writes
    // modern comment parts.
    let mut authors = LegacyAuthors::default();
    let modern = p.slides.iter().any(|s| {
        s.comments.iter().any(|c| c.shape.is_some() || c.range.is_some() || c.resolved || c.is_modern() || c.replies.iter().any(Comment::is_modern))
    });
    let mut modern_authors = ModernAuthors::default();
    let mut n_comments = 0;

    // Slides.
    let mut slide_rids = vec![];
    for (i, (s, sname)) in p.slides.iter().zip(&slide_names).enumerate() {
        let mut so = x.out(sname);
        if let Some(lp) = layout_parts.get(&s.layout) {
            so.rels.add("slideLayout", &opc::relative(sname, lp), false);
        }
        // The notes page: the file's own, with the slide's notes in it, else built for them.
        if s.notes.paragraphs.len() > crate::MAX_PARAGRAPHS {
            return Err(PptxError::TooLarge(format!("more than {} paragraphs in the notes of slide {}", crate::MAX_PARAGRAPHS, i + 1)));
        }
        if crate::notes_page::has_notes(&s.notes) || s.notes_page.is_some() {
            let kept = names.only(sname, |r| r.kind == "notesSlide");
            let nname = x.named(kept, i + 1, |n| format!("ppt/notesSlides/notesSlide{n}.xml"));
            so.rels.add("notesSlide", &opc::relative(sname, &nname), false);
            let mut no = x.out(&nname);
            no.rels.add("notesMaster", &opc::relative(&nname, notes_master), false);
            no.rels.add("slide", &opc::relative(&nname, sname), false);
            let xml = match crate::notes_page::write(&mut x, &mut no, s) {
                Some(xml) => xml,
                None => notes_xml(&mut x, &mut no, &s.notes),
            };
            x.pkg.xml_part(&nname, CT_NOTES, xml);
            x.pkg.rels(&nname, &no.rels);
        }
        // The slide's comment part: its relationship first, so a modern part's is named in the
        // slide's `p188:commentRel`; the part after the slide, whose shape ids its anchors name.
        comments_fit(&s.comments, modern, i + 1)?;
        let comment_part = (!s.comments.is_empty()).then(|| {
            n_comments += 1;
            if modern {
                let kept = names.only(sname, |r| r.ty == RT_MODERN_COMMENTS);
                let hash = fnv(&[sname]) as u32;
                let id = x.sld_ids[i];
                let cname = x.named(kept, 0, |n| format!("ppt/comments/modernComment_{id:X}_{:08X}.xml", hash.wrapping_add(n as u32)));
                let rid = so.rels.add(RT_MODERN_COMMENTS, &opc::relative(sname, &cname), false);
                (cname, Some(rid))
            } else {
                let kept = names.only(sname, |r| r.kind == "comments" && r.ty != RT_MODERN_COMMENTS);
                let cname = x.named(kept, n_comments, |n| format!("ppt/comments/comment{n}.xml"));
                so.rels.add("comments", &opc::relative(sname, &cname), false);
                (cname, None)
            }
        });
        let (xml, ids) = slide_xml(&mut x, &mut so, s, comment_part.as_ref().and_then(|(_, rid)| rid.as_deref()));
        if let Some((cname, rid)) = comment_part {
            if rid.is_some() {
                let xml = modern_comments_xml(s, &ids, x.sld_ids[i] as usize, i, &mut modern_authors);
                let state = modern_authors.state();
                x.pkg.xml_part(&cname, CT_MODERN_COMMENTS, crate::comments_ext::write(xml, &s.comments, &state)?);
            } else {
                let xml = comments_xml(&s.comments, &mut authors);
                let state = authors.state();
                x.pkg.xml_part(&cname, CT_COMMENTS, crate::comments_ext::write(xml, &s.comments, &state)?);
            }
        }
        x.pkg.xml_part(sname, CT_SLIDE, xml);
        x.pkg.rels(sname, &so.rels);
        slide_rids.push(pres.rels.add("slide", &opc::relative(&pres_name, sname), false));
    }
    if !authors.list.is_empty() {
        let name = x.sole(&pres_name, "commentAuthors", "ppt/commentAuthors.xml");
        let mut w = W::new();
        root_open(&mut w, "p:cmAuthorLst", A::new());
        for (i, (n, ini, last)) in authors.list.iter().enumerate() {
            w.empty("p:cmAuthor", A::new().a("id", i).a("name", n).a("initials", ini).a("lastIdx", last).a("clrIdx", i % 8));
        }
        w.close("p:cmAuthorLst");
        x.pkg.xml_part(&name, CT_AUTHORS, w.finish());
        pres.rels.add("commentAuthors", &opc::relative(&pres_name, &name), false);
    }
    if !modern_authors.list.is_empty() {
        let mut w = W::new();
        w.open("p188:authorLst", A::new().a("xmlns:a", NS_A).a("xmlns:r", NS_R).a("xmlns:p188", NS_P188));
        for a in &modern_authors.list {
            w.empty(
                "p188:author",
                A::new().a("id", &a.guid).a("name", &a.name).a("initials", &a.initials).a("userId", &a.user_id).a("providerId", &a.provider_id),
            );
        }
        w.close("p188:authorLst");
        let name = x.sole(&pres_name, "authors", "ppt/authors.xml");
        x.pkg.xml_part(&name, CT_MODERN_AUTHORS, w.finish());
        pres.rels.add(RT_MODERN_AUTHORS, &opc::relative(&pres_name, &name), false);
    }

    // SlideFile-level parts.
    if let Some(theme) = first_theme {
        pres.rels.add("theme", &opc::relative(&pres_name, &theme), false);
    }
    for (kind, name, content_type, xml) in
        [("presProps", "ppt/presProps.xml", CT_PRES_PROPS, pres_props_xml(p)), ("viewProps", "ppt/viewProps.xml", CT_VIEW_PROPS, view_props_xml(p))]
    {
        let name = x.sole(&pres_name, kind, name);
        pres.rels.add(kind, &opc::relative(&pres_name, &name), false);
        x.pkg.xml_part(&name, content_type, xml);
    }
    let kept = p.kept_parts.iter().find(|part| crate::kept_parts::table_styles(part));
    let name = x.sole(&pres_name, "tableStyles", kept.map_or("ppt/tableStyles.xml", |part| &part.name));
    let styles = if let Some(part) = kept {
        let Some(media) = p.media(part.media).filter(|m| !m.data.is_empty()) else {
            return Err(PptxError::Write(format!("the table styles in {name} are missing")));
        };
        if let Some(rels) = &part.rels {
            x.pkg.raw(&opc::rels_path(&name), rels.as_bytes().to_vec());
        }
        crate::tables::with_custom(&media.data, &x.table_styles)?
    } else {
        crate::tables::table_styles_xml(&x.table_styles)
    };
    pres.rels.add("tableStyles", &opc::relative(&pres_name, &name), false);
    x.pkg.xml_part(&name, CT_TABLE_STYLES, styles);
    let pxml = presentation_xml(&mut x, &mut pres, &master_rids, notes_master_rid.as_deref(), handout_master_rid.as_deref(), &slide_rids);
    x.pkg.xml_part(&pres_name, main, pxml);
    crate::kept_parts::write(p, &mut x.pkg, "presentation", &pres_name, &mut pres.rels);
    x.pkg.rels(&pres_name, &pres.rels);

    // Document properties and package relationships.
    x.pkg.xml_part("docProps/core.xml", CT_CORE, core_xml(p));
    x.pkg.xml_part("docProps/app.xml", CT_APP, app_xml(p));
    let mut root = RelsOut::default();
    root.add("officeDocument", &opc::relative("", &pres_name), false);
    root.add(opc::RT_CORE, "docProps/core.xml", false);
    root.add("extended-properties", "docProps/app.xml", false);
    if let Some(custom) = crate::custom_props::write(&p.props.custom, p.custom_props.as_deref()) {
        x.pkg.xml_part("docProps/custom.xml", CT_CUSTOM, custom.into_bytes());
        root.add("custom-properties", "docProps/custom.xml", false);
    }
    crate::kept_parts::write(p, &mut x.pkg, "package", "", &mut root);
    x.pkg.rels("", &root);
    if let Some(why) = x.refused {
        return Err(why);
    }
    let slides = std::mem::take(&mut x.slide_parts);
    Ok((x.pkg, Names { presentation: Some(pres_name), slides, ..x.written }))
}

fn layout_xml(x: &mut Exp, o: &mut Out, l: &Layout) -> Vec<u8> {
    let mut w = W::new();
    root_open(
        &mut w,
        "p:sldLayout",
        A::new()
            .o("showMasterSp", (!l.show_master_shapes).then_some("0"))
            .a("type", l.kind.xml())
            .t("preserve", l.preserve)
            .t("userDrawn", l.user_drawn),
    );
    csld(&mut w, x, o, &l.name, l.background.as_ref(), &l.shapes, &l.tags);
    clr_map_ovr(&mut w, l.raw_ext.as_deref());
    if let Some(hf) = &l.hf {
        w.raw(hf);
    }
    let mut extensions = W::frag();
    crate::layout_id::write(&mut extensions, &l.identity);
    if let Some(raw) = ext_children(l.raw_ext.as_deref()) {
        extensions.raw(&raw);
    }
    ext_list(&mut w, Some(&extensions.s));
    w.close("p:sldLayout");
    w.finish()
}

fn master_xml(x: &mut Exp, o: &mut Out, m: &Master, layouts: &[(u64, String)]) -> Vec<u8> {
    let mut w = W::new();
    root_open(&mut w, "p:sldMaster", A::new().t("preserve", m.preserve));
    csld(&mut w, x, o, &m.name, m.background.as_ref(), &m.shapes, &m.tags);
    clr_map(&mut w, &m.color_map);
    w.open0("p:sldLayoutIdLst");
    for (id, rid) in layouts {
        w.empty("p:sldLayoutId", A::new().a("id", id).a("r:id", rid));
    }
    w.close("p:sldLayoutIdLst");
    if let Some(hf) = &m.hf {
        w.raw(hf);
    }
    w.open0("p:txStyles");
    let (dt, db, dother) = defaults::master_styles();
    let pick = |s: &kition_slide_model::text::ListStyle, d: kition_slide_model::text::ListStyle| if s.is_empty() { d } else { s.clone() };
    dml::list_style(&mut w, x, o, "p:titleStyle", &pick(&m.title_style, dt));
    dml::list_style(&mut w, x, o, "p:bodyStyle", &pick(&m.body_style, db));
    dml::list_style(&mut w, x, o, "p:otherStyle", &pick(&m.other_style, dother));
    w.close("p:txStyles");
    ext_list(&mut w, ext_children(m.raw_ext.as_deref()).as_deref());
    w.close("p:sldMaster");
    w.finish()
}

/// A slide's XML, and the shape ids it was written with. `comment_rel` names the slide's modern
/// comment part (`p188:commentRel` in the slide's extensions).
fn slide_xml(x: &mut Exp, o: &mut Out, s: &Slide, comment_rel: Option<&str>) -> (Vec<u8>, shapes::IdMap) {
    let mut w = W::new();
    root_open(&mut w, "p:sld", A::new().o("showMasterSp", (!s.show_master_shapes).then_some("0")).o("show", s.hidden.then_some("0")));
    let ids = csld(&mut w, x, o, &s.name, s.background.as_ref(), &s.shapes, &s.tags);
    clr_map_ovr(&mut w, s.raw_ext.as_deref());
    if let Some(t) = &s.transition {
        timing::transition(&mut w, x, o, t);
    }
    let mut sounds = std::collections::HashMap::new();
    for id in s.animations.iter().filter_map(|a| a.sound) {
        if !sounds.contains_key(&id)
            && let Some(rel) = x.media_rel(o, id, "audio")
        {
            sounds.insert(id, rel);
        }
    }
    // The timing tree the slide was read with, as far as its animations and how its clips play are
    // unchanged; the rest is built.
    timing::timing(&mut w, &s.animations, &s.shapes, &ids, &sounds, s.timing.as_ref());
    let mut extensions = W::frag();
    crate::diagram_ids::write(&mut extensions, &s.shapes);
    if let Some(raw) = &s.raw_ext {
        extensions.raw(raw);
    }
    if let Some(rid) = comment_rel {
        extensions.open("p:ext", A::new().a("uri", crate::read::EXT_COMMENT_REL));
        extensions.empty("p188:commentRel", A::new().a("xmlns:p188", NS_P188).a("r:id", rid));
        extensions.close("p:ext");
    }
    ext_list(&mut w, Some(&extensions.s));
    w.close("p:sld");
    (w.finish(), ids)
}

fn notes_xml(x: &mut Exp, o: &mut Out, notes: &TextBody) -> Vec<u8> {
    let mut w = W::new();
    root_open(&mut w, "p:notes", A::new());
    let img = Shape {
        id: ShapeId(2),
        name: "Slide Image Placeholder 1".into(),
        ph: Some(Placeholder { kind: PhType::SlideImage, ..Default::default() }),
        ..Default::default()
    };
    // The notes' paragraphs and list style; the placeholder's frame is the notes master's.
    let tb = kition_slide_model::TextBody { paragraphs: notes.paragraphs.clone(), list_style: notes.list_style.clone(), ..Default::default() };
    let body = Shape {
        id: ShapeId(3),
        name: "Notes Placeholder 2".into(),
        ph: Some(Placeholder { kind: PhType::Body, idx: 1, ..Default::default() }),
        text: Some(tb),
        ..Default::default()
    };
    csld(&mut w, x, o, "", None, &[img, body], &[]);
    w.open0("p:clrMapOvr");
    w.empty0("a:masterClrMapping");
    w.close("p:clrMapOvr");
    w.close("p:notes");
    w.finish()
}

const CT_MODERN_COMMENTS: &str = "application/vnd.ms-powerpoint.comments+xml";
const CT_MODERN_AUTHORS: &str = "application/vnd.ms-powerpoint.authors+xml";
const RT_MODERN_COMMENTS: &str = "http://schemas.microsoft.com/office/2018/10/relationships/comments";
const RT_MODERN_AUTHORS: &str = "http://schemas.microsoft.com/office/2018/10/relationships/authors";
const NS_P188: &str = "http://schemas.microsoft.com/office/powerpoint/2018/8/main";
const NS_P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
const NS_PC: &str = "http://schemas.microsoft.com/office/powerpoint/2013/main/command";
const NS_AC: &str = "http://schemas.microsoft.com/office/drawing/2013/main/command";
/// The `p:ext` URI of a legacy comment's threading (`p15:threadingInfo`).
const EXT_THREADING: &str = "{C676402C-5697-4E1C-873F-D02D1690AC5C}";

/// The people a comment or reply mentions, as Kition's own extension in its extension list
/// (`p:ext` with [`crate::comments_ext::MENTIONS_URI`]): `k:mention` per person with their display
/// name and the UTF-16 range of the text "@" + name, and no user id (KitCommon CM-C13). The standard
/// part says only the text, which holds "@Name" either way; a reader that does not know the
/// extension skips it.
fn mentions_ext(w: &mut W, c: &Comment) {
    let mentions = kition_slide_model::fitting_mentions(&c.text, &c.mentions);
    if mentions.is_empty() {
        return;
    }
    let uri = crate::comments_ext::MENTIONS_URI;
    w.open("p:ext", A::new().a("uri", uri));
    w.open("k:mentions", A::new().a("xmlns:k", uri));
    for m in &mentions {
        w.empty("k:mention", A::new().a("name", &m.name).a("start", m.start).a("length", m.length));
    }
    w.close("k:mentions");
    w.close("p:ext");
}

/// FNV-1a over `parts` (with a separator), for names and ids derived from content.
fn fnv(parts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.bytes().chain(std::iter::once(0xff)) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

/// A `{GUID}` derived from `parts` (stable, so a saved file names the same comment the same way).
fn guid_of(parts: &[&str]) -> String {
    let a = fnv(parts);
    let b = fnv(&[&format!("{a:016x}"), "guid"]);
    let hex = format!("{a:016X}{b:016X}");
    let at = |from: usize, to: usize| hex.get(from..to).unwrap_or("0");
    format!("{{{}-{}-{}-{}-{}}}", at(0, 8), at(8, 12), at(12, 16), at(16, 20), at(20, 32))
}

fn comment_author(c: &Comment) -> String {
    if c.author.is_empty() { "Author".to_string() } else { c.author.clone() }
}

fn comment_initials(c: &Comment, author: &str) -> String {
    if c.initials.is_empty() { author.chars().filter(|c| c.is_alphabetic()).take(2).collect() } else { c.initials.clone() }
}

/// The legacy comment authors (`p:cmAuthor`): name, initials and last `idx`, in order of id,
/// with their ids by name.
#[derive(Default)]
struct LegacyAuthors {
    list: Vec<(String, String, u32)>,
    by_name: HashMap<String, usize>,
}

impl LegacyAuthors {
    /// The authors as the comment part's native state names them.
    fn state(&self) -> HashMap<String, [String; 4]> {
        self.list
            .iter()
            .enumerate()
            .map(|(i, (name, initials, _))| (i.to_string(), [name.clone(), initials.clone(), String::new(), String::new()]))
            .collect()
    }
}

/// Refuses the comments of slide `number` (from 1) that are more than a file is read with: written, the
/// file could not be opened again, and without some of them they would be lost.
fn comments_fit(list: &[Comment], modern: bool, number: usize) -> Result<(), PptxError> {
    use crate::read::{MAX_COMMENTS, MAX_REPLIES};
    // A legacy part lists the replies among the comments.
    let listed = if modern { list.len() } else { list.iter().map(|c| 1 + c.replies.len()).sum() };
    let more = |most: usize, what: &str| Err(PptxError::TooLarge(format!("slide {number} has more than {most} {what}, which a .pptx does not hold")));
    if listed > MAX_COMMENTS {
        return more(MAX_COMMENTS, "comments");
    }
    if modern && list.iter().any(|c| c.replies.len() > MAX_REPLIES) {
        return more(MAX_REPLIES, "replies to a comment");
    }
    Ok(())
}

fn comments_xml(list: &[Comment], authors: &mut LegacyAuthors) -> Vec<u8> {
    let mut w = W::new();
    root_open(&mut w, "p:cmLst", A::new());
    // Each comment, and the author index and idx of the comment its thread opened with (replies).
    let mut first: Option<(usize, u32)> = None;
    let mut flat: Vec<(&Comment, bool)> = vec![];
    for c in list {
        flat.push((c, false));
        for r in &c.replies {
            flat.push((r, true));
        }
    }
    for (c, reply) in flat {
        let author = comment_author(c);
        let ai = match authors.by_name.get(&author) {
            Some(i) => *i,
            None => {
                authors.list.push((author.clone(), comment_initials(c, &author), 0));
                authors.by_name.insert(author.clone(), authors.list.len() - 1);
                authors.list.len() - 1
            }
        };
        let idx = match authors.list.get_mut(ai) {
            Some(a) => {
                a.2 += 1;
                a.2
            }
            None => 1,
        };
        if !reply {
            first = Some((ai, idx));
        }
        let dt = if valid_date(&c.date) { c.date.clone() } else { "2024-01-01T00:00:00.000".into() };
        w.open("p:cm", A::new().a("authorId", ai).a("dt", dt).a("idx", idx));
        let pos = |v: f64| if v.is_finite() { (v * 8.0).round().clamp(0.0, 1.0e9) as i64 } else { 0 };
        w.empty("p:pos", A::new().a("x", pos(c.x)).a("y", pos(c.y)));
        w.elt("p:text", &c.text);
        let kept_ext = c.kept.as_ref().and_then(|k| k.ext_xml.as_deref());
        let parent = if reply { first } else { None };
        if parent.is_some() || kept_ext.is_some() || !c.mentions.is_empty() {
            w.open0("p:extLst");
            if let Some((pa, pi)) = parent {
                w.open("p:ext", A::new().a("uri", EXT_THREADING));
                let tz = c.kept.as_ref().and_then(|k| k.tz);
                w.open("p15:threadingInfo", A::new().a("xmlns:p15", NS_P15).o("timeZoneBias", tz));
                w.empty("p15:parentCm", A::new().a("authorId", pa).a("idx", pi));
                w.close("p15:threadingInfo");
                w.close("p:ext");
            }
            if let Some(ext) = kept_ext {
                w.raw(ext);
            }
            mentions_ext(&mut w, c);
            w.close("p:extLst");
        }
        w.close("p:cm");
    }
    w.close("p:cmLst");
    w.finish()
}

/// A modern comment author (`p188:author`): as read (its GUID, user id and identity provider
/// kept), or one per name.
struct ModernAuthor {
    guid: String,
    name: String,
    initials: String,
    user_id: String,
    provider_id: String,
}

#[derive(Default)]
struct ModernAuthors {
    list: Vec<ModernAuthor>,
    guids: HashSet<String>,
}

impl ModernAuthors {
    /// The authors as the comment part's native state names them.
    fn state(&self) -> HashMap<String, [String; 4]> {
        self.list.iter().map(|a| (a.guid.clone(), [a.name.clone(), a.initials.clone(), a.user_id.clone(), a.provider_id.clone()])).collect()
    }
}

/// The modern author of `c`, added once: an author read from a modern part keeps its GUID, user
/// id and identity provider; any other is the name's, with no identity provider (`None`) and
/// the name as its user id. Kition's principal id is not written (KitCommon CM-C13).
fn modern_author(c: &Comment, authors: &mut ModernAuthors) -> String {
    let kept = c.kept.as_deref().filter(|k| !k.author_guid.is_empty());
    let name = comment_author(c);
    let guid = kept.map(|k| k.author_guid.clone()).unwrap_or_else(|| guid_of(&["author", &name]));
    if authors.guids.insert(guid.clone()) {
        let (user_id, provider_id) = match kept {
            Some(k) => (k.user_id.clone(), k.provider_id.clone()),
            None => (name.clone(), "None".to_owned()),
        };
        authors.list.push(ModernAuthor { guid: guid.clone(), initials: comment_initials(c, &name), name, user_id, provider_id });
    }
    guid
}

/// What a kept anchor's markers say of the slide and shape as written now: the slide's id, the
/// shape's creation id (when it has one, [MS-ODRAWXML] 2.29.3.17) and the context of its text
/// (`ac:context`'s `len` and `hash`, 2.29.3.22).
struct Now<'a> {
    sld_id: usize,
    creation: Option<&'a str>,
    context: Option<(usize, u32)>,
}

/// A kept modern anchor with its markers naming the slide and shape as written now (`now`): a
/// text anchor's context is the one its shape's text gives, never the one read.
fn modern_anchor(kept: &str, now: &Now) -> Option<String> {
    let mut doc = crate::xml::parse(kept.as_bytes()).ok()?;
    fn rec(e: &mut crate::xml::El, now: &Now, depth: usize) {
        if depth > 16 {
            return;
        }
        match e.local() {
            "sldMk" => e.set_attr("sldId", &now.sld_id.to_string()),
            "spMk" => {
                if let Some(creation) = now.creation {
                    e.set_attr("creationId", creation);
                }
            }
            "context" => {
                if let Some((len, hash)) = now.context {
                    e.set_attr("len", &len.to_string());
                    e.set_attr("hash", &hash.to_string());
                }
            }
            _ => {}
        }
        for c in e.elements_mut() {
            rec(c, now, depth + 1);
        }
    }
    rec(&mut doc.root, now, 0);
    Some(doc.root.to_xml())
}

/// The `len` and `hash` of the `ac:context` of a shape whose text is `text` (paragraphs joined
/// by `\n`, a line break `\u{b}`): [MS-ODRAWXML] 2.29.3.22 counts the text in UTF-16 units with a
/// paragraph mark (`\r`) after each paragraph, and 1.3.9.1 hashes those units (`h * 33 + unit`).
fn text_context(text: &str) -> (usize, u32) {
    let units = text.split('\n').flat_map(|paragraph| paragraph.encode_utf16().chain([u16::from(b'\r')]));
    units.fold((0, 0u32), |(len, hash), unit| (len + 1, hash.wrapping_mul(33).wrapping_add(u32::from(unit))))
}

fn modern_body_xml(w: &mut W, c: &Comment) {
    if let Some(k) = c.kept.as_deref()
        && let (Some(xml), Some(text)) = (&k.body_xml, &k.body_text)
        && *text == c.text
    {
        w.raw(xml);
        return;
    }
    w.open0("p188:txBody");
    w.empty0("a:bodyPr");
    w.empty0("a:lstStyle");
    for line in c.text.split('\n') {
        w.open0("a:p");
        if !line.is_empty() {
            w.open0("a:r");
            w.elt("a:t", line);
            w.close("a:r");
        }
        w.close("a:p");
    }
    w.close("p188:txBody");
}

/// A modern comment's or reply's own extensions (`p:ext`, as read from either form), in its
/// `p188:extLst`.
fn modern_ext_list(w: &mut W, c: &Comment) {
    let ext = c.kept.as_deref().and_then(|k| k.ext_xml.as_deref()).filter(|x| !x.is_empty());
    if ext.is_none() && c.mentions.is_empty() {
        return;
    }
    w.open0("p188:extLst");
    if let Some(ext) = ext {
        w.raw(ext);
    }
    mentions_ext(w, c);
    w.close("p188:extLst");
}

fn modern_attrs(c: &Comment, author: String, parts: &[&str]) -> A {
    let kept = c.kept.as_deref();
    let guid = kept.map(|k| k.guid.clone()).filter(|g| !g.is_empty()).unwrap_or_else(|| guid_of(parts));
    let created = if valid_date(&c.date) { c.date.clone() } else { "2024-01-01T00:00:00.000".into() };
    // A resolved thread is `resolved`; an open one keeps a status read from the file (`closed`)
    // until Kition resolves or reopens it (which forgets the read status).
    let status = match kept.map(|k| k.status.as_str()).filter(|s| !s.is_empty()) {
        _ if c.resolved => Some("resolved".to_string()),
        Some(status) => Some(status.to_string()),
        None => None,
    };
    A::new().a("id", guid).a("authorId", author).a("created", created).o("status", status)
}

/// What a kept modern anchor says: its kind (`sldMkLst`, `deMkLst`, `txMkLst`), the shape id
/// its `ac:spMk` names, and its slide's creation id (`pc:sldMk/@cId`).
struct KeptAnchor {
    xml: String,
    kind: String,
    shape: Option<u32>,
    cid: Option<String>,
    /// A text anchor's `cp` and `len`.
    text: Option<(usize, usize)>,
}

fn kept_anchor(c: &Comment) -> Option<KeptAnchor> {
    let xml = c.kept.as_deref()?.anchor_xml.as_deref()?;
    let doc = crate::xml::parse(xml.as_bytes()).ok()?;
    Some(KeptAnchor {
        kind: doc.root.local().to_owned(),
        shape: doc.root.find("spMk").and_then(|m| m.u32("id")),
        cid: doc.root.find("sldMk").and_then(|m| m.attr("cId")).map(str::to_owned),
        text: crate::comments_ext::text_mark(xml),
        xml: xml.to_owned(),
    })
}

/// A modern comment's anchor ([MS-PPTX]): on text (`ac:txMkLst`, `cp` and `len` in UTF-16 units
/// of the shape's text) or on its shape (`ac:deMkLst`), naming the shape by the id it is written
/// with and its creation id, when the slide holds the shape; else on its slide (`pc:sldMkLst`).
/// An anchor read from the file that still says the same is written as read (a text anchor only
/// while its shape's text is the one it was read on), its context computed from that text.
fn modern_anchor_xml(w: &mut W, c: &Comment, slide: &Slide, ids: &shapes::IdMap, sld_id: usize) {
    let kept = kept_anchor(c);
    let cid = kept.as_ref().and_then(|k| k.cid.clone()).unwrap_or_else(|| "0".to_owned());
    let shape = c.shape.and_then(|id| Some((ids.get(id)?, kition_slide_model::find_shape(&slide.shapes, id)?)));
    let text = shape.and_then(|(_, sh)| sh.text.as_ref()).map(kition_slide_model::comment_text);
    let mark = c.range.zip(text.as_deref()).filter(|(r, t)| r.start < r.end && r.end <= t.chars().count()).map(|(r, t)| {
        let cp = crate::comments_ext::units_before(t, r.start);
        (cp, crate::comments_ext::units_before(t, r.end) - cp)
    });
    let digest = text.as_deref().map(crate::comments_ext::text_digest);
    let same = kept.as_ref().filter(|k| match (shape, mark) {
        (Some((written, _)), Some(mark)) => {
            k.kind == "txMkLst"
                && k.shape == Some(written)
                && k.text == Some(mark)
                && c.kept.as_deref().and_then(|kept| kept.anchor_digest.as_ref()) == digest.as_ref()
        }
        (Some((written, _)), None) => k.kind == "deMkLst" && k.shape == Some(written),
        (None, _) => k.kind == "sldMkLst",
    });
    let creation = shape.and_then(|(_, sh)| kition_slide_model::identity::guid(&sh.identity));
    let now = Now { sld_id, creation: creation.as_deref(), context: text.as_deref().map(text_context) };
    if let Some(anchor) = same.and_then(|k| modern_anchor(&k.xml, &now)) {
        w.raw(&anchor);
        return;
    }
    match shape {
        Some((written, _)) => {
            let list = if mark.is_some() { "ac:txMkLst" } else { "ac:deMkLst" };
            w.open(list, A::new().a("xmlns:ac", NS_AC));
            w.empty("pc:docMk", A::new().a("xmlns:pc", NS_PC));
            w.empty("pc:sldMk", A::new().a("xmlns:pc", NS_PC).a("cId", &cid).a("sldId", sld_id));
            w.empty("ac:spMk", A::new().a("id", written).o("creationId", creation));
            if let Some((cp, len)) = mark {
                w.empty("ac:txMk", A::new().a("cp", cp).a("len", len));
            }
            w.close(list);
        }
        None => {
            w.open("pc:sldMkLst", A::new().a("xmlns:pc", NS_PC));
            w.empty0("pc:docMk");
            w.empty("pc:sldMk", A::new().a("cId", &cid).a("sldId", sld_id));
            w.close("pc:sldMkLst");
        }
    }
}

fn modern_comments_xml(s: &Slide, ids: &shapes::IdMap, sld_id: usize, slide: usize, authors: &mut ModernAuthors) -> Vec<u8> {
    let mut w = W::new();
    w.open("p188:cmLst", A::new().a("xmlns:a", NS_A).a("xmlns:r", NS_R).a("xmlns:p", NS_P).a("xmlns:p188", NS_P188));
    let slide_key = slide.to_string();
    for (i, c) in s.comments.iter().enumerate() {
        let author = modern_author(c, authors);
        let key = i.to_string();
        w.open("p188:cm", modern_attrs(c, author, &["cm", &slide_key, &key, &c.date, &c.author, &c.text]));
        modern_anchor_xml(&mut w, c, s, ids, sld_id);
        let emu = |v: f64| if v.is_finite() { (v * 12_700.0).round().clamp(0.0, 1.0e12) as i64 } else { 0 };
        w.empty("p188:pos", A::new().a("x", emu(c.x)).a("y", emu(c.y)));
        if !c.replies.is_empty() {
            w.open0("p188:replyLst");
            for (j, r) in c.replies.iter().enumerate() {
                let author = modern_author(r, authors);
                let reply = j.to_string();
                w.open("p188:reply", modern_attrs(r, author, &["reply", &slide_key, &key, &reply, &r.date, &r.author, &r.text]));
                modern_body_xml(&mut w, r);
                modern_ext_list(&mut w, r);
                w.close("p188:reply");
            }
            w.close("p188:replyLst");
        }
        modern_body_xml(&mut w, c);
        modern_ext_list(&mut w, c);
        w.close("p188:cm");
    }
    w.close("p188:cmLst");
    w.finish()
}

/// Sections with every slide in exactly one section, in slide order.
fn section_slides(p: &SlideFile) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = p.sections.iter().map(|s| (s.name.clone(), vec![])).collect();
    if out.is_empty() {
        return out;
    }
    let mut cur = 0usize;
    for (i, s) in p.slides.iter().enumerate() {
        if let Some(k) = p.sections.iter().position(|sec| sec.slides.contains(&s.id))
            && k >= cur
        {
            cur = k;
        }
        if let Some(sec) = out.get_mut(cur) {
            sec.1.push(i);
        }
    }
    out
}

/// The relationship from the presentation to an embedded font part.
const RT_FONT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/font";
const CT_FONT: &str = "application/x-fontdata";

/// `p:embeddedFontLst`: the list the file was read with (its references renumbered for this part,
/// its parts written back as they were), then each embedded font of the deck whose family that
/// list does not name, as an uncompressed Embedded OpenType part (`ppt/fonts/fontN.fntdata`) under
/// its family's `p:regular`, `p:bold`, `p:italic` or `p:boldItalic`. `None` without either.
fn embedded_font_list(x: &mut Exp, o: &mut Out) -> Option<String> {
    use crate::xml::{El, Node};
    let p = x.p;
    let mut list = p.embedded_font_list.as_deref().and_then(|xml| crate::xml::parse(xml.as_bytes()).ok()).and_then(|mut doc| {
        (doc.root.local() == "embeddedFontLst" && shapes::relink(x, o, &mut doc.root, &p.embedded_font_rels)).then_some(doc.root)
    });
    let kept: Vec<String> = list
        .iter()
        .flat_map(|root| root.children_named("embeddedFont"))
        .filter_map(|entry| entry.child("font").and_then(|f| f.attr("typeface")).map(str::to_owned))
        .collect();
    const SLOTS: [&str; 4] = ["regular", "bold", "italic", "boldItalic"];
    // (family, PANOSE of its first face, the faces by slot).
    let mut added: Vec<(String, [u8; 10], [Option<String>; 4])> = Vec::new();
    for (family, media) in &p.embedded_fonts {
        if kept.iter().any(|k| k.eq_ignore_ascii_case(family)) {
            continue;
        }
        let Some(m) = p.media(*media) else { continue };
        let Some(face) = crate::fontdata::faces(&m.data).and_then(|faces| faces.into_iter().next()) else { continue };
        let slot = usize::from(face.bold) + 2 * usize::from(face.italic);
        let at = match added.iter().position(|(f, ..)| f.eq_ignore_ascii_case(family)) {
            Some(at) => at,
            None => {
                added.push((family.clone(), face.panose, Default::default()));
                added.len() - 1
            }
        };
        if added.get(at).is_none_or(|(.., faces)| faces[slot].is_some()) {
            continue;
        }
        let Some(eot) = crate::fontdata::eot(&m.data, family) else { continue };
        let part = part_name(free!(x), "ppt/fonts", "", "fntdata", &mut x.n_font, |n| format!("ppt/fonts/font{n}.fntdata"));
        x.pkg.binary(&part, CT_FONT, eot);
        let rid = o.rels.add(RT_FONT, &opc::relative(&o.name, &part), false);
        if let Some((.., faces)) = added.get_mut(at) {
            faces[slot] = Some(rid);
        }
    }
    added.retain(|(.., faces)| faces.iter().any(Option::is_some));
    if added.is_empty() {
        return list.map(|root| root.to_xml());
    }
    let root = list.get_or_insert_with(|| El { name: "p:embeddedFontLst".into(), ..El::default() });
    let prefix = match root.prefix() {
        "" => String::new(),
        prefix => format!("{prefix}:"),
    };
    for (family, panose, faces) in added {
        let panose: String = panose.iter().map(|b| format!("{b:02X}")).collect();
        let mut entry = El { name: format!("{prefix}embeddedFont"), ..El::default() };
        let font = El { name: format!("{prefix}font"), attrs: vec![("typeface".into(), family), ("panose".into(), panose)], children: vec![] };
        entry.children.push(Node::El(font));
        for (slot, rid) in SLOTS.iter().zip(faces) {
            if let Some(rid) = rid {
                entry.children.push(Node::El(El { name: format!("{prefix}{slot}"), attrs: vec![("r:id".into(), rid)], children: vec![] }));
            }
        }
        root.children.push(Node::El(entry));
    }
    Some(root.to_xml())
}

fn presentation_xml(x: &mut Exp, o: &mut Out, masters: &[(u64, String)], notes: Option<&str>, handout: Option<&str>, slides: &[String]) -> Vec<u8> {
    let p = x.p;
    let mut w = W::new();
    let first = (p.first_slide_number != 1).then_some(p.first_slide_number.min(9999));
    let fonts = embedded_font_list(x, o);
    root_open(
        &mut w,
        "p:presentation",
        A::new()
            .a("saveSubsetFonts", 1)
            .o("embedTrueTypeFonts", fonts.is_some().then_some(1))
            .o("firstSlideNum", first)
            .o("showSpecialPlsOnTitleSld", p.header_footer.hide_on_title.then_some(0)),
    );
    w.open0("p:sldMasterIdLst");
    for (id, rid) in masters {
        w.empty("p:sldMasterId", A::new().a("id", id).a("r:id", rid));
    }
    w.close("p:sldMasterIdLst");
    if let Some(n) = notes {
        w.open0("p:notesMasterIdLst");
        w.empty("p:notesMasterId", A::new().a("r:id", n));
        w.close("p:notesMasterIdLst");
    }
    if let Some(h) = handout {
        w.open0("p:handoutMasterIdLst");
        w.empty("p:handoutMasterId", A::new().a("r:id", h));
        w.close("p:handoutMasterIdLst");
    }
    if !slides.is_empty() {
        w.open0("p:sldIdLst");
        for (i, rid) in slides.iter().enumerate() {
            w.empty("p:sldId", A::new().a("id", x.sld_ids[i]).a("r:id", rid));
        }
        w.close("p:sldIdLst");
    }
    let clamp = |v: f64| dml::emu(v).clamp(914_400, 51_206_400);
    w.empty("p:sldSz", A::new().a("cx", clamp(p.slide_size.width)).a("cy", clamp(p.slide_size.height)));
    w.empty("p:notesSz", A::new().a("cx", dml::emu_pos(p.notes_size.width).max(1)).a("cy", dml::emu_pos(p.notes_size.height).max(1)));
    if let Some(fonts) = &fonts {
        w.raw(fonts);
    }
    if !p.custom_shows.is_empty() {
        w.open0("p:custShowLst");
        for (i, cs) in p.custom_shows.iter().enumerate() {
            w.open("p:custShow", A::new().a("name", &cs.name).a("id", i));
            w.open0("p:sldLst");
            for sid in &cs.slides {
                if let Some(part) = x.slide_parts.get(sid).cloned() {
                    let rid = o.rels.add("slide", &opc::relative(&o.name, &part), false);
                    w.empty("p:sld", A::new().a("r:id", rid));
                }
            }
            w.close("p:sldLst");
            w.close("p:custShow");
        }
        w.close("p:custShowLst");
    }
    cust_data(&mut w, x, o, &p.tags);
    let dts = if p.default_text_style.is_empty() { defaults::default_text_style() } else { p.default_text_style.clone() };
    dml::list_style(&mut w, x, o, "p:defaultTextStyle", &dts);
    let sections = section_slides(p);
    let raw = p.raw_ext.as_deref().filter(|r| !r.trim().is_empty());
    if !sections.is_empty() || raw.is_some() || !p.font_faces.is_empty() {
        let mut inner = W::frag();
        crate::font_faces_ext::write(&mut inner, &p.font_faces);
        if !sections.is_empty() {
            inner.open("p:ext", A::new().a("uri", crate::SECTION_EXT_URI));
            inner.open("p14:sectionLst", A::new().a("xmlns:p14", NS_P14));
            for (i, (name, list)) in sections.iter().enumerate() {
                inner.open(
                    "p14:section",
                    A::new().a("name", name).a(
                        "id",
                        p.sections
                            .get(i)
                            .and_then(|section| kition_slide_model::identity::guid(&section.identity))
                            .unwrap_or_else(|| crate::tables::guid(&format!("section:{i}:{name}"))),
                    ),
                );
                inner.open0("p14:sldIdLst");
                for si in list {
                    inner.empty("p14:sldId", A::new().a("id", x.sld_ids[*si]));
                }
                inner.close("p14:sldIdLst");
                inner.close("p14:section");
            }
            inner.close("p14:sectionLst");
            inner.close("p:ext");
        }
        if let Some(r) = raw {
            inner.raw(r);
        }
        ext_list(&mut w, Some(&inner.s));
    }
    w.close("p:presentation");
    w.finish()
}

fn pres_props_xml(p: &SlideFile) -> Vec<u8> {
    let mut show = W::frag();
    show_pr(&mut show, p);
    // The kept properties with the show settings in their place (after the print settings).
    if let Some(kept) = p.pres_props.as_deref()
        && let Ok(mut doc) = crate::xml::parse(kept.as_bytes())
        && doc.root.is("presentationPr")
        && let Ok(sp) = crate::xml::parse(show.s.as_bytes())
    {
        let at = doc
            .root
            .children
            .iter()
            .take_while(|c| matches!(c, crate::xml::Node::El(e) if matches!(e.local(), "htmlPubPr" | "webPr" | "prnPr")))
            .count();
        doc.root.children.insert(at, crate::xml::Node::El(sp.root));
        let mut w = W::new();
        w.raw(&doc.root.to_xml());
        return w.finish();
    }
    let mut w = W::new();
    root_open(&mut w, "p:presentationPr", A::new());
    w.raw(&show.s);
    w.close("p:presentationPr");
    w.finish()
}

fn show_pr(w: &mut W, p: &SlideFile) {
    let s = &p.show;
    w.open(
        "p:showPr",
        A::new()
            .t("loop", s.loop_until_esc)
            .a("showNarration", if s.without_narration { 0 } else { 1 })
            .o("showAnimation", s.without_animation.then_some("0"))
            .o("useTimings", (!s.use_timings).then_some("0")),
    );
    match s.show_type.as_str() {
        "browsed" => w.empty("p:browse", A::new()),
        "kiosk" => w.empty("p:kiosk", A::new()),
        _ => w.empty0("p:present"),
    }
    let custom = s.custom_show.as_ref().and_then(|n| p.custom_shows.iter().position(|c| c.name == *n));
    match (custom, s.range) {
        (Some(i), _) => w.empty("p:custShow", A::new().a("id", i)),
        (None, Some((a, b))) => w.empty("p:sldRg", A::new().a("st", a.max(1)).a("end", b.max(a).max(1))),
        _ => w.empty0("p:sldAll"),
    }
    w.open0("p:penClr");
    dml::color(w, &s.pen_color);
    w.close("p:penClr");
    // Said only where they are off: a show has them.
    if !s.show_media_controls {
        w.open0("p:extLst");
        w.open("p:ext", A::new().a("uri", crate::read::EXT_MEDIA_CONTROLS));
        w.empty("p14:showMediaCtrls", A::new().a("xmlns:p14", NS_P14).a("val", 0));
        w.close("p:ext");
        w.close("p:extLst");
    }
    w.close("p:showPr");
}

fn view_props_xml(p: &SlideFile) -> Vec<u8> {
    let mut w = W::new();
    if let Some(kept) = p.view_props.as_deref()
        && crate::xml::parse(kept.as_bytes()).is_ok_and(|d| d.root.is("viewPr"))
    {
        w.raw(kept);
        return w.finish();
    }
    root_open(&mut w, "p:viewPr", A::new());
    w.open0("p:normalViewPr");
    w.empty("p:restoredLeft", A::new().a("sz", 15620));
    w.empty("p:restoredTop", A::new().a("sz", 94660));
    w.close("p:normalViewPr");
    w.empty("p:gridSpacing", A::new().a("cx", 76200).a("cy", 76200));
    w.close("p:viewPr");
    w.finish()
}

fn core_xml(p: &SlideFile) -> Vec<u8> {
    let pr = &p.props;
    let mut w = W::new();
    w.open(
        "cp:coreProperties",
        A::new()
            .a("xmlns:cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties")
            .a("xmlns:dc", "http://purl.org/dc/elements/1.1/")
            .a("xmlns:dcterms", "http://purl.org/dc/terms/")
            .a("xmlns:dcmitype", "http://purl.org/dc/dcmitype/")
            .a("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"),
    );
    for (tag, v) in [
        ("dc:title", &pr.title),
        ("dc:subject", &pr.subject),
        ("dc:creator", &pr.author),
        ("cp:keywords", &pr.keywords),
        ("dc:description", &pr.description),
        ("cp:category", &pr.category),
        ("cp:lastModifiedBy", &pr.last_modified_by),
    ] {
        if !v.is_empty() {
            w.elt(tag, v);
        }
    }
    if pr.revision > 0 {
        w.elt("cp:revision", &pr.revision.to_string());
    }
    for (tag, v) in [("dcterms:created", &pr.created), ("dcterms:modified", &pr.modified)] {
        if valid_date(v) {
            w.open(tag, A::new().a("xsi:type", "dcterms:W3CDTF"));
            w.text(v);
            w.close(tag);
        }
    }
    w.close("cp:coreProperties");
    w.finish()
}

fn app_xml(p: &SlideFile) -> Vec<u8> {
    let stats = AppStats::of(p);
    let mut w = W::new();
    w.open(
        "Properties",
        A::new()
            .a("xmlns", "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties")
            .a("xmlns:vt", "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"),
    );
    w.elt("Words", &stats.words.to_string());
    w.elt("Application", crate::APPLICATION);
    if let Some(f) = presentation_format(p.slide_size) {
        w.elt("PresentationFormat", f);
    }
    w.elt("Paragraphs", &stats.paragraphs.to_string());
    w.elt("Slides", &p.slides.len().to_string());
    w.elt("Notes", &p.slides.iter().filter(|s| crate::notes_page::has_notes(&s.notes)).count().to_string());
    w.elt("HiddenSlides", &p.slides.iter().filter(|s| s.hidden).count().to_string());
    w.elt("MMClips", &stats.clips.to_string());
    w.elt("ScaleCrop", "false");
    // What the slide is made of, as the file's properties list it.
    let groups: Vec<(&str, &[String])> =
        [("Fonts Used", stats.fonts.as_slice()), ("Theme", stats.themes.as_slice()), ("Slide Titles", stats.titles.as_slice())]
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .collect();
    w.open0("HeadingPairs");
    w.open("vt:vector", A::new().a("size", groups.len() * 2).a("baseType", "variant"));
    for (name, items) in &groups {
        w.open0("vt:variant");
        w.elt("vt:lpstr", name);
        w.close("vt:variant");
        w.open0("vt:variant");
        w.elt("vt:i4", &items.len().to_string());
        w.close("vt:variant");
    }
    w.close("vt:vector");
    w.close("HeadingPairs");
    w.open0("TitlesOfParts");
    w.open("vt:vector", A::new().a("size", groups.iter().map(|(_, v)| v.len()).sum::<usize>()).a("baseType", "lpstr"));
    for item in groups.iter().flat_map(|(_, v)| v.iter()) {
        w.elt("vt:lpstr", item);
    }
    w.close("vt:vector");
    w.close("TitlesOfParts");
    if !p.props.company.is_empty() {
        w.elt("Company", &p.props.company);
    }
    w.elt("LinksUpToDate", "false");
    w.elt("SharedDoc", "false");
    w.elt("HyperlinksChanged", "false");
    w.close("Properties");
    w.finish()
}

/// The statistics `docProps/app.xml` gives (computed from the slide on save).
#[derive(Default)]
struct AppStats {
    words: usize,
    paragraphs: usize,
    clips: usize,
    fonts: Vec<String>,
    themes: Vec<String>,
    titles: Vec<String>,
}

impl AppStats {
    fn of(p: &SlideFile) -> Self {
        let mut st = AppStats::default();
        let theme = p.masters.first().map(|m| &m.theme);
        let font = |st: &mut AppStats, name: &str| {
            let name = match theme {
                Some(t) if name.starts_with('+') => kition_slide_model::theme::theme_font(t, name),
                _ => name.to_string(),
            };
            if !name.is_empty() && !name.starts_with('+') && !st.fonts.contains(&name) && st.fonts.len() < 1000 {
                st.fonts.push(name);
            }
        };
        if let Some(t) = theme {
            font(&mut st, &t.fonts.major.latin);
            font(&mut st, &t.fonts.minor.latin);
        }
        for s in &p.slides {
            kition_slide_model::walk(&s.shapes, &mut |sh, _| {
                if matches!(sh.kind, kition_slide_model::ShapeKind::Media(_)) {
                    st.clips += 1;
                }
                let Some(t) = &sh.text else { return };
                for para in &t.paragraphs {
                    let text: String = para.runs.iter().map(|r| r.text.as_str()).collect();
                    if !text.trim().is_empty() {
                        st.paragraphs += 1;
                        st.words += kition_word_count::count_words(&text);
                    }
                    for r in &para.runs {
                        if let Some(f) = r.props.font_family.as_deref() {
                            font(&mut st, f);
                        }
                    }
                }
            });
            st.titles.push(s.title());
        }
        for m in &p.masters {
            if !st.themes.contains(&m.theme.name) {
                st.themes.push(m.theme.name.clone());
            }
        }
        st
    }
}

/// The slide size's name in the usual list of slide sizes, for a size it names.
fn presentation_format(size: kition_slide_geom::Size) -> Option<&'static str> {
    let (w, h) = (dml::emu_pos(size.width), dml::emu_pos(size.height));
    let near = |a: i64, b: i64| (a - b).abs() <= 2000;
    [
        (12_192_000, 6_858_000, "Widescreen"),
        (9_144_000, 6_858_000, "On-screen Show (4:3)"),
        (9_144_000, 5_143_500, "On-screen Show (16:9)"),
        (9_144_000, 5_715_000, "On-screen Show (16:10)"),
    ]
    .into_iter()
    .find(|(cw, ch, _)| near(w, *cw) && near(h, *ch))
    .map(|(_, _, n)| n)
}
