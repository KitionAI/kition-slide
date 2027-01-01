//! When things happen in a film of the slides: how long a slide stays, how the first one comes in, and
//! when its clips and sounds play.

use std::sync::Arc;

use kition_media_assembly::{RawFrames, encode_frames};
use kition_slide_engine::{Session, cmd::base64_decode, cmd::base64_encode};
use kition_slide_media::audio::{self, Pcm};
use kition_slide_media::{Frame, VideoDecoder};
use serde_json::{Value, json};

/// Pictures a second of every film here.
const FPS: usize = 10;

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// A film's pictures and its sound, if it has any.
struct Film {
    frames: Vec<Frame>,
    sound: Option<Pcm>,
}

fn film(s: &mut Session, more: Value) -> Film {
    let mut params = json!({ "format": "mp4", "fps": FPS, "secondsPerSlide": 0.2, "scale": 0.1 });
    for (key, value) in more.as_object().into_iter().flatten() {
        params[key] = value.clone();
    }
    let made = run(s, "file.export", params);
    let bytes = Arc::new(base64_decode(made["data"].as_str().expect("a film")).expect("base64"));
    let mut decoder = VideoDecoder::open(Arc::clone(&bytes)).expect("pictures");
    let frames = std::iter::from_fn(|| decoder.next_frame().expect("a picture")).collect();
    Film { frames, sound: audio::decode(&bytes).ok() }
}

impl Film {
    /// The red, green and blue of picture `frame` at (`x`, `y`), as parts of its sides.
    fn color(&self, frame: usize, x: f64, y: f64) -> [u8; 3] {
        let picture = self.frames.get(frame).unwrap_or_else(|| panic!("no picture {frame} of {}", self.frames.len()));
        let at = |part: f64, side: u32| (part * f64::from(side)) as usize;
        let pixel = (at(y, picture.height) * picture.width as usize + at(x, picture.width)) * 4;
        picture.rgba.get(pixel..pixel + 3).and_then(|rgb| rgb.try_into().ok()).expect("a pixel")
    }

    /// For each tenth of a second whether anything is heard in its middle.
    fn heard(&self) -> Vec<bool> {
        let sound = self.sound.as_ref().expect("a sound");
        let channels = usize::from(sound.channels);
        let tenth = sound.rate as usize / 10 * channels;
        // The coder spreads a sound a little over its start and its end.
        sound
            .samples
            .chunks_exact(tenth)
            .map(|part| part[tenth / 4..tenth * 3 / 4].iter().map(|v| v.abs()).sum::<f32>() / (tenth / 2) as f32 > 0.05)
            .collect()
    }
}

/// The tenths of a second from `from` to before `to` in which something is heard, of `count`.
fn tenths(ranges: &[(usize, usize)], count: usize) -> Vec<bool> {
    (0..count).map(|at| ranges.iter().any(|(from, to)| (*from..*to).contains(&at))).collect()
}

/// A tone `seconds` long, as a command takes a file.
fn tone(seconds: f64) -> String {
    let pcm: Vec<f32> = (0..(seconds * 48_000.0) as usize).map(|n| 0.5 * (n as f32 * 0.08).sin()).collect();
    base64_encode(&kition_media_source::pcm::write_wav_f32(&pcm, 1, 48_000))
}

/// A video without a sound that shows each of `grays` for a tenth of a second.
fn video(grays: &[u8]) -> String {
    let frames: Vec<u8> = grays.iter().flat_map(|gray| vec![*gray; 32 * 32 * 3]).collect();
    let mut out = std::io::Cursor::new(Vec::new());
    let raw = RawFrames { size: [32, 32], fps: FPS as u32, count: grays.len() as u32, rgba: false, quality: 12 };
    encode_frames(&frames[..], &mut out, raw).expect("a video");
    base64_encode(&out.into_inner())
}

/// A deck of one blue slide.
fn blue() -> Session {
    let mut s = Session::with_new();
    run(&mut s, "slide.background", json!({ "color": { "rgb": "#2020f0" } }));
    s
}

fn clip(s: &mut Session, command: &str, data: String, frame: Value) -> Value {
    run(s, command, json!({ "name": if command == "video.insert" { "clip.mp4" } else { "tone.wav" }, "data": data, "frame": frame }))["id"].clone()
}

/// An animation that does `what` to clip `id` `delay` ms after the slide is in.
fn cue(s: &mut Session, id: &Value, what: &str, delay: u32) {
    run(s, "animation.add", json!({ "effect": what, "category": "media", "ids": [id], "start": "withPrevious", "delay": delay }));
}

