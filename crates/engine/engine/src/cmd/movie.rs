//! A finite presentation timeline. Page boundaries are rounded on the common
//! picture clock; audio uses those same boundaries, never an accumulated delay.

use std::collections::HashMap;
use std::io::Cursor;
use std::time::Duration;

use kition_media_assembly::{Mix, MovieWriter, RawFrames};
use kition_slide_media::{Bytes, ClipParams, Frame, Player, VideoDecoder, VoiceSpec, probe};
use kition_slide_model::{MediaId, ShapeId, ShapeKind, SlideFile, style, walk};
use kition_slide_render::{
    CueKind, Image, Moment, Playback, RenderOpts, ShapeState, TransitionStills, picked_transition, render_morph, render_slide_played,
    transition_moves_parts,
};
use serde_json::Value;

use super::{bad, bool_or, f64_or};
use crate::{EngineError, Result};

const RATE: u32 = 48_000;
const CMD: &str = "file.export";

fn failed(e: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("Movie export failed: {e}"))
}

struct Clip {
    shape: Option<ShapeId>,
    id: MediaId,
    data: Bytes,
    voice: VoiceSpec,
    across: bool,
    video: bool,
    hide: bool,
    rewind: bool,
    full_screen: bool,
    /// When it starts, in seconds from the page's first frame.
    at: f64,
}

impl Clip {
    fn new(doc: &SlideFile, id: MediaId, shape: Option<ShapeId>, video: bool, settings: ClipParams) -> Result<Self> {
        let item = doc.media(id).ok_or_else(|| failed(format!("missing embedded media {}", id.0)))?;
        if item.data.is_empty() || item.link.is_some() {
            return Err(failed(format!("embed {} in the presentation before exporting", item.name)));
        }
        let info = probe(&item.data).map_err(|e| failed(format!("{}: {e}", item.name)))?;
        if video && info.video.is_none() || !video && info.audio.is_none() {
            return Err(failed(format!("{} lacks the required media track", item.name)));
        }
        let voice = VoiceSpec { clip: settings, looping: false, duration: info.duration(), audio: info.audio.is_some() && settings.volume > 0.0 };
        Ok(Self { shape, id, data: item.data.clone(), voice, across: false, video, hide: false, rewind: false, full_screen: false, at: 0.0 })
    }

    fn length(&self) -> f64 {
        let (start, end) = self.voice.clip.range(self.voice.duration);
        end - start
    }
}

struct Page {
    index: usize,
    first: u32,
    end: u32,
    transition: f64,
    playback: Playback,
    steps: Vec<usize>,
    clips: Vec<Clip>,
    gifs: Vec<ShapeId>,
    skip: Vec<ShapeId>,
}

