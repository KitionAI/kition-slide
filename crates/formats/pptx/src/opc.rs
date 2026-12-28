//! Open Packaging Conventions: the zip container, part names, relationships and content types.

use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use kition_office_core::original::Parts;

use crate::PptxError;
use crate::xml::{self, A, W};

/// Largest XML part we parse. A package that needs a larger one is refused.
pub const MAX_XML_PART: usize = 96 << 20;
/// Total decompressed bytes accepted for one package; a larger one is refused, never opened with
/// parts missing. The editor's engine has 4 GB of addresses, and needs the parts beside the file
/// they are read from, then beside the file they are saved to.
pub const MAX_TOTAL: u64 = if usize::BITS == 32 { 1 << 30 } else { 2 << 30 };
/// Maximum number of zip entries.
pub const MAX_ENTRIES: usize = 50_000;

pub const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
pub const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
pub const NS_P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
pub const NS_P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
pub const NS_P159: &str = "http://schemas.microsoft.com/office/powerpoint/2015/09/main";
pub const NS_A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";

pub const RT_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
pub const RT_MEDIA: &str = "http://schemas.microsoft.com/office/2007/relationships/media";
pub const RT_CORE: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";

/// How much of a package is taken; the kit's own limits by default, smaller ones in tests.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Bytes of the whole package, unpacked.
    pub total: u64,
    /// Bytes of one XML part.
    pub xml_part: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { total: MAX_TOTAL, xml_part: MAX_XML_PART }
    }
}

/// The part whose relationships the part `name` holds; empty for the package's own, `None` for any
/// other part.
pub fn owner_of(name: &str) -> Option<String> {
    let (dir, file) = name.trim_start_matches('/').rsplit_once('/')?;
    let file = file.strip_suffix(".rels")?;
    if dir == "_rels" { Some(file.to_string()) } else { dir.strip_suffix("/_rels").map(|dir| format!("{dir}/{file}")) }
}

/// The files of a package, keyed by normalised part name (no leading slash, lowercase).
pub struct Package {
    parts: HashMap<String, (String, Arc<Vec<u8>>)>,
    /// The parts whose name another part has in other letters' case (`media/Logo.png` beside
    /// `media/logo.png`), by their own name: a relationship names one of them as it is written.
    cased: HashMap<String, (String, Arc<Vec<u8>>)>,
    /// The parts whose bytes cannot be unpacked, by the same key, with why: reading one refuses
    /// the file ([`Package::part`]).
    unreadable: HashMap<String, String>,
    limits: Limits,
    /// The first refusal of something the reader met and does not take ([`Package::refused`]).
    refused: RefCell<Option<PptxError>>,
    types: OnceCell<ContentTypes>,
}

/// `[Content_Types].xml`: the types of parts by name (with a leading slash) and by extension, both
/// in lower case; the first entry of each counts.
#[derive(Default)]
struct ContentTypes {
    overrides: HashMap<String, Option<String>>,
    defaults: HashMap<String, Option<String>>,
}

fn too_large(what: &str, size: u64, most: u64) -> PptxError {
    PptxError::TooLarge(format!("{what} is {} MB; the Slide kit opens at most {} MB", size.div_ceil(1 << 20), most >> 20))
}

/// Count each entry once, even when several parts share the same bytes in memory.
pub(crate) fn check_output(sizes: impl Iterator<Item = usize>, most: u64) -> Result<(), PptxError> {
    let mut total = 0u64;
    for (index, size) in sizes.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(PptxError::TooLarge(format!("more than {MAX_ENTRIES} parts")));
        }
        total = total.saturating_add(size as u64);
    }
    if total > most {
        return Err(too_large("the presentation, unpacked,", total, most));
    }
    Ok(())
}

/// Whether a part of `sizes` is XML larger than the reader takes. Only the reader knows whether it
/// reads that part: a program's own data may be of any size, and a slide may be in any folder.
pub(crate) fn large_xml<'a>(mut parts: impl Iterator<Item = &'a [u8]>, most: usize) -> bool {
    parts.any(|data| {
        let start = data.iter().take(256).find(|byte| !matches!(byte, 0 | 0xEF | 0xBB | 0xBF | 0xFE | 0xFF) && !byte.is_ascii_whitespace());
        data.len() > most && start.is_none_or(|byte| *byte == b'<')
    })
}

