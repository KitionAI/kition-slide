//! The sounds, the emphasis and the after-effects the Transitions and Animations commands set, what
//! the editor reads of a slide's motion, and that a file keeps it all.

use kition_slide_engine::{Session, motion, sounds};
use kition_slide_model::SlideFile;
use kition_slide_render::{CueKind, Playback};
use serde_json::{Value, json};

fn run(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
}

/// The refusal of `command`, which names each of `words`.
fn refused(s: &mut Session, command: &str, params: Value, words: &[&str]) {
    let before = doc(s);
    let error = s.execute(command, &params).expect_err(command).to_string();
    assert!(words.iter().all(|word| error.contains(word)), "{command} {params}: {error}");
    assert!(before == doc(s), "{command} {params} changed the slides it refused");
}

fn doc(s: &Session) -> SlideFile {
    s.active().expect("a deck").doc.as_ref().clone()
}

/// A deck whose first slide has a rectangle with a text and an oval; their ids.
fn deck() -> (Session, u64, u64) {
    let mut s = Session::with_new();
    let mut shape = |preset: &str, x: f64| {
        let frame = json!({"x": x, "y": 100, "width": 120, "height": 80});
        run(&mut s, "shape.insert", json!({"preset": preset, "frame": frame}))["id"].as_u64().expect("an id")
    };
    let (rect, oval) = (shape("rect", 50.0), shape("ellipse", 400.0));
    run(&mut s, "text.set", json!({"id": rect, "text": "One line\nand  another"}));
    (s, rect, oval)
}

/// A sound file of a third of a second, as a command takes it.
fn file() -> String {
    kition_slide_engine::cmd::base64_encode(&sounds::wav("laser").expect("a sound"))
}

#[test]
fn a_transition_and_an_animation_take_a_sound() {
    let (mut s, rect, oval) = deck();
    run(&mut s, "animation.add", json!({"effect": "fade", "ids": [rect]}));
    run(&mut s, "animation.add", json!({"effect": "spin", "ids": [oval]}));
    let stored = |s: &Session| doc(s).media.len();
    let none = stored(&s);
    run(&mut s, "transition.sound", json!({"sound": "chime"}));
    run(&mut s, "animation.sound", json!({"index": 1, "sound": "chime"}));
    assert_eq!(stored(&s), none + 1, "the same sound is stored once");
    let read = motion::of(&doc(&s), 0).expect("a slide");
    assert_eq!(read["transition"]["sound"]["name"], "chime.wav");
    assert_eq!(read["transition"]["kind"], "none", "a sound alone keeps the transition");
    assert_eq!((&read["animations"][0]["sound"], &read["animations"][1]["sound"]["name"]), (&Value::Null, &json!("chime.wav")));
    // Another effect, then none, keeps the sound.
    run(&mut s, "transition.set", json!({"kind": "push"}));
    run(&mut s, "transition.set", json!({"kind": "none"}));
    assert!(doc(&s).slides[0].transition.as_ref().is_some_and(|own| own.sound.is_some()));
    // The animations of a shape take a file.
    run(&mut s, "animation.sound", json!({"ids": [rect], "data": file(), "name": "own.wav"}));
    assert_eq!(motion::of(&doc(&s), 0).expect("a slide")["animations"][0]["sound"]["name"], "own.wav");
    // None again: a transition that says nothing more is gone.
    run(&mut s, "animation.sound", json!({"ids": [rect], "sound": null}));
    run(&mut s, "transition.sound", json!({"sound": null}));
    assert!(doc(&s).slides[0].transition.is_none() && doc(&s).slides[0].animations[0].sound.is_none());

    refused(&mut s, "transition.sound", json!({"sound": "silence"}), &["silence", "chime", "whoosh"]);
    refused(&mut s, "transition.sound", json!({}), &["sound", "path"]);
    refused(&mut s, "transition.sound", json!({"sound": "chime", "data": file()}), &["sound", "data"]);
    refused(&mut s, "animation.sound", json!({"index": 0, "data": "aGVsbG8=", "name": "words.txt"}), &["words.txt", "sound"]);
    refused(&mut s, "animation.sound", json!({"index": 9, "sound": "click"}), &["no animation"]);
}