impl Page {
    fn plan(doc: &SlideFile, index: usize, fallback: f64, sound: bool) -> Result<(Self, f64)> {
        let slide = &doc.slides[index];
        let playback = if doc.show.without_animation { Playback::default() } else { Playback::new(doc, index) };
        let steps = playback.built();
        let builds = steps.iter().map(|&i| playback.steps()[i].length_ms).sum::<f64>() / 1000.0;
        let tr = slide.transition.as_ref();
        let transition = tr.filter(|t| !matches!(t.kind.as_str(), "none" | "cut")).map_or(0.0, |t| t.duration_ms as f64 / 1000.0);
        // The animations begin once the slide has come in.
        let mut hold = fallback.max(transition + builds);
        // When, in seconds from the page's first frame, the animations play what `kind` picks.
        let cues = |kind: &dyn Fn(CueKind) -> Option<MediaId>| {
            let mut at = transition;
            let mut found = Vec::new();
            for &step in &steps {
                found
                    .extend(playback.cues().iter().filter(|cue| cue.step == step).filter_map(|cue| Some((at + cue.at_ms / 1000.0, kind(cue.kind)?))));
                at += playback.steps()[step].length_ms / 1000.0;
            }
            found
        };
        let mut clips = Vec::new();
        let mut gifs = Vec::new();
        let mut skip = Vec::new();
        let mut media = Vec::new();
        let mut hidden = None;
        walk(&slide.shapes, &mut |shape, depth| {
            if hidden.is_some_and(|d| depth > d) {
                return;
            }
            hidden = shape.hidden.then_some(depth);
            if shape.hidden {
                return;
            }
            match &shape.kind {
                ShapeKind::Media(clip) => media.push((shape.id, clip)),
                ShapeKind::Picture { fill } if doc.media(style::picture_media(fill)).is_some_and(|item| item.data.starts_with(b"GIF8")) => {
                    gifs.push(shape.id)
                }
                _ => {}
            }
        });
        for (id, media) in media {
            if !media.video {
                // Audio controls are interactive editor affordances.
                skip.push(id);
                if !sound || media.volume <= 0.0 {
                    continue;
                }
            }
            let params = ClipParams::from_ms(media.trim_start_ms, media.trim_end_ms, media.fade_in_ms, media.fade_out_ms, media.volume);
            let mut clip = Clip::new(doc, media.media, Some(id), media.video, params)?;
            clip.across = media.play_across_slides;
            clip.voice.looping = media.loop_play;
            clip.hide = media.hide_while_not_playing;
            clip.rewind = media.rewind;
            clip.full_screen = media.full_screen;
            // One an animation plays waits for it.
            if !media.autoplay
                && let Some((at, _)) = cues(&|kind| (kind == CueKind::Play(id)).then_some(media.media)).first()
            {
                clip.at = *at;
            }
            if !clip.across && !clip.voice.looping && clip.length().is_finite() {
                hold = hold.max(clip.at + clip.length());
            }
            clips.push(clip);
        }
        if sound && let Some(id) = tr.and_then(|t| t.sound) {
            clips.push(Clip::new(doc, id, None, false, ClipParams::default())?);
        }
        if sound {
            for (at, id) in cues(&|kind| if let CueKind::Sound(id) = kind { Some(id) } else { None }) {
                let clip = Clip { at, ..Clip::new(doc, id, None, false, ClipParams::default())? };
                hold = hold.max(at + clip.length());
                clips.push(clip);
            }
        }
        if doc.show.use_timings
            && let Some(ms) = tr.and_then(|t| t.advance_after_ms)
        {
            hold = ms as f64 / 1000.0;
        }
        let page = Self { index, first: 0, end: 0, transition: transition.min(hold), playback, steps, clips, gifs, skip };
        Ok((page, hold))
    }

    fn moment(&self, seconds: f64) -> Moment<'_> {
        let mut ms = (seconds - self.transition) * 1000.0;
        if ms < 0.0 {
            return Moment::default();
        }
        for (n, &step) in self.steps.iter().enumerate() {
            let length = self.playback.steps()[step].length_ms;
            // What repeats until the next click goes on where none follows.
            let last = n + 1 == self.steps.len();
            if ms < length || (last && self.playback.steps()[step].loops) {
                return Moment { done: &self.steps[..n], playing: Some((step, ms)) };
            }
            ms -= length;
        }
        Moment { done: &self.steps, playing: None }
    }
}

fn soundtrack(pages: &[Page], raw: &RawFrames) -> Result<Option<Mix>> {
    if !pages.iter().any(|p| p.clips.iter().any(|c| c.voice.audio)) {
        return Ok(None);
    }
    let sample = |frame: u32| ((u64::from(frame) * u64::from(RATE) + u64::from(raw.fps / 2)) / u64::from(raw.fps)) * 2;
    let total = sample(raw.count);
    if total > u64::from(u32::MAX - 64) / 4 {
        return Err(failed("audio exceeds the WAV size limit"));
    }
    let mut pcm = Vec::<f32>::new();
    pcm.try_reserve_exact(total as usize).map_err(failed)?;
    let mut player = Player::new(None);
    let mut key = 0;
    for page in pages {
        let mut stop = Vec::new();
        let mut clips: Vec<&Clip> = page.clips.iter().filter(|c| c.voice.audio).collect();
        clips.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut from = sample(page.first) as usize;
        let last = sample(page.end) as usize;
        pcm.resize(last, 0.0);
        for c in clips {
            // What plays already, up to where this one starts.
            let at = (sample(page.first) as usize + (c.at * f64::from(RATE)).round() as usize * 2).clamp(from, last);
            if at == last && at > from {
                break;
            }
            if at > from {
                player.render(&mut pcm[from..at], 2, RATE);
                from = at;
            }
            key += 1;
            player.play(key, u64::from(c.id.0), &c.data, c.voice, None);
            if !player.wait_loaded(key, Duration::from_secs(120)) {
                return Err(failed("audio decoder timed out"));
            }
            if let Some(e) = player.status(key).and_then(|status| status.error) {
                return Err(failed(format!("slide {} audio: {e}", page.index + 1)));
            }
            if !c.across {
                stop.push(key)
            }
        }
        player.render(&mut pcm[from..last], 2, RATE);
        for key in stop {
            player.stop(key)
        }
    }
    let wav = kition_media_source::pcm::write_wav_f32(&pcm, 2, RATE);
    Ok(Some(Mix::Wav { wav: wav.into(), bitrate: None }))
}