/// Refuses the written `file` when the reader would refuse it for its size.
pub(crate) fn check_opens(file: &[u8], limits: Limits) -> Result<(), PptxError> {
    match crate::read::import_within(file, limits) {
        Err(why @ PptxError::TooLarge(_)) => Err(why),
        _ => Ok(()),
    }
}

impl Package {
    #[cfg(test)]
    pub fn open(bytes: &[u8]) -> Result<Self, PptxError> {
        Self::open_within(bytes, Limits::default())
    }
    pub fn open_within(bytes: &[u8], limits: Limits) -> Result<Self, PptxError> {
        const UNPACKED: &str = "the presentation, unpacked,";
        let most = limits.total;
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| PptxError::NotPptx(format!("{e}")))?;
        if zip.len() > MAX_ENTRIES {
            return Err(PptxError::TooLarge(format!("more than {MAX_ENTRIES} parts")));
        }
        // What the archive says it holds, before anything is unpacked.
        let stated = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|f| f.size())).fold(0, u64::saturating_add);
        if stated > most {
            return Err(too_large(UNPACKED, stated, most));
        }
        let mut parts: HashMap<String, (String, Arc<Vec<u8>>)> = HashMap::new();
        let mut cased = HashMap::new();
        let mut unreadable = HashMap::new();
        let mut total: u64 = 0;
        for i in 0..zip.len() {
            let entry = zip.name_for_index(i).map(norm).unwrap_or_default();
            let mut f = match zip.by_index(i) {
                Ok(f) => f,
                Err(e) => {
                    log::warn!("pptx: could not open {entry}: {e}");
                    unreadable.insert(entry, e.to_string());
                    continue;
                }
            };
            if f.is_dir() {
                continue;
            }
            let name = f.name().trim_start_matches('/').to_string();
            // Room for the whole part at once (a video that grew its buffer by doubling took twice
            // its size), unless it says it unpacks to more than deflate can.
            let stated = f.size().min(f.compressed_size().saturating_mul(1100).saturating_add(1 << 16));
            let mut data = Vec::new();
            if usize::try_from(stated).is_err() || data.try_reserve_exact(stated as usize).is_err() {
                let size = total.saturating_add(stated).div_ceil(1 << 20);
                return Err(PptxError::TooLarge(format!("there is not enough memory for the presentation ({size} MB or more, unpacked)")));
            }
            let left = most.saturating_sub(total);
            match (&mut f).take(left.saturating_add(1)).read_to_end(&mut data) {
                // It holds more than it says.
                Ok(_) if data.len() as u64 > left => return Err(too_large(UNPACKED, total.saturating_add(data.len() as u64), most)),
                Ok(_) => {}
                Err(e) => {
                    log::warn!("pptx: could not read {name}: {e}");
                    unreadable.insert(norm(&name), e.to_string());
                    continue;
                }
            }
            total = total.saturating_add(data.len() as u64);
            let part = (name.clone(), Arc::new(data));
            match parts.entry(name.to_ascii_lowercase()) {
                Entry::Vacant(free) => {
                    free.insert(part);
                }
                Entry::Occupied(first) => {
                    let first = first.get();
                    cased.insert(first.0.clone(), first.clone());
                    cased.insert(name, part);
                }
            }
        }
        Ok(Package { parts, cased, unreadable, limits, refused: RefCell::default(), types: OnceCell::new() })
    }
    /// The part `name` with the name the file gives it. One the file holds and that cannot be
    /// unpacked refuses the file.
    fn part(&self, name: &str) -> Option<&(String, Arc<Vec<u8>>)> {
        let key = norm(name);
        if let Some(why) = self.unreadable.get(&key) {
            self.damaged(&format!("the part {key} cannot be unpacked ({why})"));
        }
        self.cased.get(exact(name).as_ref()).or_else(|| self.parts.get(&key))
    }
    /// What tells the part `name` from every other: its normalised name, or the name as written for
    /// one of two that differ only in letters' case.
    pub fn key(&self, name: &str) -> String {
        let exact = exact(name);
        if self.cased.contains_key(exact.as_ref()) { exact.into_owned() } else { norm(name) }
    }
    /// The bytes of a part, shared: a presentation is mostly its media, and the document holds the
    /// very bytes that were unpacked.
    pub fn shared(&self, name: &str) -> Option<Arc<Vec<u8>>> {
        self.part(name).map(|(_, d)| d.clone())
    }
    /// Whether the file has a part of this name, readable or not.
    pub fn has(&self, name: &str) -> bool {
        let key = norm(name);
        self.parts.contains_key(&key) || self.unreadable.contains_key(&key)
    }
    /// Notes that the reader leaves something out, because there is too much of it or because it
    /// cannot be read: what was read is then not the presentation, and a save would lose the rest.
    pub fn refuse(&self, why: PptxError) {
        log::warn!("pptx: {why}");
        self.refused.borrow_mut().get_or_insert(why);
    }
    /// [`Package::refuse`]: `what` has more than the `most` of them the reader takes.
    pub fn too_many(&self, what: &str, most: usize) {
        self.refuse(PptxError::TooLarge(format!("more than {most} {what}")));
    }
    /// [`Package::refuse`]: `what` of the presentation is lost to the reader.
    pub fn damaged(&self, what: &str) {
        self.refuse(PptxError::Damaged(format!("{what}; the presentation is not opened, since a save would lose it")));
    }
    /// The first refusal noted while the package was read; it is then not opened.
    pub fn refused(&self) -> Option<PptxError> {
        self.refused.take()
    }
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.part(name).map(|(_, d)| d.as_slice())
    }
    /// Parse an XML part. One that is not whole, well-formed XML refuses the file.
    pub fn xml(&self, name: &str) -> Option<xml::Doc> {
        self.parsed(name)?.map_err(|why| self.damaged(&format!("the part {name} cannot be read ({why})"))).ok()
    }
    /// Parse an XML part that is written back as its bytes whatever it holds: malformed, it reads
    /// as none.
    pub fn xml_of_kept(&self, name: &str) -> Option<xml::Doc> {
        self.parsed(name)?.map_err(|why| log::warn!("pptx: {name}: {why}")).ok()
    }
    /// A part as XML, or why it is none; `None` for no part, and for one too large to parse, which
    /// refuses the file.
    fn parsed(&self, name: &str) -> Option<Result<xml::Doc, String>> {
        let b = self.get(name)?;
        if b.len() > self.limits.xml_part {
            self.refuse(too_large(&format!("the part {name}"), b.len() as u64, self.limits.xml_part as u64));
            return None;
        }
        match xml::parse(b) {
            Ok(xml::Doc { flaw: Some(why), .. }) => Some(Err(why)),
            Ok(d) => Some(Ok(d)),
            Err(e @ PptxError::TooLarge(_)) => {
                self.refuse(e);
                None
            }
            Err(PptxError::Xml(why)) => Some(Err(why)),
            Err(e) => Some(Err(e.to_string())),
        }
    }
    /// Relationships of a part (`ppt/slides/slide1.xml` → `ppt/slides/_rels/slide1.xml.rels`).
    pub fn rels(&self, part: &str) -> Rels {
        let rp = rels_path(part);
        let Some(doc) = self.xml(&rp) else { return Rels::default() };
        rels_of(&doc.root, part)
    }
    /// Content types: (extension defaults, part overrides).
    pub fn content_type(&self, part: &str) -> Option<String> {
        let types = self.types.get_or_init(|| {
            let mut types = ContentTypes::default();
            let Some(doc) = self.xml("[Content_Types].xml") else { return types };
            let entries = |element: &'static str, key: &'static str, into: &mut HashMap<String, Option<String>>| {
                for entry in doc.root.children_named(element) {
                    if let Some(name) = entry.attr(key) {
                        into.entry(name.to_ascii_lowercase()).or_insert_with(|| entry.attr("ContentType").map(String::from));
                    }
                }
            };
            entries("Override", "PartName", &mut types.overrides);
            entries("Default", "Extension", &mut types.defaults);
            types
        });
        let ext = part.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        types.overrides.get(&format!("/{}", norm(part))).or_else(|| types.defaults.get(&ext)).cloned().flatten()
    }
    /// Every part with the name the file gives it.
    pub fn parts(&self) -> impl Iterator<Item = (&str, &Arc<Vec<u8>>)> {
        self.parts.values().chain(self.cased.values()).map(|(name, data)| (name.as_str(), data))
    }
    pub fn original_name(&self, name: &str) -> Option<&str> {
        self.part(name).map(|(n, _)| n.as_str())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rel {
    pub id: String,
    /// Last segment of the relationship type (`slide`, `image`, `media`…).
    pub kind: String,
    /// The full relationship type URI.
    pub ty: String,
    /// Absolute part name for internal targets; the URL for external ones.
    pub target: String,
    pub external: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Rels {
    pub items: Vec<Rel>,
}

impl Rels {
    pub fn get(&self, id: &str) -> Option<&Rel> {
        self.items.iter().find(|r| r.id == id)
    }
    pub fn target(&self, id: &str) -> Option<&str> {
        self.get(id).map(|r| r.target.as_str())
    }
    pub fn first_of(&self, kind: &str) -> Option<&Rel> {
        self.items.iter().find(|r| r.kind == kind)
    }
    pub fn all_of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Rel> + 'a {
        self.items.iter().filter(move |r| r.kind == kind)
    }
}

/// The relationships of the part `part`, from the root of its relationships part.
pub fn rels_of(root: &xml::El, part: &str) -> Rels {
    let base = dir_of(part);
    let mut out = Rels::default();
    for r in root.children_named("Relationship") {
        let (Some(id), Some(ty), Some(target)) = (r.attr("Id"), r.attr("Type"), r.attr("Target")) else { continue };
        let external = r.attr("TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("external"));
        let target = if external { target.to_string() } else { resolve(&base, target) };
        out.items.push(Rel { id: id.to_string(), kind: ty.rsplit('/').next().unwrap_or(ty).to_string(), ty: ty.to_string(), target, external });
    }
    out
}

/// A part name as written: no leading slash, forward slashes.
fn exact(name: &str) -> Cow<'_, str> {
    let name = name.trim_start_matches('/');
    if name.contains('\\') { Cow::Owned(name.replace('\\', "/")) } else { Cow::Borrowed(name) }
}

pub fn norm(name: &str) -> String {
    exact(name).to_ascii_lowercase()
}

pub fn dir_of(part: &str) -> String {
    let p = part.trim_start_matches('/');
    match p.rfind('/') {
        Some(i) => p.get(..i).unwrap_or("").to_string(),
        None => String::new(),
    }
}

pub fn file_of(part: &str) -> &str {
    part.rsplit('/').next().unwrap_or(part)
}

pub fn rels_path(part: &str) -> String {
    let p = part.trim_start_matches('/');
    let dir = dir_of(p);
    let file = file_of(p);
    if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b.get(i).copied().unwrap_or(0);
        if c == b'%'
            && let Some(h) = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(h);
            i += 3;
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Resolve a relative target against a base directory into a part name.
pub fn resolve(base: &str, target: &str) -> String {
    let target = percent_decode(target);
    let target = target.split('#').next().unwrap_or("");
    let mut segs: Vec<&str> = if target.starts_with('/') { vec![] } else { base.split('/').filter(|s| !s.is_empty()).collect() };
    for s in target.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    segs.join("/")
}

/// Relative target from the directory of `from` to part `to` (both absolute part names).
pub fn relative(from: &str, to: &str) -> String {
    let fd_s = dir_of(from);
    let fd: Vec<&str> = fd_s.split('/').filter(|s| !s.is_empty()).collect();
    let td_s = dir_of(to);
    let td: Vec<&str> = td_s.split('/').filter(|s| !s.is_empty()).collect();
    let common = fd.iter().zip(td.iter()).take_while(|(a, b)| a == b).count();
    let mut out = String::new();
    for _ in common..fd.len() {
        out.push_str("../");
    }
    for s in td.iter().skip(common) {
        out.push_str(s);
        out.push('/');
    }
    out.push_str(file_of(to));
    escaped(&out)
}

/// A part's name as a relationship writes it: a space, or a letter outside ASCII, as `%` and its
/// bytes.
fn escaped(name: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/._-~!$&'()*+,;=:@".contains(&byte);
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        if plain(byte) { out.push(char::from(byte)) } else { out.push_str(&format!("%{byte:02X}")) }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Writing

/// Relationships being built for one part.
#[derive(Default)]
pub struct RelsOut {
    pub items: Vec<(String, String, String, bool)>,
    /// The folder of the part.
    dir: String,
    /// The ids the file gives the part's relationships, by type, target (a part's normalised name)
    /// and whether that is outside the package.
    known: HashMap<(String, String, bool), Vec<String>>,
    /// All of those ids: a new relationship takes none of them.
    reserved: HashSet<String>,
}

impl RelsOut {
    /// For the part `name`, whose relationships the file has as `known`: each keeps its id.
    pub fn of(name: &str, known: &[Rel]) -> Self {
        let mut out = RelsOut { dir: dir_of(name), ..Default::default() };
        for r in known {
            let target = if r.external { r.target.clone() } else { norm(&r.target) };
            out.known.entry((r.ty.clone(), target, r.external)).or_default().push(r.id.clone());
            out.reserved.insert(r.id.clone());
        }
        out
    }
    /// The id of a new relationship: the file's for one like it, else a free one.
    fn id_for(&self, ty: &str, target: &str, external: bool) -> String {
        if self.known.is_empty() {
            return self.free_id();
        }
        let target = if external { target.to_string() } else { norm(&resolve(&self.dir, target)) };
        let known = self.known.get(&(ty.to_string(), target, external));
        let unused = |id: &&String| !self.items.iter().any(|(taken, ..)| taken == *id);
        known.and_then(|ids| ids.iter().find(unused)).cloned().unwrap_or_else(|| self.free_id())
    }
    /// Add (or reuse) a relationship; `kind` is a full type URI or a suffix of the standard base.
    pub fn add(&mut self, kind: &str, target: &str, external: bool) -> String {
        let ty = if kind.starts_with("http") { kind.to_string() } else { format!("{RT_BASE}{kind}") };
        if let Some((id, ..)) = self.items.iter().find(|(_, t, tg, e)| *t == ty && tg == target && *e == external) {
            return id.clone();
        }
        let id = self.id_for(&ty, target, external);
        self.items.push((id.clone(), ty, target.to_string(), external));
        id
    }
    /// The next `rId<n>` no relationship has (a kept one may have taken one out of turn).
    fn free_id(&self) -> String {
        let mut n = self.items.len() + 1;
        loop {
            let id = format!("rId{n}");
            if !self.reserved.contains(&id) && !self.items.iter().any(|(taken, ..)| *taken == id) {
                return id;
            }
            n += 1;
        }
    }
    /// Numbers the relationships again, those of `used` first and in that order; answers the new
    /// id of each by its old one.
    pub fn renumber(&mut self, used: &[String]) -> HashMap<String, String> {
        let mut rest = std::mem::take(&mut self.items);
        let mut ordered = Vec::with_capacity(rest.len());
        for id in used {
            if let Some(at) = rest.iter().position(|(own, ..)| own == id) {
                ordered.push(rest.remove(at));
            }
        }
        let mut ids = HashMap::new();
        for (old, ty, target, external) in ordered.into_iter().chain(rest) {
            let id = self.id_for(&ty, &target, external);
            ids.insert(old, id.clone());
            self.items.push((id, ty, target, external));
        }
        ids
    }
    /// Always add a new relationship even if an identical one exists.
    pub fn add_new(&mut self, kind: &str, target: &str, external: bool) -> String {
        let ty = if kind.starts_with("http") { kind.to_string() } else { format!("{RT_BASE}{kind}") };
        let id = self.id_for(&ty, target, external);
        self.items.push((id.clone(), ty, target.to_string(), external));
        id
    }
    pub fn to_xml(&self) -> Vec<u8> {
        let mut w = W::new();
        w.open("Relationships", A::new().a("xmlns", "http://schemas.openxmlformats.org/package/2006/relationships"));
        for (id, ty, target, ext) in &self.items {
            let mut a = A::new().a("Id", id).a("Type", ty).a("Target", target);
            if *ext {
                a = a.a("TargetMode", "External");
            }
            w.empty("Relationship", a);
        }
        w.close("Relationships");
        w.finish()
    }
}

/// A package being written.
pub struct PackageOut {
    files: Vec<(String, Arc<Vec<u8>>, bool)>,
    names: HashSet<String>,
    defaults: Vec<(String, String)>,
    overrides: Vec<(String, String)>,
}

impl Default for PackageOut {
    fn default() -> Self {
        PackageOut {
            files: vec![],
            names: HashSet::new(),
            defaults: vec![
                ("rels".into(), "application/vnd.openxmlformats-package.relationships+xml".into()),
                ("xml".into(), "application/xml".into()),
            ],
            overrides: vec![],
        }
    }
}

impl PackageOut {
    /// Whether a part of this name, whatever its letters' case, is written already: two names of a
    /// package that differ only in case name one part.
    pub fn has_part(&self, name: &str) -> bool {
        self.names.contains(&norm(name))
    }
    fn push(&mut self, name: &str, data: Arc<Vec<u8>>, compress: bool) {
        self.names.insert(norm(name));
        self.files.push((name.to_string(), data, compress));
    }
    /// Add an XML part with its content type override.
    pub fn xml_part(&mut self, name: &str, content_type: &str, data: impl Into<Arc<Vec<u8>>>) {
        self.overrides.push((format!("/{name}"), content_type.to_string()));
        self.push(name, data.into(), true);
    }
    pub fn rels(&mut self, part: &str, rels: &RelsOut) {
        if rels.items.is_empty() {
            return;
        }
        self.push(&rels_path(part), Arc::new(rels.to_xml()), true);
    }
    /// Add a part whose content type the package's defaults give (a relationships part kept as read).
    pub fn raw(&mut self, name: &str, data: Vec<u8>) {
        self.push(name, Arc::new(data), true);
    }
    /// Add a binary part; its extension gets a Default content type. A media item's bytes are
    /// shared with the document until they are written.
    pub fn binary(&mut self, name: &str, content_type: &str, data: impl Into<Arc<Vec<u8>>>) {
        let ext = name.rsplit('.').next().unwrap_or("bin").to_ascii_lowercase();
        if !self.defaults.iter().any(|(e, _)| *e == ext) {
            self.defaults.push((ext, content_type.to_string()));
        } else if !self.defaults.iter().any(|(e, c)| *e == ext && c == content_type) {
            self.overrides.push((format!("/{name}"), content_type.to_string()));
        }
        self.push(name, data.into(), false);
    }
    /// Room for the whole file: compressed XML is smaller than its bytes, and a name is written twice.
    fn room(&self) -> usize {
        let types = self.defaults.iter().chain(&self.overrides).map(|(of, is)| of.len() + is.len() + 64).sum::<usize>();
        self.files.iter().map(|(name, data, _)| data.len() + 2 * name.len() + 256).sum::<usize>() + types + 4096
    }
    /// The table of the parts' types.
    fn types(&self) -> Vec<u8> {
        let mut ct = W::new();
        ct.open("Types", A::new().a("xmlns", "http://schemas.openxmlformats.org/package/2006/content-types"));
        for (e, c) in &self.defaults {
            ct.empty("Default", A::new().a("Extension", e).a("ContentType", c));
        }
        for (p, c) in &self.overrides {
            ct.empty("Override", A::new().a("PartName", p).a("ContentType", c));
        }
        ct.close("Types");
        ct.finish()
    }
    /// The parts, to be compared with the file's.
    pub fn into_parts(self) -> Parts {
        let mut out = Parts::default();
        out.put("[Content_Types].xml", self.types());
        for (name, data, _) in self.files {
            out.put(&name, data);
        }
        out
    }
    pub fn finish(self) -> Result<Vec<u8>, PptxError> {
        let large = self.has_large_xml(MAX_XML_PART);
        let file = self.finish_within(MAX_TOTAL)?;
        if large {
            check_opens(&file, Limits::default())?;
        }
        Ok(file)
    }
    /// [`large_xml`] of the parts and of the table of their types.
    fn has_large_xml(&self, most: usize) -> bool {
        large_xml(std::iter::once(self.types().as_slice()).chain(self.files.iter().map(|(_, data, _)| data.as_slice())), most)
    }
    fn finish_within(self, most: u64) -> Result<Vec<u8>, PptxError> {
        let types = self.types();
        check_output(std::iter::once(types.len()).chain(self.files.iter().map(|(_, data, _)| data.len())), most)?;
        // The whole file at once: a buffer that grew by doubling took up to three times a large file.
        let room = self.room();
        let mut file = Vec::new();
        file.try_reserve_exact(room).map_err(|_| PptxError::Write(format!("not enough memory for a file of {} MB", room >> 20)))?;
        let mut zw = zip::ZipWriter::new(Cursor::new(file));
        let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let err = |e: &dyn std::fmt::Display| PptxError::Write(e.to_string());
        zw.start_file("[Content_Types].xml", deflate).map_err(|e| err(&e))?;
        zw.write_all(&types).map_err(|e| err(&e))?;
        for (name, data, compress) in &self.files {
            let large = data.len() as u64 >= u32::MAX as u64 / 2;
            let opts = if *compress { deflate } else { stored }.large_file(large);
            zw.start_file(name.as_str(), opts).map_err(|e| err(&e))?;
            zw.write_all(data).map_err(|e| err(&e))?;
        }
        let cur = zw.finish().map_err(|e| err(&e))?;
        Ok(cur.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_resolution() {
        assert_eq!(resolve("ppt/slides", "../media/image1.png"), "ppt/media/image1.png");
        assert_eq!(resolve("ppt", "slides/slide1.xml"), "ppt/slides/slide1.xml");
        assert_eq!(resolve("ppt/slides", "/ppt/media/a%20b.png"), "ppt/media/a b.png");
        assert_eq!(resolve("", "../../../x.xml"), "x.xml");
        assert_eq!(rels_path("ppt/presentation.xml"), "ppt/_rels/presentation.xml.rels");
        assert_eq!(rels_path("[Content_Types].xml"), "_rels/[Content_Types].xml.rels");
        assert_eq!(relative("ppt/slides/slide1.xml", "ppt/media/image1.png"), "../media/image1.png");
        assert_eq!(relative("ppt/presentation.xml", "ppt/slides/slide1.xml"), "slides/slide1.xml");
        assert_eq!(relative("ppt/slides/slide1.xml", "ppt/slides/slide2.xml"), "slide2.xml");
        let spaced = relative("ppt/slides/slide1.xml", "ppt/media/My é.png");
        assert_eq!(spaced, "../media/My%20%C3%A9.png");
        assert_eq!(resolve("ppt/slides", &spaced), "ppt/media/My é.png");
        assert_eq!(owner_of("ppt/slides/_rels/slide1.xml.rels").as_deref(), Some("ppt/slides/slide1.xml"));
        assert_eq!(owner_of("_rels/.rels").as_deref(), Some(""));
        assert_eq!(owner_of("ppt/slides/slide1.xml"), None);
    }

    /// The table of the parts' types is read again too, and names every part.
    #[test]
    fn a_part_too_large_to_read_again_may_be_the_table_of_types() {
        let mut out = PackageOut::default();
        for at in 0..100 {
            out.xml_part(&format!("{}/part{at}.xml", "folder".repeat(20)), "application/x-test+xml", b"<a/>".to_vec());
        }
        let most = out.types().len();
        assert!(!out.has_large_xml(most));
        assert!(out.has_large_xml(most - 1));
    }

    #[test]
    fn a_part_too_large_to_read_again_is_not_written() {
        let limits = Limits { xml_part: 1 << 20, ..Limits::default() };
        let written = crate::export(&kition_slide_model::SlideFile::default()).unwrap();
        // The slide, in the folder `to`, with `padding` more bytes, beside a part `other`.
        let file = |to: &str, padding: usize, other: (&str, Vec<u8>)| {
            let package = Package::open(&written).unwrap();
            let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
            let mut put = |name: &str, data: &[u8]| {
                zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(data).unwrap();
            };
            for (name, data) in package.parts() {
                let mut data = data.to_vec();
                if name == "ppt/slides/slide1.xml" {
                    data.resize(data.len() + padding, b' ');
                }
                if name.ends_with("presentation.xml.rels") || name == "[Content_Types].xml" {
                    data = String::from_utf8(data).unwrap().replace("slides/", &format!("{to}/")).into_bytes();
                }
                put(&name.replace("ppt/slides/", &format!("ppt/{to}/")), &data);
            }
            put(other.0, &other.1);
            zip.finish().unwrap().into_inner()
        };
        let none = || ("ppt/slides/notes.txt", vec![]);
        let refused = |file: &[u8]| {
            let package = Package::open(file).unwrap();
            let large = large_xml(package.parts().map(|(_, data)| data.as_slice()), limits.xml_part);
            if large { check_opens(file, limits).err().map(|why| why.to_string()) } else { None }
        };
        for folder in ["slides", "pages"] {
            assert_eq!(refused(&file(folder, 0, none())), None);
            let said = refused(&file(folder, 1 << 20, none())).unwrap();
            assert!(said.contains(&format!("ppt/{folder}/slide1.xml is 2 MB")) && said.contains("at most 1 MB"), "{said}");
        }
        // What the reader never parses may be of any size, wherever it is.
        let xml = [b"<data>".to_vec(), vec![b' '; 2 << 20], b"</data>".to_vec()].concat();
        for other in [("customXml/item1.xml", xml), ("ppt/slides/clip.mp4", vec![7; 2 << 20])] {
            assert_eq!(refused(&file("slides", 0, other)), None);
        }
        // The writer asks, with the reader's own limit.
        let mut p = kition_slide_model::SlideFile::default();
        p.slides.iter_mut().for_each(|slide| std::sync::Arc::make_mut(slide).name = "x".repeat(MAX_XML_PART + 1));
        assert!(matches!(crate::export(&p), Err(PptxError::TooLarge(_))));
    }

    #[test]
    fn a_relationship_the_file_has_keeps_its_id_and_a_new_one_takes_none_of_the_files() {
        let known = |id: &str, kind: &str, target: &str, external| Rel {
            id: id.into(),
            kind: kind.into(),
            ty: format!("{RT_BASE}{kind}"),
            target: target.into(),
            external,
        };
        let file = [
            known("rId1", "image", "ppt/media/Image5.png", false),
            known("rId2", "hyperlink", "https://example.org", true),
            known("rId7", "image", "ppt/media/image5.png", false),
        ];
        let mut rels = RelsOut::of("ppt/slides/slide1.xml", &file);
        assert_eq!(rels.add("slideLayout", "../slideLayouts/slideLayout1.xml", false), "rId3");
        assert_eq!(rels.add("hyperlink", "https://example.org", true), "rId2");
        assert_eq!(rels.add("image", "../media/image5.png", false), "rId1");
        assert_eq!(rels.add("image", "../media/image5.png", false), "rId1");
        assert_eq!(rels.add_new("image", "../media/image5.png", false), "rId7");
        assert_eq!(rels.add_new("image", "../media/image5.png", false), "rId5");
    }

    fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn total(megabytes: u64) -> Limits {
        Limits { total: megabytes << 20, ..Limits::default() }
    }

    #[test]
    fn save_counts_every_unpacked_part() {
        let make = || {
            let mut out = PackageOut::default();
            let book = Arc::new(vec![0; 1 << 20]);
            for n in 1..=2 {
                out.binary(&format!("ppt/embeddings/book{n}.xlsx"), "application/octet-stream", book.clone());
            }
            out
        };
        let size = (2 << 20) + make().types().len() as u64;
        let file = make().finish_within(size).unwrap();
        Package::open_within(&file, Limits { total: size, ..Limits::default() }).unwrap();
        let why = make().finish_within(size - 1).unwrap_err().to_string();
        assert!(why.starts_with("too-large:") && why.contains("unpacked") && why.contains("at most 2 MB"), "{why}");
    }

    fn refusal(opened: Result<Package, PptxError>) -> String {
        opened.err().expect("refused").to_string()
    }

    /// The film was skipped with a line in the log, and the next save wrote the file without it.
    #[test]
    fn a_package_over_the_limit_is_refused_and_never_opened_without_a_part() {
        let film = vec![7u8; 3 << 20];
        let bytes = zip_of(&[("ppt/presentation.xml", b"<p/>"), ("ppt/media/film.mp4", &film)]);
        let refused = refusal(Package::open_within(&bytes, total(2)));
        assert!(refused.starts_with("too-large: "), "{refused}");
        assert!(refused.contains("at most 2 MB"), "{refused}");
        let whole = Package::open_within(&bytes, total(4)).unwrap();
        assert_eq!(whole.get("ppt/media/film.mp4"), Some(film.as_slice()));
    }

    #[test]
    fn a_package_that_holds_more_than_it_says_is_refused() {
        let mut bytes = zip_of(&[("ppt/presentation.xml", b"<p/>"), ("ppt/media/film.mp4", &vec![7u8; 3 << 20])]);
        // The unpacked size the archive's directory gives for its last entry, the film.
        let entry = bytes.windows(4).rposition(|word| word == b"PK\x01\x02").unwrap();
        bytes[entry + 24..entry + 28].copy_from_slice(&10u32.to_le_bytes());
        let refused = refusal(Package::open_within(&bytes, total(2)));
        assert!(refused.starts_with("too-large: ") && refused.contains("at most 2 MB"), "{refused}");
    }

    /// The buffer grew by doubling: a 300 MB file took up to 900 MB while it was written.
    #[test]
    fn a_file_is_written_into_one_buffer_that_never_grows() {
        let mut out = PackageOut::default();
        for n in 0..300 {
            out.xml_part(
                &format!("ppt/slides/slide{n}.xml"),
                "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
                b"<p:sld/>".to_vec(),
            );
        }
        out.binary("ppt/media/film.mp4", "video/mp4", vec![7u8; 3 << 20]);
        let room = out.room();
        let file = out.finish().unwrap();
        assert_eq!(file.capacity(), room);
    }
}
