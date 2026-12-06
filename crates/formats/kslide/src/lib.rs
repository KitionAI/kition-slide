#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! The `.kslide` file, Kition Slide's own format: the Kition document file of `KitModel` M25 to
//! M27, read and written by kition-sdk's `kition-container` for this kit's format ([`SLIDE`]). A
//! ZIP whose entries are, in this order,
//!
//! | Entry | Compression | Content |
//! | --- | --- | --- |
//! | `mimetype` | STORE, first, no extra field | the ASCII bytes `application/vnd.kition.slide+zip` |
//! | `meta.json` | DEFLATE | [`Meta`] |
//! | `content.json` | DEFLATE (level 6) | the slides' content: the KDM content encoding (kition-sdk data model 7.4), its state and nothing else |
//!
//! The file holds no media bytes: a picture, sound, video, embedded font or kept package part is a
//! reference to an asset the host keeps (`kition-asset:<sha256>`, `KitModel` M30), and a copy sent
//! to someone else is packed with its assets by the host. The file holds no history (kition-sdk
//! data model 7.3, rule M16b): no change log, no deleted content, no person's or agent's origin.
//! The history lives in the host's history store. Any other entry with a safe name is kept byte for
//! byte and written back ([`Container::extra`]). This crate knows bytes only: what `content.json`
//! holds is the KDM's business (`kdm-model` opens it).
//!
//! The reader refuses, opening nothing and never panicking, by name: `not-a-slide`
//! ([`ContainerError::NotOurs`]: no `mimetype` first entry naming the slides' media type, or a
//! `meta.json` naming another format), `damaged` ([`ContainerError::Damaged`]: a missing part, an
//! unsafe or duplicate entry name, encryption, ZIP64, a limit broken) and `too-new`
//! ([`ContainerError::TooNew`]: a newer `formatVersion`).

pub use kition_container::{Container, ContainerError, FORMAT_VERSION, Format, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_META_RATIO, MAX_TOTAL_BYTES, Meta};

/// The `.kslide` file's media type (its stored `mimetype` entry).
pub const MIME: &str = "application/vnd.kition.slide+zip";
/// `meta.json`'s `format`.
pub const FORMAT: &str = "kition.slide";

/// Kition Slide's file format.
pub const SLIDE: Format =
    Format { media_type: MIME, name: FORMAT, kit: "kit.slide", product: "Kition Slide", not_ours: "not-a-slide", too_new: "too-new" };

/// Whether `bytes` start like a `.kslide` file (a ZIP whose first entry is the stored `mimetype`
/// naming the slides' media type), without unzipping.
pub fn is_container(bytes: &[u8]) -> bool {
    SLIDE.is_container(bytes)
}

/// Reads a `.kslide` file's parts. Never writes, never panics on bad input.
pub fn read(bytes: &[u8]) -> Result<Container, ContainerError> {
    SLIDE.read(bytes)
}

/// Writes a `.kslide` file: the entries in the order of the crate docs, unknown entries last.
/// `meta.format`, `meta.formatVersion` and `meta.kit` are set here. The same parts give the same
/// bytes (no entry carries a time).
pub fn write(container: &Container) -> Result<Vec<u8>, ContainerError> {
    SLIDE.write(container)
}

#[cfg(test)]
mod tests;