#[test]
fn an_animation_takes_how_much_and_what_comes_after() {
    let (mut s, rect, oval) = deck();
    run(&mut s, "animation.add", json!({"effect": "spin", "ids": [rect]}));
    run(&mut s, "animation.add", json!({"effect": "fillColor", "ids": [oval]}));
    run(&mut s, "animation.options", json!({"index": 0, "amount": 90, "smoothStart": 0.3, "smoothEnd": 0.2, "bounceEnd": 0.4, "autoReverse": true}));
    run(&mut s, "animation.options", json!({"index": 1, "color": {"rgb": "#112233"}, "after": "dim", "afterColor": {"theme": "text2"}}));
    let read = run(&mut s, "animation.get", json!({}));
    assert_eq!(read[0]["amount"], 90.0);
    assert_eq!(
        [&read[0]["smoothStart"], &read[0]["smoothEnd"], &read[0]["bounceEnd"], &read[0]["autoReverse"]],
        [&json!(0.3), &json!(0.2), &json!(0.4), &json!(true)]
    );
    assert_eq!((&read[1]["after"], read[1]["afterColor"].is_object(), read[1]["color"].is_object()), (&json!("dim"), true, true));
    // Another word takes the colour away; null takes the word.
    run(&mut s, "animation.options", json!({"index": 1, "after": "hideOnNextClick"}));
    let read = run(&mut s, "animation.get", json!({}));
    assert_eq!((&read[1]["after"], read[1].get("afterColor")), (&json!("hideOnNextClick"), None));
    run(&mut s, "animation.options", json!({"index": 1, "after": null}));
    assert_eq!(run(&mut s, "animation.get", json!({}))[1].get("after"), None);

    refused(&mut s, "animation.options", json!({"index": 0, "color": {"rgb": "#112233"}}), &["color", "spin"]);
    refused(&mut s, "animation.options", json!({"index": 1, "amount": 2}), &["amount", "fillColor"]);
    refused(&mut s, "animation.options", json!({"index": 0, "amount": "much"}), &["amount", "degrees"]);
    refused(&mut s, "animation.options", json!({"index": 0, "after": "vanish"}), &["after", "hideOnNextClick"]);
    refused(&mut s, "animation.options", json!({"index": 0, "afterColor": {"rgb": "#112233"}}), &["afterColor", "dim"]);
    refused(&mut s, "animation.options", json!({"index": 0, "smoothEnd": 1.5}), &["smoothEnd"]);
    refused(&mut s, "animation.options", json!({"index": 0}), &["option", "after"]);
}

#[test]
fn the_editor_reads_when_each_animation_plays() {
    let (mut s, rect, oval) = deck();
    run(&mut s, "animation.add", json!({"effect": "fade", "ids": [rect], "start": "withPrevious", "duration": 400, "delay": 100}));
    run(&mut s, "animation.add", json!({"effect": "spin", "ids": [oval], "start": "afterPrevious", "duration": 1000}));
    run(&mut s, "animation.add", json!({"effect": "wipe", "ids": [rect], "duration": 600}));
    run(&mut s, "animation.options", json!({"index": 2, "textBuild": "byParagraph"}));
    run(&mut s, "animation.add", json!({"effect": "pulse", "ids": [oval], "duration": 200}));
    run(&mut s, "animation.timing", json!({"index": 3, "trigger": rect, "repeat": "untilNextClick"}));
    let read = motion::of(&doc(&s), 0).expect("a slide");
    let when: Vec<[f64; 3]> = read["animations"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|a| [&a["step"], &a["begin"], &a["length"]].map(|v| v.as_f64().expect("a number")))
        .collect();
    // The text's two paragraphs take a click each: steps 1 and 2; the trigger's step comes last.
    assert_eq!(when, [[0.0, 100.0, 400.0], [0.0, 500.0, 1000.0], [1.0, 0.0, 600.0], [3.0, 0.0, 200.0]]);
    let first = &read["animations"][0];
    assert_eq!((&first["text"], &first["frame"]), (&json!("One line and another"), &json!([50.0, 100.0, 120.0, 80.0])));
    assert_eq!((&read["animations"][3]["loops"], &read["animations"][3]["trigger"]), (&json!(true), &json!(rect)));
    let shapes: Vec<u64> = read["shapes"].as_array().expect("a list").iter().filter_map(|shape| shape["id"].as_u64()).collect();
    assert!(shapes.contains(&rect) && shapes.contains(&oval));
    assert!(motion::moves(&doc(&s).slides[0]));
    run(&mut s, "animation.clear", json!({}));
    assert!(!motion::moves(&doc(&s).slides[0]));
    // In a group a shape is where the group puts it.
    run(&mut s, "animation.add", json!({"effect": "fade", "ids": [oval]}));
    run(&mut s, "arrange.group", json!({"ids": [rect, oval]}));
    let read = motion::of(&doc(&s), 0).expect("a slide");
    let animation = read["animations"].get(0).expect("the animation is there in the group too");
    assert_eq!((&animation["shape"], &animation["frame"]), (&json!(oval), &json!([400.0, 100.0, 120.0, 80.0])));
}

