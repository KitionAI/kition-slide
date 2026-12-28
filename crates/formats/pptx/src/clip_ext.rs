//! How long a clip is and how large its picture, which Kition reads from the sound or film when it is
//! inserted and a `.pptx` has no place for: in the extension list beside the clip (`p14:media`)
//! under Kition's own URI, which other programs skip. It names the size of the bytes it was read
//! from, so a clip whose sound or film another program replaced is read without it. A file without
//! it has a clip of unknown length, as before.

use kition_slide_model::MediaClip;

use crate::xml::{A, El, W};

const URI: &str = "https://kition.ai/ns/slide/clip/1";

/// Whether there is anything to write of `clip`.
pub(crate) fn any(clip: &MediaClip) -> bool {
    clip.duration_ms > 0 || clip.width > 0 || clip.height > 0
}

/// Writes the extension of a clip whose sound or film is `bytes` long.
pub(crate) fn write(w: &mut W, clip: &MediaClip, bytes: usize) {
    if !any(clip) {
        return;
    }
    w.open("p:ext", A::new().a("uri", URI));
    w.empty(
        "k:clip",
        A::new()
            .a("xmlns:k", URI)
            .a("bytes", bytes)
            .o("duration", (clip.duration_ms > 0).then_some(clip.duration_ms))
            .o("width", (clip.width > 0).then_some(clip.width))
            .o("height", (clip.height > 0).then_some(clip.height)),
    );
    w.close("p:ext");
}

/// Reads the extension from a clip's extension list into `clip`, whose sound or film is `bytes` long.
pub(crate) fn read(list: Option<&El>, clip: &mut MediaClip, bytes: usize) {
    let own = list.and_then(|list| list.children_named("ext").find(|ext| ext.attr("uri") == Some(URI))).and_then(|ext| ext.child("clip"));
    let Some(own) = own.filter(|own| own.attr("bytes").and_then(|size| size.parse().ok()) == Some(bytes)) else { return };
    clip.duration_ms = own.u32("duration").unwrap_or(0);
    clip.width = own.u32("width").unwrap_or(0);
    clip.height = own.u32("height").unwrap_or(0);
}
