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
use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use kition_kit::session::{BlobSink, BlobSource, sha256_hex};
use kition_slide_model::SlideFile;
use sha2::{Digest, Sha256};

/// The bytes of one asset, shared with the slide file that shows them: a large presentation is its
/// pictures and videos, so they are in memory once, whoever holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaBytes(Arc<Vec<u8>>);

impl MediaBytes {
    /// The bytes as a media item holds them.
    pub fn shared(&self) -> &Arc<Vec<u8>> {
        &self.0
    }
}

impl Deref for MediaBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for MediaBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self(Arc::new(bytes))
    }
}

impl From<Arc<Vec<u8>>> for MediaBytes {
    fn from(bytes: Arc<Vec<u8>>) -> Self {
        Self(bytes)
    }
}

/// A session's blob store, an implementation of kition-kit's [`BlobSource`] and [`BlobSink`] that
/// shares the bytes of the media items written to it ([`MediaBytes`]). kition-kit's own
/// `MemoryBlobs` keeps a copy of every item: the whole presentation once more.
#[derive(Clone, Debug, Default)]
pub struct MemoryBlobs(pub HashMap<String, MediaBytes>);

impl From<kition_kit::session::MemoryBlobs> for MemoryBlobs {
    fn from(blobs: kition_kit::session::MemoryBlobs) -> Self {
        Self(blobs.0.into_iter().map(|(hash, bytes)| (hash, bytes.to_vec().into())).collect())
    }
}

impl BlobSource for MemoryBlobs {
    fn get(&self, hash: &str) -> Option<Arc<[u8]>> {
        self.0.get(hash).map(|bytes| Arc::from(&bytes[..]))
    }
}

impl BlobSink for MemoryBlobs {
    fn put(&mut self, bytes: &[u8], mime: &str) -> AssetRef {
        let (hash, shared) = match find(bytes) {
            Some((hash, held)) => (hash, held),
            None => (sha256_hex(bytes), bytes.to_vec().into()),
        };
        let reference = AssetRef::new(&hash, mime).with_size(bytes.len() as u64);
        self.0.entry(hash).or_insert(shared);
        reference
    }
}

/// The asset bytes some session or slide file of this process holds, as long as one does, without
/// keeping them alive: a KDM state opened in the same process (a premise plan's copy, a KDM state
/// opened beside its file, a `.kslide` reopened) finds them here before the editor hands them over,
/// as it would in the host's store. Every holder of a hash is noted: two sessions or files may hold
/// the same bytes, and the bytes stay found while either does.
#[derive(Default)]
struct Held {
    by_hash: HashMap<String, Vec<Weak<Vec<u8>>>>,
    /// The hash of bytes by where they are, so the same bytes are hashed once.
    by_address: HashMap<usize, (Weak<Vec<u8>>, String)>,
    /// The assets media items wait for, by where the empty bytes in their place are ([`awaiting`]).
    awaited: HashMap<usize, (Weak<Vec<u8>>, AssetRef)>,
    /// The bytes [`hash_ahead`] is in the middle of.
    begun: Option<Begun>,
}

/// Bytes hashed as far as `at`.
struct Begun {
    bytes: Weak<Vec<u8>>,
    at: usize,
    hasher: Sha256,
}

fn held() -> &'static Mutex<Held> {
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

fn alive(bytes: &Weak<Vec<u8>>) -> bool {
    bytes.strong_count() > 0
}

/// Notes `bytes`, whose hash is `hash`, as held by this process (while someone keeps them).
fn note(hash: &str, bytes: &Arc<Vec<u8>>) {
    let Ok(mut held) = held().lock() else { return };
    if held.by_address.get(&(bytes.as_ptr() as usize)).is_some_and(|(known, _)| std::ptr::eq(known.as_ptr(), Arc::as_ptr(bytes))) {
        return;
    }
    held.by_address.retain(|_, (holder, _)| alive(holder));
    held.by_hash.retain(|_, holders| {
        holders.retain(alive);
        !holders.is_empty()
    });
    held.by_address.insert(bytes.as_ptr() as usize, (Arc::downgrade(bytes), hash.to_owned()));
    held.by_hash.entry(hash.to_owned()).or_default().push(Arc::downgrade(bytes));
}

/// The noted bytes that `bytes` are (the same memory, not equal bytes), with their hash.
fn find(bytes: &[u8]) -> Option<(String, MediaBytes)> {
    let held = held().lock().ok()?;
    let (known, hash) = held.by_address.get(&(bytes.as_ptr() as usize))?;
    let known = known.upgrade().filter(|known| std::ptr::eq(known.as_slice(), bytes))?;
    Some((hash.clone(), known.into()))
}

