//! A finite presentation timeline. Page boundaries are rounded on the common
//! picture clock; audio uses those same boundaries, never an accumulated delay.

use std::collections::HashMap;
use std::io::Cursor;
use std::time::Duration;

use kition_media_assembly::{Mix, MovieWriter, RawFrames};
use kition_slide_media::{Bytes, ClipParams, Frame, Player, VideoDecoder, VoiceSpec, probe};
use kition_slide_model::{MediaId, ShapeId, ShapeKind, SlideFile, style, walk};
use kition_slide_render::{
    CueKind, Image, Moment, Playback, RenderOpts, ShapeState, Step, TransitionStills, picked_transition, render_morph, render_slide,
    transition_moves_parts,
};
use serde_json::Value;

use super::{bad, bool_or, f64_or};
use crate::motion::{hide, resting};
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
    /// The stretches of its page it plays in, in order.
    runs: Vec<Run>,
}

/// A stretch a clip plays in, in seconds from its page's first frame: from `at`, where the clip is
/// `from` seconds into its played range, until `until`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    at: f64,
    from: f64,
    until: f64,
    then: Then,
}

/// What ends a [`Run`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// The clip's own end.
    Ended,
    Paused,
    Stopped,
}

/// Where a clip is at a moment of its page.
enum Place {
    /// At its start: it has not begun, or was stopped.
    Ready,
    /// So many seconds into its played range, playing or paused there.
    Within(f64),
    Ended,
}

/// How far into a clip `length` seconds long a run is, `after` seconds after it began.
fn within(run: &Run, after: f64, length: f64, looping: bool) -> f64 {
    let at = run.from + after;
    if looping && length.is_finite() { at % length } else { at }
}

/// The stretches a clip plays in that starts by itself at `start` and is then played, paused or
/// stopped at the times of `cues`, as the slide show does it: a pause plays again what it finds
/// paused, and a clip that came to its end or was stopped starts anew.
fn runs(start: Option<f64>, cues: &[(f64, CueKind)], length: f64, looping: bool) -> Vec<Run> {
    let begin = |at: f64, from: f64| Run { at, from, until: if looping { f64::INFINITY } else { at + length - from }, then: Then::Ended };
    let mut out: Vec<Run> = start.map(|at| begin(at, 0.0)).into_iter().collect();
    for &(at, kind) in cues {
        let last = out.last_mut();
        let playing = last.as_ref().is_some_and(|run| at < run.until);
        match (kind, last) {
            (CueKind::Play(_), _) if playing => {}
            (CueKind::Pause(_), Some(run)) if playing => (run.until, run.then) = (at, Then::Paused),
            (CueKind::Play(_) | CueKind::Pause(_), last) => {
                let from = last.filter(|run| run.then == Then::Paused).map_or(0.0, |run| within(run, run.until - run.at, length, looping));
                out.push(begin(at, from));
            }
            (CueKind::Stop(_), Some(run)) if playing => (run.until, run.then) = (at, Then::Stopped),
            (CueKind::Stop(_), Some(run)) if run.then == Then::Paused => run.then = Then::Stopped,
            _ => {}
        }
    }
    out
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
        Ok(Self { shape, id, data: item.data.clone(), voice, across: false, video, hide: false, rewind: false, full_screen: false, runs: Vec::new() })
    }

    /// This clip, a sound played once from `at`.
    fn once(self, at: f64) -> Self {
        Self { runs: runs(Some(at), &[], self.length(), false), ..self }
    }

    fn length(&self) -> f64 {
        let (start, end) = self.voice.clip.range(self.voice.duration);
        end - start
    }

    /// Where it is `elapsed` seconds into its page.
    fn place(&self, elapsed: f64) -> Place {
        let Some(run) = self.runs.iter().rev().find(|run| run.at <= elapsed + 1e-9) else { return Place::Ready };
        let after = |seconds: f64| Place::Within(within(run, seconds.max(0.0), self.length(), self.voice.looping));
        match run.then {
            _ if elapsed < run.until => after(elapsed - run.at),
            Then::Paused => after(run.until - run.at),
            Then::Stopped => Place::Ready,
            Then::Ended => Place::Ended,
        }
    }
}

struct Page {
    index: usize,
    first: u32,
    end: u32,
    transition: f64,
    playback: Playback,
    steps: Vec<usize>,
    /// When each of `steps` starts, in milliseconds from when the slide is in.
    starts: Vec<f64>,
    clips: Vec<Clip>,
    gifs: Vec<ShapeId>,
    /// The audio's icons: what a person clicks on, not a picture of the film.
    icons: Vec<ShapeId>,
    /// What shows only while it plays, never during a transition.
    resting: Vec<ShapeId>,
}

