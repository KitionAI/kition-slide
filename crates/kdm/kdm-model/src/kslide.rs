//! The `.kslide` file as a KDM state (S2, owner 2026-12-03): the file holds the slides' **content**
//! (`content.json`, the KDM content encoding: the state and nothing else, no history, rule M16b)
//! and their document id (`meta.json`), media as references to the host's assets. [`read`] opens
//! it as the same document (same docId, same object ids); [`write`] writes a KDM state's content.
//! The container itself is `kition-slide-kslide`'s (kition-sdk's `kition-container`, bytes only).

use kition_kit::kdm::{ActorId, KDM_VERSION, KdmError, KdmState};
use kition_kit::session::{KitError, KitModel, Result};
use kition_slide_kslide::{self as kslide, Container, Meta};
use kition_slide_model::SlideFile;

use crate::{MemoryBlobs, SlideModel};

/// The kit a `.kslide` file is for.
const KIT: &str = "kit.slide";

/// Whether `bytes` start like a `.kslide` file (a ZIP whose first entry is its stored `mimetype`).
pub fn is_kslide(bytes: &[u8]) -> bool {
    kslide::is_container(bytes)
}

/// A `.kslide` file, read: its content (KDM content) and the entries this build does not know.
pub struct KslideFile {
    pub content: Vec<u8>,
    pub extra: Vec<(String, Vec<u8>)>,
}

fn container_error(error: kslide::ContainerError) -> KitError {
    KitError::new(error.to_string())
}

/// Why content does not load: `too-new: …`, `not-a-slide: …` or `damaged: …`.
fn load_error(error: KdmError) -> KitError {
    match error {
        KdmError::NewerSchema { .. } => KitError::new(format!("too-new: {error}")),
        KdmError::Schema(_) => KitError::new(format!("not-a-slide: {error}")),
        other => KitError::new(format!("damaged: {other}")),
    }
}

/// A file's content loaded as a KDM state of `actor`; a host's snapshot there is damage (KDM C10).
fn load_content(content: &[u8], actor: ActorId) -> Result<KdmState> {
    KdmState::load_content(SlideModel::schema(), content, actor).map_err(load_error)
}

/// Reads a `.kslide` file: refuses (`not-a-slide: …`, `damaged: …`, `too-new: …`) what is not
/// one, and a file whose `meta.json` names another document than its content holds.
pub fn read(bytes: &[u8]) -> Result<KslideFile> {
    let parts = kslide::read(bytes).map_err(container_error)?;
    let kdm_state = load_content(&parts.content, ActorId::random())?;
    let doc_id = kdm_state.doc_id().to_string();
    if parts.meta.doc_id != doc_id {
        return Err(KitError::new(format!("damaged: meta.json names document {}, the content {doc_id}", parts.meta.doc_id)));
    }
    Ok(KslideFile { content: parts.content, extra: parts.extra })
}

/// The KDM state a `.kslide` file opens as, for `actor`.
pub fn open(bytes: &[u8], actor: ActorId) -> Result<KdmState> {
    load_content(&read(bytes)?.content, actor)
}

/// The slides a `.kslide` file holds, as the engine models them, carrying the file's document id
/// (a KDM state made for them is that document). Media reads as empty bytes until the editor hands
/// them over, unless the file packs them ([`packed_media`]) or some session of this process holds
/// them (`crate::asset`).
pub fn decode(bytes: &[u8]) -> Result<SlideFile> {
    let file = read(bytes)?;
    let session = crate::SlideSession::open_snapshot(&file.content, packed_media(&file.extra))?;
    let mut slide_file = session.slide_file().clone();
    slide_file.doc_id = Some(session.doc_id().to_string());
    Ok(slide_file)
}