/// The SHA-256 of a media item's bytes, worked out once for as long as they are held: hashing a
/// large presentation's media takes seconds.
pub fn hash_of(bytes: &Arc<Vec<u8>>) -> String {
    match find(bytes) {
        Some((hash, _)) => hash,
        None => hash_some(bytes, usize::MAX).unwrap_or_default(),
    }
}

/// Hashes at most `most` more bytes of `bytes`, from where the last call on them stopped; answers
/// their hash, then noted, once it reached the end.
fn hash_some(bytes: &Arc<Vec<u8>>, most: usize) -> Option<String> {
    let begun = held().lock().ok().and_then(|mut held| held.begun.take_if(|begun| std::ptr::eq(begun.bytes.as_ptr(), Arc::as_ptr(bytes))));
    let mut begun = begun.unwrap_or_else(|| Begun { bytes: Arc::downgrade(bytes), at: 0, hasher: Sha256::new() });
    let next = &bytes[begun.at.min(bytes.len())..begun.at.saturating_add(most).min(bytes.len())];
    begun.hasher.update(next);
    #[cfg(test)]
    tests::HASHED.with(|hashed| hashed.set(hashed.get() + next.len()));
    begun.at += next.len();
    if begun.at < bytes.len() {
        if let Ok(mut held) = held().lock() {
            held.begun = Some(begun);
        }
        return None;
    }
    let hash = begun.hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    note(&hash, bytes);
    Some(hash)
}

/// Hashes at most `most` bytes of the media of `slide_file` that is not hashed yet, so the first
/// change does not have to do it all at once; answers whether there is more.
pub fn hash_ahead(slide_file: &SlideFile, most: usize) -> bool {
    let mut left = most;
    for media in slide_file.media.iter().filter(|media| !media.data.is_empty()) {
        if find(&media.data).is_some() {
            continue;
        }
        if left == 0 || hash_some(&media.data, left).is_none() {
            return true;
        }
        left = left.saturating_sub(media.data.len());
    }
    false
}

/// Notes the bytes `blobs` holds as held by this process (while some session keeps them).
pub(crate) fn remember(blobs: &MemoryBlobs) {
    for (hash, bytes) in &blobs.0 {
        note(hash, bytes.shared());
    }
}

/// Notes the media bytes `slide_file` holds as held by this process (while it, or a copy, keeps
/// them).
pub fn remember_media(slide_file: &SlideFile) {
    for media in slide_file.media.iter().filter(|media| !media.data.is_empty()) {
        hash_of(&media.data);
    }
}

/// The bytes of the asset `hash`, when some session or slide file of this process still holds
/// them.
pub(crate) fn recall(hash: &str) -> Option<MediaBytes> {
    held().lock().ok()?.by_hash.get(hash)?.iter().find_map(Weak::upgrade).map(MediaBytes::from)
}

/// The bytes of a media item whose asset `reference` names are not here yet: empty, and known by
/// where they are as that asset's, so a copy of the item, one pasted into another presentation
/// too, is written as the same asset and gets the bytes once they come.
pub fn awaiting(reference: &AssetRef) -> Arc<Vec<u8>> {
    let place = Arc::new(Vec::new());
    if let Ok(mut held) = held().lock() {
        held.awaited.retain(|_, (holder, _)| alive(holder));
        held.awaited.insert(Arc::as_ptr(&place) as usize, (Arc::downgrade(&place), reference.clone()));
    }
    place
}

/// The asset the empty `data` of a media item is in the place of ([`awaiting`]); `None` for a media
/// item's own bytes, and for one that names no asset.
pub(crate) fn awaited(data: &Arc<Vec<u8>>) -> Option<AssetRef> {
    if !data.is_empty() {
        return None;
    }
    let held = held().lock().ok()?;
    let (place, reference) = held.awaited.get(&(Arc::as_ptr(data) as usize))?;
    std::ptr::eq(place.as_ptr(), Arc::as_ptr(data)).then(|| reference.clone())
}

/// The hash of the asset the empty `data` of a media item waits for; `None` when it waits for none.
pub fn awaited_hash(data: &Arc<Vec<u8>>) -> Option<String> {
    awaited(data)?.hash().map(str::to_owned)
}

/// The hash of the asset a media item's `data` is, here or waited for; `None` when it names none.
pub fn asset_of(data: &Arc<Vec<u8>>) -> Option<String> {
    if data.is_empty() { awaited_hash(data) } else { Some(hash_of(data)) }
}