#[test]
fn a_timed_slide_has_its_transition_its_animations_and_their_sounds() {
    let mut s = blue();
    let frame = json!({ "x": 0, "y": 0, "width": 480, "height": 540 });
    let id = run(&mut s, "shape.insert", json!({ "preset": "rect", "frame": frame }))["id"].clone();
    run(&mut s, "shape.fill", json!({ "ids": [id], "color": { "rgb": "#f02020" } }));
    run(&mut s, "animation.add", json!({ "ids": [id], "effect": "appear", "start": "withPrevious", "delay": 300 }));
    run(&mut s, "animation.sound", json!({ "index": 0, "data": tone(0.2), "name": "tone.wav" }));
    run(&mut s, "animation.add", json!({ "ids": [id], "effect": "spin", "start": "afterPrevious", "duration": 400 }));
    run(&mut s, "transition.set", json!({ "kind": "fade", "duration": 500 }));
    for (after, stays) in [(200, 7), (1000, 10)] {
        run(&mut s, "transition.timing", json!({ "advanceAfter": after }));
        let film = film(&mut s, json!({}));
        assert_eq!(film.frames.len(), 5 + stays, "the transition, then the longer of the animations and {after} ms");
        let red = |frame: usize| film.color(frame, 0.25, 0.5)[0] > 150;
        assert!(!red(4) && !red(7) && red(9), "the object comes 300 ms after the slide");
        assert_eq!(film.heard(), tenths(&[(8, 10)], 5 + stays), "with its sound");
    }
}

#[test]
fn what_repeats_until_the_next_click_goes_on_until_the_next_step() {
    let mut s = blue();
    let bar = run(&mut s, "shape.insert", json!({ "preset": "rect", "frame": { "x": 280, "y": 250, "width": 400, "height": 40 } }))["id"].clone();
    let mark = run(&mut s, "shape.insert", json!({ "preset": "rect", "frame": { "x": 0, "y": 0, "width": 200, "height": 150 } }))["id"].clone();
    run(&mut s, "shape.fill", json!({ "ids": [bar, mark], "color": { "rgb": "#f02020" } }));
    run(&mut s, "animation.add", json!({ "ids": [bar], "effect": "spin", "start": "onClick", "duration": 400 }));
    run(&mut s, "animation.timing", json!({ "index": 0, "repeat": "untilNextClick" }));
    run(&mut s, "animation.add", json!({ "ids": [mark], "effect": "appear", "start": "onClick" }));
    run(&mut s, "transition.timing", json!({ "advanceAfter": 2800 }));
    let film = film(&mut s, json!({}));
    assert_eq!(film.frames.len(), 28);
    // The bar stands upright a quarter of the way round, and again at three quarters.
    let upright: Vec<bool> = (0..28).map(|at| film.color(at, 0.5, 0.25)[0] > 150).collect();
    let quarters: Vec<bool> = (0..28).map(|at| (8..20).contains(&at) && at % 2 == 1).collect();
    assert_eq!(upright, quarters, "round after round from 800 ms on, and still from 2000 ms on");
    assert_eq!((0..28).position(|at| film.color(at, 0.1, 0.1)[0] > 150), Some(20), "when the next step starts");
}

#[test]
fn the_first_slide_comes_in_from_black() {
    let mut s = blue();
    for kind in ["fade", "push", "morph"] {
        run(&mut s, "transition.set", json!({ "kind": kind, "duration": 1000 }));
        let film = film(&mut s, json!({}));
        assert_eq!(film.frames.len(), 10);
        let [middle, last] = [4, 9].map(|frame| {
            let points = [0.1, 0.3, 0.5, 0.7, 0.9].map(|part| f64::from(film.color(frame, part, 0.1 + part * 0.8)[2]));
            points.iter().sum::<f64>() / 5.0
        });
        assert!(last > 200.0 && (40.0..190.0).contains(&middle), "{kind}: {middle} of {last}");
    }
}

#[test]
fn a_clip_begins_once_its_slide_is_in() {
    let mut s = blue();
    let frame = json!({ "x": 0, "y": 0, "width": 960, "height": 540 });
    let sound = clip(&mut s, "audio.insert", tone(0.5), frame.clone());
    let pictures = clip(&mut s, "video.insert", video(&[20, 120, 230]), frame);
    run(&mut s, "transition.set", json!({ "kind": "fade", "duration": 400 }));
    for autoplay in [true, false] {
        run(&mut s, "media.options", json!({ "ids": [sound, pictures], "autoplay": autoplay }));
        let film = film(&mut s, json!({}));
        assert_eq!(film.heard(), tenths(&[(4, 9)], 9));
        let grays: Vec<u8> = (3..8).map(|at| film.color(at, 0.5, 0.5)[1]).collect();
        assert!(grays[0] < 60 && grays[1] < 60 && (90..150).contains(&grays[2]) && grays[3] > 190 && grays[4] > 190, "{grays:?}");
    }
}