/// Keep only the displayed picture and the next one. In a loop, reset at
/// the trimmed start so an inter-frame codec sees its reference pictures.
struct Video<'a> {
    source: &'a Clip,
    id: ShapeId,
    decoder: VideoDecoder,
    current: Option<image::RgbaImage>,
    next: Option<Frame>,
    last: f64,
}

impl<'a> Video<'a> {
    fn open(c: &'a Clip) -> Result<Self> {
        let decoder = VideoDecoder::open(c.data.clone()).map_err(failed)?;
        Ok(Self { source: c, id: c.shape.ok_or_else(|| failed("missing video shape"))?, decoder, current: None, next: None, last: f64::INFINITY })
    }

    fn picture(&mut self, elapsed: f64) -> Result<Option<&image::RgbaImage>> {
        let c = self.source;
        let elapsed = elapsed - c.at;
        if elapsed < 0.0 && c.hide {
            return Ok(None);
        }
        let elapsed = elapsed.max(0.0);
        let (start, end) = c.voice.clip.range(c.voice.duration);
        let finished = elapsed >= end - start && !c.voice.looping;
        if finished && c.hide {
            return Ok(None);
        }
        let time = if finished && c.rewind {
            start
        } else if c.voice.looping {
            start + elapsed % (end - start)
        } else {
            (start + elapsed).min(end - 1e-6)
        };
        if time < self.last {
            self.decoder.seek(time);
            self.current = None;
            self.next = self.decoder.next_frame().map_err(failed)?;
        }
        self.last = time;
        while self.next.as_ref().is_some_and(|f| self.current.is_none() || f.time <= time + 1e-6) {
            let Some(f) = self.next.take() else { break };
            self.current = image::RgbaImage::from_raw(f.width, f.height, f.rgba);
            self.next = self.decoder.next_frame().map_err(failed)?;
        }
        self.current.as_ref().map(Some).ok_or_else(|| failed("video has no decodable picture"))
    }
}

/// A page as it was left: its last picture and the state its animations left its shapes in.
struct Shown {
    index: usize,
    picture: Image,
    states: HashMap<ShapeId, ShapeState>,
}

/// The transition a page comes in with, from the one before it.
struct Coming<'a> {
    kind: &'a str,
    option: &'a str,
    old: Shown,
    stills: Option<TransitionStills>,
}

impl Coming<'_> {
    /// The frame `t` (0..1) of the way through, `page` being drawn as `now`.
    fn frame(&mut self, doc: &SlideFile, page: &Page, now: &Image, t: f64, opts: &RenderOpts) -> Image {
        let before = page.playback.states(&Moment::default());
        let was = |id: ShapeId| self.old.states.get(&id).cloned().unwrap_or_default();
        let will = |id: ShapeId| before.get(&id).cloned().unwrap_or_default();
        if self.kind == "morph" {
            return if t < 1.0 { render_morph(doc, (self.old.index, &was), (page.index, &will), t, opts) } else { now.clone() };
        }
        let stills = self.stills.get_or_insert_with(|| {
            let old = RenderOpts { state: Some(&was), ..opts.clone() };
            let new = RenderOpts { state: Some(&will), ..opts.clone() };
            TransitionStills::new(
                doc,
                (Some(self.old.index), Some(self.old.picture.clone()), &old),
                (page.index, now.clone(), &new),
                self.kind,
                self.option,
            )
        });
        if !transition_moves_parts(self.kind, self.option) {
            stills.new.pixels.clone_from(&now.pixels);
        }
        stills.frame(self.kind, self.option, t)
    }
}