/// Whether two media items hold the same bytes, or wait for the same ones ([`awaiting`]).
pub fn same_bytes(a: &Arc<Vec<u8>>, b: &Arc<Vec<u8>>) -> bool {
    Arc::ptr_eq(a, b) || (a == b && awaited_hash(a) == awaited_hash(b))
}

/// Whether a media item that held `old` holds other bytes with `new`: two whose bytes are not here
/// are both empty, and the assets they wait for tell them apart. Empty bytes that wait for none
/// say nothing against it (a file written without them).
pub fn other_bytes(old: &Arc<Vec<u8>>, new: &Arc<Vec<u8>>) -> bool {
    !Arc::ptr_eq(old, new) && (old != new || awaited_hash(new).is_some_and(|named| awaited_hash(old).as_ref() != Some(&named)))
}

/// The bytes `data` waits for, when they have come to some session of this process since.
pub fn come_since(data: &Arc<Vec<u8>>) -> Option<Arc<Vec<u8>>> {
    recall(&awaited_hash(data)?).map(|bytes| bytes.0)
}

/// The asset reference and its address helpers are kition-kdm's (`KitModel` M30): one form in
/// every kit.
pub use kition_kit::kdm::asset::{ASSET_REF_PREFIX, AssetRef, asset_hash_of, asset_ref, is_asset_hash};

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// The bytes this thread hashed.
        pub(super) static HASHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn references_name_a_lower_case_sha256() {
        assert_eq!(asset_hash_of(&asset_ref(HASH)), Some(HASH));
        assert_eq!(asset_hash_of("kition-asset:abc"), None);
        assert_eq!(asset_hash_of(&format!("kition-asset:{}", HASH.to_uppercase())), None);
        assert_eq!(asset_hash_of(HASH), None, "a bare hash is not a reference");
    }

    /// A media item whose bytes are not here names its asset wherever it is copied, and no other
    /// empty one does.
    #[test]
    fn empty_bytes_name_the_asset_they_wait_for() {
        let bytes = b"empty_bytes_name_the_asset_they_wait_for".to_vec();
        let reference = AssetRef::of_bytes(&bytes, "image/png");
        let place = awaiting(&reference);
        let copy = Arc::clone(&place);
        drop(place);
        assert_eq!(awaited(&copy), Some(reference.clone()));
        assert_eq!(awaited(&Arc::new(Vec::new())), None);
        assert_eq!(come_since(&copy), None);
        let (again, other) = (awaiting(&reference), awaiting(&AssetRef::of_bytes(b"others", "image/png")));
        assert!(!other_bytes(&copy, &again) && other_bytes(&copy, &other), "told apart by the asset they wait for");
        assert!(!other_bytes(&copy, &Arc::new(Vec::new())) && other_bytes(&Arc::new(Vec::new()), &copy));
        let mut file = kition_slide_model::SlideFile::default();
        file.add_media("a.png", "image/png", bytes.clone());
        remember_media(&file);
        assert_eq!(come_since(&copy).as_deref(), Some(&bytes));
        assert_eq!(awaited(&file.media[0].data), None);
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

    /// The first key typed in a large presentation waited seconds: its media was hashed twice and
    /// copied into the session. Hashed ahead in steps, it is not hashed again, nor copied.
    #[test]
    fn media_hashed_ahead_is_neither_hashed_again_nor_copied_by_the_first_change() {
        let mut file = kition_slide_model::defaults::new_slide_file(None);
        for (name, byte) in [("one.mp4", 1), ("two.mp4", 2)] {
            file.add_media(name, "video/mp4", vec![byte; 1000]);
        }
        let hashed = || HASHED.with(std::cell::Cell::get);
        let mut steps = 0;
        let mut before = hashed();
        let began = before;
        while hash_ahead(&file, 300) {
            assert!(hashed() - before <= 300, "one step hashes no more than it was given");
            before = hashed();
            steps += 1;
            assert!(steps < 20, "it comes to an end");
        }
        assert_eq!(hashed() - began, 2000, "every byte once");

        let mut session = crate::SlideSession::create(&file).unwrap();
        let mut after = session.slide_file().clone();
        Arc::make_mut(&mut after.slides[0]).name = "Renamed".into();
        session.record(&kition_kit::kdm::Origin::person("a"), &after).unwrap();
        assert_eq!(hashed() - began, 2000, "the first change hashes none of it");
        for media in &file.media {
            let kept = &session.blobs().0[&hash_of(&media.data)];
            assert!(Arc::ptr_eq(kept.shared(), &media.data), "{} is in memory once", media.name);
        }
    }
}
