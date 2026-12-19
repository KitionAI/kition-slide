//! References to assets the host keeps (the kit asset standard; Kit UI protocol section 7k,
//! `asset.put` and `asset.get`): a picture's, sound's, video's, embedded font's or kept package
//! part's bytes (a `Media` object) are named by an asset reference
//! (`{"asset":"kition-asset:<sha256>","mime":…,"name"?:…}`, kition-kdm's [`AssetRef`]) in the
//! KDM state, never held in it. The bytes are the host's (the
//! workspace's `.kition/objects/` on the person's machine, the object store on Kition One); the
//! editor reads the ones the document needs through the host and hands them to the engine, which
//! keeps them by hash for this session only (the session's blob store), and a change carries
//! references, not bytes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use kition_kit::session::MemoryBlobs;

/// Bytes some session or slide file of this process holds, without keeping them alive.
enum Held {
    Blob(Weak<[u8]>),
    Media(Weak<Vec<u8>>),
}

impl Held {
    fn alive(&self) -> bool {
        match self {
            Self::Blob(bytes) => bytes.strong_count() > 0,
            Self::Media(bytes) => bytes.strong_count() > 0,
        }
    }

    /// Whether `self` and `other` watch the same bytes.
    fn same(&self, other: &Held) -> bool {
        match (self, other) {
            (Self::Blob(a), Self::Blob(b)) => a.ptr_eq(b),
            (Self::Media(a), Self::Media(b)) => a.ptr_eq(b),
            _ => false,
        }
    }

    fn get(&self) -> Option<Arc<[u8]>> {
        match self {
            Self::Blob(bytes) => bytes.upgrade(),
            Self::Media(bytes) => bytes.upgrade().map(|bytes| Arc::from(bytes.as_slice())),
        }
    }
}

/// The asset bytes some session or slide file of this process holds, by hash, as long as one
/// does: a KDM state opened in the same process (a premise plan's copy, a KDM state opened beside its
/// file, a `.kslide` reopened) finds them here before the editor hands them over, as it would in
/// the host's store. Every holder of a hash is noted: two sessions or files may hold the same
/// bytes, and the bytes stay found while either does.
fn held() -> &'static Mutex<HashMap<String, Vec<Held>>> {
    static HELD: OnceLock<Mutex<HashMap<String, Vec<Held>>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

fn note(hash: &str, bytes: impl FnOnce() -> Held) {
    let Ok(mut held) = held().lock() else { return };
    held.retain(|_, holders| {
        holders.retain(Held::alive);
        !holders.is_empty()
    });
    let bytes = bytes();
    let holders = held.entry(hash.to_owned()).or_default();
    if !holders.iter().any(|holder| holder.same(&bytes)) {
        holders.push(bytes);
    }
}

/// Notes the bytes `blobs` holds as held by this process (while some session keeps them).
pub(crate) fn remember(blobs: &MemoryBlobs) {
    for (hash, bytes) in &blobs.0 {
        note(hash, || Held::Blob(Arc::downgrade(bytes)));
    }
}

/// Notes the media bytes `slide_file` holds as held by this process (while it, or a copy, keeps
/// them).
pub fn remember_media(slide_file: &kition_slide_model::SlideFile) {
    for media in slide_file.media.iter().filter(|media| !media.data.is_empty()) {
        note(&kition_kit::session::sha256_hex(&media.data), || Held::Media(Arc::downgrade(&media.data)));
    }
}

/// The bytes of the asset `hash`, when some session or slide file of this process still holds
/// them.
pub(crate) fn recall(hash: &str) -> Option<Arc<[u8]>> {
    held().lock().ok()?.get(hash)?.iter().find_map(Held::get)
}

/// The asset reference and its address helpers are kition-kdm's (`KitModel` M30): one form in
/// every kit.
pub use kition_kit::kdm::asset::{ASSET_REF_PREFIX, AssetRef, asset_hash_of, asset_ref, is_asset_hash};

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn references_name_a_lower_case_sha256() {
        assert_eq!(asset_hash_of(&asset_ref(HASH)), Some(HASH));
        assert_eq!(asset_hash_of("kition-asset:abc"), None);
        assert_eq!(asset_hash_of(&format!("kition-asset:{}", HASH.to_uppercase())), None);
        assert_eq!(asset_hash_of(HASH), None, "a bare hash is not a reference");
    }

    /// Two slide files holding the same bytes: when the first is dropped, the second's are still
    /// found (only the first holder used to be noted, and the bytes were lost with it).
    #[test]
    fn bytes_are_found_while_any_holder_keeps_them() {
        let bytes = b"bytes_are_found_while_any_holder_keeps_them".to_vec();
        let hash = kition_kit::session::sha256_hex(&bytes);
        let mut first = kition_slide_model::SlideFile::default();
        first.add_media("a.png", "image/png", bytes.clone());
        remember_media(&first);
        let mut second = kition_slide_model::SlideFile::default();
        second.add_media("b.png", "image/png", bytes.clone());
        remember_media(&second);
        drop(first);
        assert_eq!(recall(&hash).as_deref(), Some(bytes.as_slice()));
        drop(second);
        assert_eq!(recall(&hash), None);
    }
}