/// The `.kslide` file holding `kdm_state`'s content, with `extra` (entries a file it was opened from
/// had and this build does not know) written back. The same state gives the same bytes.
pub fn write(kdm_state: &KdmState, extra: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let meta = Meta {
        kit: KIT.into(),
        kdm: KDM_VERSION,
        schema_version: crate::SCHEMA_VERSION,
        doc_id: kdm_state.doc_id().to_string(),
        ..Default::default()
    };
    let content = kdm_state.content_snapshot()?;
    kslide::write(&Container { meta, content, extra: extra.to_vec() }).map_err(container_error)
}

/// The `.kslide` file of slides that have no KDM state yet: one made for them now (under the document
/// id they carry, else a new one).
pub fn encode(slide_file: &SlideFile) -> Result<Vec<u8>> {
    encode_with(slide_file, &[])
}

/// [`encode`] with `extra` (entries the file it was opened from had and this build does not know, the
/// media it packs among them) written back, as [`write`] writes them.
pub fn encode_with(slide_file: &SlideFile, extra: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    // The file names its media; the slides hold their bytes (`crate::asset`).
    crate::asset::remember_media(slide_file);
    let session = crate::SlideSession::create(slide_file)?;
    write(session.kdm_state(), extra)
}

/// Where [`encode_with_media`] keeps media bytes: entries this build does not know otherwise.
const KEPT_MEDIA: &str = "assets/";

/// [`encode`] with the media bytes kept beside the content (`assets/<sha256>`): for a copy only
/// this engine reads back, with no host to keep the assets (an AutoRecover entry).
pub fn encode_with_media(slide_file: &SlideFile) -> Result<Vec<u8>> {
    let session = crate::SlideSession::create(slide_file)?;
    let mut extra: Vec<(String, Vec<u8>)> = session.blobs().0.iter().map(|(hash, bytes)| (format!("{KEPT_MEDIA}{hash}"), bytes.to_vec())).collect();
    extra.sort();
    write(session.kdm_state(), &extra)
}

/// `bytes` (a `.kslide` file) with `media` packed beside its content (`assets/<sha256>`, as
/// [`encode_with_media`] packs them), so the file shows its media with no host to keep the
/// assets; empty items and entries the file already has are left out.
pub fn with_packed_media(bytes: &[u8], media: &[&[u8]]) -> Result<Vec<u8>> {
    let mut container = kslide::read(bytes).map_err(container_error)?;
    for data in media.iter().filter(|data| !data.is_empty()) {
        let name = format!("{KEPT_MEDIA}{}", kition_kit::session::sha256_hex(data));
        if !container.extra.iter().any(|(known, _)| *known == name) {
            container.extra.push((name, data.to_vec()));
        }
    }
    container.extra.sort();
    kslide::write(&container).map_err(container_error)
}

/// The media bytes a file packs beside its content (`assets/<sha256>`, [`encode_with_media`]; a
/// copy packed with its assets), by hash; entries whose bytes are not their hash's are left out.
pub fn packed_media(extra: &[(String, Vec<u8>)]) -> MemoryBlobs {
    let mut blobs = MemoryBlobs::default();
    for (name, data) in extra {
        if let Some(hash) = name.strip_prefix(KEPT_MEDIA).filter(|hash| crate::asset::is_asset_hash(hash))
            && kition_kit::session::sha256_hex(data) == hash
        {
            blobs.0.insert(hash.to_owned(), data.clone().into());
        }
    }
    blobs
}

/// The hashes a file's packed media ([`packed_media`]) are named by.
pub fn packed_names(extra: &[(String, Vec<u8>)]) -> impl Iterator<Item = &str> {
    extra.iter().filter_map(|(name, _)| name.strip_prefix(KEPT_MEDIA))
}

/// `bytes` (a `.kslide` file) holding the document `snapshot` holds instead of its own
/// (`file.fork`): its content and `meta.json`'s docId the snapshot's; unknown entries kept.
pub fn replace_kdm_state(bytes: &[u8], snapshot: &[u8]) -> Result<Vec<u8>> {
    let parts = kslide::read(bytes).map_err(container_error)?;
    let kdm_state = KdmState::load(SlideModel::schema(), snapshot, ActorId::random()).map_err(load_error)?;
    write(&kdm_state, &parts.extra)
}