#[test]
fn a_file_keeps_the_sounds_and_what_comes_after() {
    let (mut s, rect, oval) = deck();
    run(&mut s, "animation.add", json!({"effect": "fade", "ids": [rect]}));
    run(&mut s, "animation.add", json!({"effect": "fly", "ids": [oval]}));
    run(&mut s, "animation.add", json!({"effect": "zoomOut", "ids": [rect]}));
    run(&mut s, "animation.add", json!({"effect": "transparency", "ids": [oval]}));
    run(&mut s, "animation.options", json!({"index": 0, "after": "dim", "afterColor": {"rgb": "#445566"}}));
    run(&mut s, "animation.options", json!({"index": 1, "after": "hide", "bounceEnd": 0.25}));
    run(&mut s, "animation.options", json!({"index": 3, "after": "hideOnNextClick", "amount": 0.7}));
    run(&mut s, "animation.sound", json!({"index": 0, "sound": "applause"}));
    run(&mut s, "animation.sound", json!({"index": 1, "sound": "click"}));
    run(&mut s, "transition.sound", json!({"sound": "applause"}));
    let before = doc(&s);
    let bytes = kition_slide_pptx::export(&before).expect("a file");
    let after = kition_slide_pptx::import(&bytes).expect("a deck");
    let said = |doc: &SlideFile| -> Vec<Value> {
        let sound = |id: Option<kition_slide_model::MediaId>| id.and_then(|id| doc.media(id)).map(|item| item.data.to_vec());
        let slide = &doc.slides[0];
        let animations = slide.animations.iter().map(|a| json!([a.effect, a.amount, a.after, a.after_color, a.bounce_end, a.color, sound(a.sound)]));
        animations.chain([json!(sound(slide.transition.as_ref().and_then(|own| own.sound)))]).collect()
    };
    assert_eq!(said(&before), said(&after));
    assert_eq!(said(&before)[0][3], json!({"rgb": "#445566"}));
    let cues = Playback::new(&after, 0);
    assert_eq!(cues.cues().iter().filter(|cue| matches!(cue.kind, CueKind::Sound(_))).count(), 2);
}

/// The mean of the film's sound over a tenth of a second from `at` seconds.
fn loudness(sound: &kition_slide_media::audio::Pcm, at: f64) -> f32 {
    let from = (at * f64::from(sound.rate)) as usize * usize::from(sound.channels);
    let part: Vec<f32> = sound.samples.iter().skip(from).take(sound.rate as usize / 10 * usize::from(sound.channels)).map(|v| v.abs()).collect();
    part.iter().sum::<f32>() / part.len().max(1) as f32
}

#[test]
fn a_film_plays_the_sounds_and_the_clips_with_the_animations() {
    let (mut s, rect, _) = deck();
    // A sound clip that an animation plays, half a second in, and an animation with a sound a second later.
    let pcm: Vec<f32> = (0..24_000).map(|n| 0.5 * (n as f32 * 0.08).sin()).collect();
    let tone = kition_slide_engine::cmd::base64_encode(&kition_media_source::pcm::write_wav_f32(&pcm, 1, 48_000));
    let clip = run(&mut s, "audio.insert", json!({"name": "tone.wav", "data": tone}))["id"].clone();
    run(&mut s, "animation.add", json!({"effect": "play", "category": "media", "ids": [clip], "start": "withPrevious", "delay": 500}));
    run(&mut s, "animation.add", json!({"effect": "spin", "ids": [rect], "start": "withPrevious", "delay": 1500, "duration": 200}));
    run(&mut s, "animation.sound", json!({"index": 1, "sound": "click"}));
    let film = run(&mut s, "file.export", json!({"format": "mp4", "fps": 10, "secondsPerSlide": 0.5, "scale": 0.1}));
    let bytes = std::sync::Arc::new(kition_slide_engine::cmd::base64_decode(film["data"].as_str().expect("a film")).expect("base64"));
    let frames = kition_slide_media::probe(&bytes).expect("a film").video.expect("pictures").frames;
    assert_eq!(frames, 17, "the slide stays until its animations are over");
    let sound = kition_slide_media::audio::decode(&bytes).expect("a sound");
    let quiet = [0.1, 0.3, 1.2, 1.35].map(|at| loudness(&sound, at));
    assert!(quiet.iter().all(|v| *v < 0.01), "{quiet:?}");
    let heard = [0.6, 0.8, 1.5].map(|at| loudness(&sound, at));
    assert!(heard[0] > 0.1 && heard[1] > 0.1 && heard[2] > 0.01, "{heard:?}");
}