#[test]
fn animations_pause_stop_and_play_a_clip_again() {
    let mut s = blue();
    let frame = json!({ "x": 0, "y": 0, "width": 960, "height": 540 });
    let sound = clip(&mut s, "audio.insert", tone(1.0), frame.clone());
    let pictures = clip(&mut s, "video.insert", video(&[20, 60, 100, 140, 180, 220]), frame);
    for id in [&sound, &pictures] {
        cue(&mut s, id, "play", 0);
        cue(&mut s, id, "pause", 300);
        cue(&mut s, id, "pause", 600);
        cue(&mut s, id, "stop", 800);
        cue(&mut s, id, "play", 1000);
    }
    let film = film(&mut s, json!({}));
    // Three tenths, a pause, two more where it was, and after the stop all of it from its start.
    assert_eq!(film.frames.len(), 20);
    assert_eq!(film.heard(), tenths(&[(0, 3), (6, 8), (10, 20)], 20));
    let near = |at: usize, gray: u8| film.color(at, 0.5, 0.5)[1].abs_diff(gray) < 20;
    let wanted = [20, 60, 100, 140, 140, 140, 140, 180, 20, 20, 20, 60, 100, 140, 180, 220, 220];
    for (at, gray) in wanted.into_iter().enumerate() {
        assert!(near(at, gray), "picture {at}: {:?}, not {gray}", film.color(at, 0.5, 0.5));
    }
}

#[test]
fn a_clip_ended_by_an_animation_does_not_go_on_over_the_next_slides() {
    let mut s = blue();
    let sound = clip(&mut s, "audio.insert", tone(0.2), json!({ "x": 0, "y": 0, "width": 50, "height": 50 }));
    run(&mut s, "media.options", json!({ "ids": [sound], "autoplay": true, "loop": true, "acrossSlides": true }));
    run(&mut s, "slide.new", json!({ "layout": "blank" }));
    assert_eq!(film(&mut s, json!({ "secondsPerSlide": 0.5 })).heard(), tenths(&[(0, 10)], 10));
    run(&mut s, "slide.go", json!({ "index": 0 }));
    cue(&mut s, &sound, "stop", 300);
    assert_eq!(film(&mut s, json!({ "secondsPerSlide": 0.5 })).heard(), tenths(&[(0, 3)], 10));
}

#[test]
fn a_full_screen_video_is_over_the_slide_only_while_it_plays() {
    let mut s = blue();
    let pictures = clip(&mut s, "video.insert", video(&[230, 230, 230]), json!({ "x": 700, "y": 300, "width": 200, "height": 200 }));
    run(&mut s, "media.options", json!({ "ids": [pictures], "fullScreen": true }));
    cue(&mut s, &pictures, "play", 400);
    let film = film(&mut s, json!({ "secondsPerSlide": 1.0 }));
    assert_eq!(film.frames.len(), 10);
    let over: Vec<bool> = (0..10).map(|at| film.color(at, 0.1, 0.1)[1] > 150).collect();
    assert_eq!(over, tenths(&[(4, 7)], 10), "before it the slide is seen, and after it too");
}

#[test]
fn a_second_slides_transition_has_its_sound() {
    let mut s = blue();
    run(&mut s, "slide.new", json!({ "layout": "blank" }));
    run(&mut s, "slide.background", json!({ "color": { "rgb": "#f02020" } }));
    run(&mut s, "transition.set", json!({ "kind": "push", "option": "left", "duration": 400 }));
    run(&mut s, "transition.sound", json!({ "data": tone(0.2), "name": "tone.wav" }));
    let film = film(&mut s, json!({ "secondsPerSlide": 0.5 }));
    assert_eq!(film.frames.len(), 10);
    let red = |frame: usize, x: f64| film.color(frame, x, 0.5)[0] > 150;
    assert!(!red(4, 0.9) && !red(6, 0.1) && red(7, 0.9) && red(9, 0.1), "the second comes in from the right");
    assert_eq!(film.heard(), tenths(&[(5, 7)], 10), "with its sound as it begins to");
}