impl Page {
    fn plan(doc: &SlideFile, index: usize, fallback: f64, sound: bool) -> Result<(Self, f64)> {
        let slide = &doc.slides[index];
        let playback = if doc.show.without_animation { Playback::default() } else { Playback::new(doc, index) };
        let steps = playback.built();
        let tr = slide.transition.as_ref();
        let after = tr.and_then(|t| t.advance_after_ms).filter(|_| doc.show.use_timings);
        // Nobody clicks: with a time of its own a slide parts it between its steps as it does in a show.
        let (starts, builds) = playback.starts(after.map_or(0.0, |after| playback.gap_ms(after)));
        let transition = tr.filter(|t| !matches!(t.kind.as_str(), "none" | "cut")).map_or(0.0, |t| t.duration_ms as f64 / 1000.0);
        // The animations begin once the slide has come in.
        let mut hold = fallback.max(transition + builds / 1000.0);
        // What the animations do besides moving shapes, each with when, in seconds from the page's first frame.
        let mut cues = Vec::new();
        for (&step, start) in steps.iter().zip(&starts) {
            let of_step = playback.cues().iter().filter(|cue| cue.step == step);
            cues.extend(of_step.map(|cue| (transition + (start + cue.at_ms) / 1000.0, cue.kind)));
        }
        cues.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        let mut clips = Vec::new();
        let mut gifs = Vec::new();
        let mut icons = Vec::new();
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
                icons.push(id);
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
            let own: Vec<_> = cues
                .iter()
                .copied()
                .filter(|(_, kind)| matches!(kind, CueKind::Play(of) | CueKind::Pause(of) | CueKind::Stop(of) if *of == id))
                .collect();
            // One an animation plays waits for it. Nobody clicks on one that waits for a click: it
            // plays as the slide is in, like one that plays by itself.
            let waits = !media.autoplay && own.iter().any(|(_, kind)| matches!(kind, CueKind::Play(_)));
            clip.runs = runs((!waits).then_some(transition), &own, clip.length(), clip.voice.looping);
            if !clip.across {
                hold = clip.runs.iter().map(|run| run.until).filter(|until| until.is_finite()).fold(hold, f64::max);
            }
            clips.push(clip);
        }
        if sound && let Some(id) = tr.and_then(|t| t.sound) {
            clips.push(Clip::new(doc, id, None, false, ClipParams::default())?.once(0.0));
        }
        if sound {
            for (at, kind) in &cues {
                let CueKind::Sound(id) = kind else { continue };
                let clip = Clip::new(doc, *id, None, false, ClipParams::default())?;
                hold = hold.max(at + clip.length());
                clips.push(clip.once(*at));
            }
        }
        // It leaves then too, or once its steps are over.
        if let Some(after) = after {
            hold = transition + builds.max(f64::from(after)) / 1000.0;
        }
        let page = Self { index, first: 0, end: 0, transition, playback, steps, starts, clips, gifs, icons, resting: resting(slide) };
        Ok((page, hold))
    }

    /// The states the animations have the shapes in at `moment`, without what is not in the film's pictures.
    fn states(&self, moment: &Moment) -> HashMap<ShapeId, ShapeState> {
        let mut states = self.playback.states(moment);
        hide(&mut states, self.icons.iter().copied());
        states
    }

    /// The states during a transition, in which no clip plays.
    fn still(&self, moment: &Moment) -> HashMap<ShapeId, ShapeState> {
        let mut states = self.states(moment);
        hide(&mut states, self.resting.iter().copied());
        states
    }

    fn moment(&self, seconds: f64) -> Moment<'_> {
        // A picture at the very moment a step starts has it, whatever the sums round to.
        let ms = (seconds - self.transition) * 1000.0 + 1e-6;
        let started = self.starts.iter().take_while(|start| **start <= ms).count();
        let Some(n) = started.checked_sub(1) else { return Moment::default() };
        let (step, since) = (self.steps[n], ms - self.starts[n]);
        let Step { length_ms, loops, .. } = self.playback.steps()[step];
        // What repeats until the next click goes on until the next step, or the slide's end.
        if since < length_ms || loops {
            return Moment { done: &self.steps[..n], playing: Some((step, since)) };
        }
        Moment { done: &self.steps[..started], playing: None }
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
        let (first, last) = (sample(page.first) as usize, sample(page.end) as usize);
        pcm.resize(last, 0.0);
        let place = |seconds: f64| first + (seconds * f64::from(RATE)).round() as usize * 2;
        // What starts and what ends on the page, in the order of their times.
        let mut turns = Vec::new();
        for clip in page.clips.iter().filter(|c| c.voice.audio) {
            for run in clip.runs.iter().filter(|run| place(run.at) < last) {
                key += 1;
                turns.push((place(run.at), key, Some((clip, run.from))));
                // Another slide shows, and only what plays across slides goes on.
                if run.then != Then::Ended && place(run.until) < last {
                    turns.push((place(run.until), key, None));
                } else if !clip.across {
                    turns.push((last, key, None));
                }
            }
        }
        turns.sort_by_key(|(at, key, _)| (*at, *key));
        let mut from = first;
        for (at, key, start) in turns {
            // What plays already, up to here.
            player.render(&mut pcm[from..at], 2, RATE);
            from = at;
            let Some((clip, into)) = start else {
                player.stop(key);
                continue;
            };
            let into = clip.voice.clip.range(clip.voice.duration).0 + into;
            player.play(key, u64::from(clip.id.0), &clip.data, clip.voice, Some(into));
            if !player.wait_loaded(key, Duration::from_secs(120)) {
                return Err(failed("audio decoder timed out"));
            }
            if let Some(e) = player.status(key).and_then(|status| status.error) {
                return Err(failed(format!("slide {} audio: {e}", page.index + 1)));
            }
        }
        player.render(&mut pcm[from..last], 2, RATE);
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

    /// The video's picture `elapsed` seconds into its page, and whether it is over everything: one
    /// that plays in full screen does, from where it begins to where it ends. `None`: nothing of it shows.
    fn picture(&mut self, elapsed: f64) -> Result<Option<(&image::RgbaImage, bool)>> {
        let c = self.source;
        let place = c.place(elapsed);
        let (start, end) = c.voice.clip.range(c.voice.duration);
        let time = match place {
            Place::Within(into) => start + into,
            Place::Ready | Place::Ended if c.hide => return Ok(None),
            // The last picture stays, unless it goes back to its start or was there in full screen.
            Place::Ended if !c.rewind && !c.full_screen => end,
            Place::Ready | Place::Ended => start,
        }
        .min(end - 1e-6);
        let over = c.full_screen && matches!(place, Place::Within(_));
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
        self.current.as_ref().map(|picture| Some((picture, over))).ok_or_else(|| failed("video has no decodable picture"))
    }
}

