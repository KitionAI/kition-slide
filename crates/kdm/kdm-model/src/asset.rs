//! References to assets the host keeps (the kit asset standard; Kit UI protocol section 7k,
//! `asset.put` and `asset.get`): a picture's, sound's, video's, embedded font's or kept package
//! part's bytes (a `Media` object) are named
//! `kition-asset:<sha256>` in the replica, never held in it. The bytes are the host's (the
//! workspace's `.kition/objects/` on the person's machine, the object store on Kition One); the
//! editor reads the ones the document needs through the host and hands them to the engine, which
//! keeps them by hash for this session only (the session's blob store), and a change carries
//! references, not bytes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use kition_kit::session::MemoryBlobs;

/// The asset bytes some session of this process holds, by hash, as long as one does: a replica
/// opened in the same process (a premise plan's copy, a replica opened beside its file, a file
/// reopened) finds them here before the editor hands them over, as it would in the host's store.
fn held() -> &'static Mutex<HashMap<String, Weak<[u8]>>> {
    static HELD: OnceLock<Mutex<HashMap<String, Weak<[u8]>>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// Notes the bytes `blobs` holds as held by this process (while some session keeps them).
pub(crate) fn remember(blobs: &MemoryBlobs) {
    let Ok(mut held) = held().lock() else { return };
    held.retain(|_, bytes| bytes.strong_count() > 0);
    for (hash, bytes) in &blobs.0 {
        if !held.contains_key(hash) {
            held.insert(hash.clone(), Arc::downgrade(bytes));
        }
    }
}

/// The bytes of the asset `hash`, when some session of this process still holds them.
pub(crate) fn recall(hash: &str) -> Option<Arc<[u8]>> {
    held().lock().ok()?.get(hash)?.upgrade()
}

/// The prefix of a reference to an asset the host keeps.
pub const ASSET_REF_PREFIX: &str = "kition-asset:";

/// Whether `hash` is a SHA-256 as the host names assets: 64 lower-case hexadecimal characters.
pub fn is_asset_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The reference that names the asset `hash`: `kition-asset:<hash>`.
pub fn asset_ref(hash: &str) -> String {
    format!("{ASSET_REF_PREFIX}{hash}")
}

/// The hash a reference names, when it names one.
pub fn asset_hash_of(reference: &str) -> Option<&str> {
    reference.strip_prefix(ASSET_REF_PREFIX).filter(|hash| is_asset_hash(hash))
}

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
}
