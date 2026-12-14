//! Kition Slide media: everything between embedded media bytes and the speakers / the screen.
//!
//! - [`probe`]: container, duration, audio channels / sample rate, video size / frame rate.
//! - [`audio::decode`]: every common audio format to interleaved f32 [`audio::Pcm`] — MP3, AAC
//!   (M4A, ADTS), ALAC, WAV, AIFF, CAF, FLAC, Ogg Vorbis, Opus (Ogg / WebM / Matroska) and the audio
//!   track of MP4/MOV/WebM videos. WMA (ASF) is recognised and probed but not decoded.
//! - [`video::VideoDecoder`]: H.264, HEVC, VP9 and AV1 in MP4/MOV and WebM/Matroska to RGBA
//!   [`video::Frame`]s (the shared Kition SDK decoders); [`video::poster_png`].
//! - [`clip::ClipParams`]: trim, fade in/out and volume.
//! - [`player::Player`]: the playback mixer and clock the UI host drives, over an
//!   [`player::AudioOut`] it injects (none on the web or in tests, where the clock runs on wall
//!   time); [`feed::VideoFeed`] decodes video ahead of that clock.
//!
//! Layer L2 uses the SDK playback crate without any model or UI dependency. Builds for
//! `wasm32-unknown-unknown` (no threads there: decoding runs inline).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod clip;
pub mod feed;
pub mod player;

pub use clip::ClipParams;
pub use feed::VideoFeed;
pub use kition_media_playback::{
    AudioInfo, Bytes, Container, Frame, MediaError, MediaInfo, Pcm, Result, VideoDecoder, VideoInfo, audio, poster_frame, poster_png, probe, video,
};
pub use player::{AudioOut, PlayState, Player, VoiceSpec, VoiceStatus};

/// Worker threads are available (not on wasm32).
pub(crate) const THREADS: bool = !cfg!(target_arch = "wasm32");

#[cfg(test)]
use kition_media_playback::ASF_HEADER;
#[cfg(test)]
#[path = "audio.rs"]
mod audio_checks;
#[cfg(test)]
mod yuv;