/// A page as it was left: its last picture and the state its animations left its shapes in.
struct Shown {
    index: usize,
    picture: Image,
    states: HashMap<ShapeId, ShapeState>,
}

/// The transition a page comes in with, from the one before it (`None`: from black, where the film starts).
struct Coming<'a> {
    kind: &'a str,
    option: &'a str,
    old: Option<Shown>,
    stills: Option<TransitionStills>,
}

impl Coming<'_> {
    /// The frame `t` (0..1) of the way through, `page` being drawn as `now`.
    fn frame(&mut self, doc: &SlideFile, page: &Page, now: &Image, t: f64, opts: &RenderOpts) -> Image {
        let before = page.still(&Moment::default());
        let was = |id: ShapeId| self.old.as_ref().and_then(|old| old.states.get(&id)).cloned().unwrap_or_default();
        let will = |id: ShapeId| before.get(&id).cloned().unwrap_or_default();
        if self.kind == "morph"
            && let Some(old) = &self.old
        {
            return if t < 1.0 { render_morph(doc, (old.index, &was), (page.index, &will), t, opts) } else { now.clone() };
        }
        let stills = self.stills.get_or_insert_with(|| {
            let from = RenderOpts { state: Some(&was), ..opts.clone() };
            let to = RenderOpts { state: Some(&will), ..opts.clone() };
            let (index, picture) = self.old.as_ref().map(|old| (old.index, old.picture.clone())).unzip();
            TransitionStills::new(doc, (index, picture, &from), (page.index, now.clone(), &to), self.kind, self.option)
        });
        if !transition_moves_parts(self.kind, self.option) {
            stills.new.pixels.clone_from(&now.pixels);
        }
        stills.frame(self.kind, self.option, t)
    }
}

fn draw(doc: &SlideFile, page: &Page, seconds: f64, opts: &RenderOpts, videos: &mut [Video]) -> Result<Image> {
    let mut frames = Vec::new();
    let mut states = page.states(&page.moment(seconds));
    for video in videos {
        let id = video.id;
        let Some((picture, over)) = video.picture(seconds)? else {
            hide(&mut states, [id]);
            continue;
        };
        if over && let Some((w, h)) = opts.size {
            let pixels = image::imageops::resize(picture, w, h, image::imageops::FilterType::Triangle).into_raw();
            return Ok(Image { width: w, height: h, pixels });
        }
        frames.push((id, picture));
    }
    let gifs: Vec<_> = page.gifs.iter().map(|id| (*id, seconds)).collect();
    let state = |id: ShapeId| states.get(&id).cloned().unwrap_or_default();
    Ok(render_slide(doc, page.index, &RenderOpts { gif_times: &gifs, state: Some(&state), video_frames: &frames, ..opts.clone() }))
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
        let old = previous.take();
        let mut coming = doc.slides[page.index].transition.as_ref().filter(|_| page.transition > 0.0).map(|t| {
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
        let states = page.still(&Moment { done: &page.steps, playing: None });
        previous = Some(Shown { index: page.index, picture: current, states });
    }
    writer.finish().map_err(failed)?;
    Ok(out.into_inner())
}