fn draw(doc: &SlideFile, page: &Page, seconds: f64, opts: &RenderOpts, videos: &mut [Video]) -> Result<Image> {
    let mut frames = Vec::new();
    let mut skip = page.skip.clone();
    for video in videos {
        let id = video.id;
        let full = video.source.full_screen;
        if let Some(picture) = video.picture(seconds)? {
            if full && let Some((w, h)) = opts.size {
                let pixels = image::imageops::resize(picture, w, h, image::imageops::FilterType::Triangle).into_raw();
                return Ok(Image { width: w, height: h, pixels });
            }
            frames.push((id, picture));
        } else {
            skip.push(id);
        }
    }
    let gifs: Vec<_> = page.gifs.iter().map(|id| (*id, seconds)).collect();
    let opts = RenderOpts { gif_times: &gifs, skip: &skip, video_frames: &frames, ..opts.clone() };
    Ok(render_slide_played(doc, page.index, &page.playback, &page.moment(seconds), &opts))
}

pub(super) fn encode(doc: &SlideFile, p: &Value, pages: Option<Vec<usize>>) -> Result<Vec<u8>> {
    let hidden = bool_or(p, "includeHidden", false);
    let indices = pages.unwrap_or_else(|| (0..doc.slides.len()).filter(|&i| hidden || !doc.slides[i].hidden).collect());
    if indices.is_empty() {
        return Err(bad(CMD, "the deck has no visible slides to export"));
    }
    let fps = p["fps"].as_u64().unwrap_or(24) as u32;
    let scale = f64_or(p, "scale", 2.0);
    let size = [doc.slide_size.width, doc.slide_size.height].map(|v| ((v * scale * 0.5).round() as u32).saturating_mul(2).max(2));
    if size[0] > 8192 || size[1] > 8192 || size[0] * size[1] > 33_554_432 {
        return Err(bad(CMD, "movie frame too large, reduce scale"));
    }
    let sound = bool_or(p, "audio", true);
    let mut timeline = Vec::new();
    let mut seconds = 0.0;
    let mut count = 0u32;
    for index in indices {
        let (mut page, hold) = Page::plan(doc, index, f64_or(p, "secondsPerSlide", 5.0), sound)?;
        seconds += hold;
        if seconds * fps as f64 > u32::MAX as f64 {
            return Err(bad(CMD, "movie is too long"));
        }
        page.first = count;
        count = ((seconds * fps as f64).round() as u32).max(count.checked_add(1).ok_or_else(|| bad(CMD, "too many slides"))?);
        page.end = count;
        timeline.push(page);
    }
    let raw = RawFrames { size, fps, count, rgba: true, quality: 18 };
    let mix = if sound { soundtrack(&timeline, &raw)? } else { None };
    let mut out = Cursor::new(Vec::new());
    let mut writer = MovieWriter::new(&mut out, &raw, mix).map_err(failed)?;
    let opts = RenderOpts { scale, size: Some((size[0], size[1])), ..Default::default() };
    let mut previous: Option<Shown> = None;
    for page in &timeline {
        let mut videos = page.clips.iter().filter(|c| c.video).map(Video::open).collect::<Result<Vec<_>>>()?;
        let mut current = Image::default();
        let dynamic = !videos.is_empty() || !page.gifs.is_empty() || !page.playback.is_empty();
        let mut coming = doc.slides[page.index].transition.as_ref().zip(previous.take()).map(|(t, old)| {
            let (kind, option) = picked_transition(&t.kind, &t.option, page.index as u64);
            Coming { kind, option, old, stills: None }
        });
        for frame in page.first..page.end {
            let elapsed = (frame - page.first) as f64 / fps as f64;
            if frame == page.first || dynamic {
                current = draw(doc, page, elapsed, &opts, &mut videos)?;
            }
            match coming.as_mut().filter(|_| elapsed < page.transition) {
                Some(coming) => {
                    let progress = ((elapsed + 1.0 / fps as f64) / page.transition).min(1.0);
                    writer.push(&coming.frame(doc, page, &current, progress, &opts).pixels).map_err(failed)?;
                }
                None => writer.push(&current.pixels).map_err(failed)?,
            }
        }
        let states = page.playback.states(&Moment { done: &page.steps, playing: None });
        previous = Some(Shown { index: page.index, picture: current, states });
    }
    writer.finish().map_err(failed)?;
    Ok(out.into_inner())
}
