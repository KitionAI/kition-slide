//! How a clip plays (`media.options`) is saved in a `.pptx`: its volume, loop, slides, hiding and
//! full screen in the clip's media node of the slide's timing tree (`p:video`/`p:audio`,
//! `p:cMediaNode`), autoplay as the play effect the main sequence starts with, as other programs
//! write them (problems-1223). A clip changed in none of these writes nothing there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};

use kition_slide_engine::Session;
use kition_slide_engine::cmd::base64_encode;
use kition_slide_model::{MediaClip, ShapeKind, SlideFile};
use serde_json::{Value, json};

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A deck whose slide holds a box that fades in on a click, a video, a sound and another video.
fn deck() -> (Session, [Value; 3]) {
    let mut s = Session::new();
    run(&mut s, "file.new", json!({}));
    let video = base64_encode(include_bytes!("../../../media/media/tests/fixtures/clip-h264.mp4"));
    let place = |x: f64| json!({ "x": x, "y": 300.0, "width": 120.0, "height": 80.0 });
    let text = run(&mut s, "textBox.insert", json!({ "frame": { "x": 40, "y": 40, "width": 200, "height": 60 }, "text": "Hello" }));
    run(&mut s, "animation.add", json!({ "ids": [text["id"]], "effect": "fade", "start": "afterPrevious", "duration": 600 }));
    let film = run(&mut s, "video.insert", json!({ "name": "film.mp4", "data": video, "frame": place(40.0) }))["id"].clone();
    let sound = run(&mut s, "audio.insert", json!({ "name": "tone.wav", "data": base64_encode(&wav()), "frame": place(200.0) }))["id"].clone();
    let other = run(&mut s, "video.insert", json!({ "name": "other.mp4", "data": video, "frame": place(400.0) }))["id"].clone();
    (s, [film, sound, other])
}

fn wav() -> Vec<u8> {
    let data = [0u8; 1600];
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    for v in [1u16, 1] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in [8000u32, 16000] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in [2u16, 16] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(&data);
    b
}

fn file(s: &Session) -> SlideFile {
    (*s.doc().unwrap().doc).clone()
}

fn clip(file: &SlideFile, id: &Value) -> MediaClip {
    let id = u32::try_from(id.as_u64().unwrap()).unwrap();
    match &file.slides[0].shapes.iter().find(|shape| shape.id.0 == id).unwrap_or_else(|| panic!("no shape {id}")).kind {
        ShapeKind::Media(clip) => clip.clone(),
        other => panic!("{id} is no clip: {other:?}"),
    }
}

/// `(volume, autoplay, loop, across slides, hidden while not playing, full screen)`.
fn plays(clip: &MediaClip) -> (f64, bool, bool, bool, bool, bool) {
    (clip.volume, clip.autoplay, clip.loop_play, clip.play_across_slides, clip.hide_while_not_playing, clip.full_screen)
}

const PLAIN: (f64, bool, bool, bool, bool, bool) = (1.0, false, false, false, false, false);

fn slide_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut text = String::new();
    z.by_name("ppt/slides/slide1.xml").expect("slide1.xml").read_to_string(&mut text).expect("read");
    text
}

/// The package with `from` replaced by `to` in slide 1.
fn patched(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for at in 0..z.len() {
        let mut part = z.by_index(at).expect("part");
        let name = part.name().to_string();
        let mut data = Vec::new();
        part.read_to_end(&mut data).expect("read");
        if name == "ppt/slides/slide1.xml" {
            let text = String::from_utf8(data).expect("utf-8");
            assert!(text.contains(from), "no `{from}` in {text}");
            data = text.replace(from, to).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).expect("start");
        out.write_all(&data).expect("write");
    }
    out.finish().expect("finish").into_inner()
}

#[test]
fn volume_loop_and_autoplay_are_saved_in_a_pptx() {
    let (mut s, [film, sound, other]) = deck();
    run(&mut s, "media.options", json!({ "ids": [film], "volume": 0.55, "loop": true, "autoplay": true, "fullScreen": true }));
    run(&mut s, "media.options", json!({ "ids": [sound], "volume": 0.25, "autoplay": true, "acrossSlides": true, "hide": true }));
    let held = file(&s);
    let bytes = kition_slide_pptx::export(&held).expect("export");
    let again = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(plays(&clip(&again, &film)), (0.55, true, true, false, false, true));
    assert_eq!(plays(&clip(&again, &sound)), (0.25, true, false, true, true, false));
    assert_eq!(plays(&clip(&again, &other)), PLAIN);
    // The slide's own animation is the only one of its list, as before, and still starts by itself.
    assert_eq!(held.slides[0].animations.len(), 1, "{:?}", held.slides[0].animations);
    assert_eq!(again.slides[0].animations, held.slides[0].animations);
    // The deck in memory is the deck its file opens as, and saving that writes the same slide.
    assert_eq!((again.slides[0].timing.is_some(), &again.slides[0].timing), (true, &held.slides[0].timing));
    assert_eq!(slide_xml(&kition_slide_pptx::export(&again).expect("export")), slide_xml(&bytes));
    // Where PresentationML keeps them.
    let xml = slide_xml(&bytes);
    assert_eq!(xml.matches("<p:cMediaNode ").count(), 2, "{xml}");
    assert!(xml.contains(r#"<p:video fullScrn="1"><p:cMediaNode vol="55000">"#) && xml.contains(r#"repeatCount="indefinite""#), "{xml}");
    assert!(xml.contains(r#"<p:cMediaNode vol="25000" numSld="999" showWhenStopped="0">"#), "{xml}");
    assert_eq!(xml.matches(r#"cmd="playFrom(0.0)""#).count(), 2, "{xml}");
}

#[test]
fn a_change_of_how_a_clip_plays_is_saved_over_what_the_file_said() {
    let (mut s, [film, ..]) = deck();
    run(&mut s, "media.options", json!({ "ids": [film], "volume": 0.5, "loop": true, "autoplay": true }));
    let bytes = kition_slide_pptx::export(&file(&s)).expect("export");
    let mut s = Session::new();
    run(&mut s, "file.openBytes", json!({ "name": "Deck.pptx", "data": base64_encode(&bytes) }));
    run(&mut s, "media.options", json!({ "ids": [film], "loop": false, "autoplay": false }));
    let again = kition_slide_pptx::import(&kition_slide_pptx::export(&file(&s)).expect("export")).expect("import");
    assert_eq!(plays(&clip(&again, &film)), (0.5, false, false, false, false, false));
    run(&mut s, "media.options", json!({ "ids": [film], "volume": 1 }));
    let xml = slide_xml(&kition_slide_pptx::export(&file(&s)).expect("export"));
    assert!(xml.contains("<p:timing") && !xml.contains("cMediaNode"), "a clip that plays as inserted needs no node: {xml}");
}

/// A tree another program wrote: its volume, and its play effect that starts by itself, are the
/// clip's; the tree is written back as it was while neither changes.
#[test]
fn how_a_clip_plays_is_read_from_another_programs_tree_and_the_tree_is_kept() {
    let (mut s, [film, ..]) = deck();
    run(&mut s, "animation.clear", json!({}));
    let bytes = kition_slide_pptx::export(&file(&s)).expect("export");
    let tree = format!(
        r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/><p:cond evt="onBegin" delay="0"><p:tn val="2"/></p:cond></p:stCondLst><p:childTnLst><p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="5" presetID="1" presetClass="mediacall" presetSubtype="0" fill="hold" nodeType="afterEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:cmd type="call" cmd="playFrom(0.0)"><p:cBhvr><p:cTn id="6" dur="2345" fill="hold"/><p:tgtEl><p:spTgt spid="{film}"/></p:tgtEl></p:cBhvr></p:cmd></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq><p:video><p:cMediaNode vol="80000"><p:cTn id="7" repeatCount="indefinite" fill="hold" display="0"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="{film}"/></p:tgtEl></p:cMediaNode></p:video></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#
    );
    let given = kition_slide_pptx::import(&patched(&bytes, "</p:clrMapOvr>", &format!("</p:clrMapOvr>{tree}"))).expect("import");
    assert_eq!(plays(&clip(&given, &film)), (0.8, true, true, false, false, false));
    assert_eq!(given.slides[0].animations, vec![], "the clip's own autoplay is no effect of the list");
    let xml = slide_xml(&kition_slide_pptx::export(&given).expect("export"));
    assert!(xml.contains(r#"dur="2345""#) && xml.contains(r#"vol="80000""#), "{xml}");
}

/// Rewind after playing is in the clip's media node too, beside whatever else is set there.
#[test]
fn a_clip_that_rewinds_is_saved_so() {
    let (mut s, [film, sound, other]) = deck();
    run(&mut s, "media.options", json!({ "ids": [film], "rewind": true }));
    run(&mut s, "media.options", json!({ "ids": [sound], "rewind": true, "loop": true }));
    let held = file(&s);
    let rewinds = |file: &SlideFile| [&film, &sound, &other].map(|id| clip(file, id).rewind);
    assert_eq!(rewinds(&held), [true, true, false]);
    let bytes = kition_slide_pptx::export(&held).expect("export");
    let again = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(rewinds(&again), [true, true, false]);
    assert_eq!((clip(&again, &film).loop_play, clip(&again, &sound).loop_play), (false, true));
    let xml = slide_xml(&bytes);
    assert_eq!((xml.matches("<p:cMediaNode ").count(), xml.matches(r#"fill="remove" display="0""#).count()), (2, 2), "{xml}");
    let mut s = Session::new();
    run(&mut s, "file.openBytes", json!({ "name": "Deck.pptx", "data": base64_encode(&bytes) }));
    run(&mut s, "media.options", json!({ "ids": [film], "rewind": false }));
    let again = kition_slide_pptx::import(&kition_slide_pptx::export(&file(&s)).expect("export")).expect("import");
    assert_eq!(rewinds(&again), [false, true, false]);
}

/// A play effect put on a clip by hand is an effect of the animation list, not autoplay.
#[test]
fn a_play_effect_of_the_animation_list_stays_one() {
    let (mut s, [film, ..]) = deck();
    run(&mut s, "animation.clear", json!({}));
    run(&mut s, "animation.add", json!({ "ids": [film], "effect": "play", "start": "afterPrevious" }));
    let again = kition_slide_pptx::import(&kition_slide_pptx::export(&file(&s)).expect("export")).expect("import");
    assert_eq!(again.slides[0].animations.iter().map(|a| a.effect.as_str()).collect::<Vec<_>>(), ["play"]);
    assert_eq!(plays(&clip(&again, &film)), PLAIN);
}

/// The names of the package's media parts.
fn media_parts(bytes: &[u8]) -> Vec<String> {
    let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut names: Vec<String> = zip.file_names().filter(|name| name.starts_with("ppt/media/")).map(String::from).collect();
    names.sort();
    names
}

/// What a clip is inserted with is in the file: how long it is, how large its picture is, and that a
/// sound has none, which is drawn as a loudspeaker.
#[test]
fn a_clips_length_its_size_and_its_missing_picture_are_saved_in_a_pptx() {
    let (s, [film, sound, _]) = deck();
    let held = file(&s);
    let bytes = kition_slide_pptx::export(&held).expect("export");
    let again = kition_slide_pptx::import(&bytes).expect("import");
    let shown = |file: &SlideFile, id: &Value| {
        let clip = clip(file, id);
        (clip.duration_ms, clip.width, clip.height, clip.poster.is_some())
    };
    let length = shown(&held, &film).0;
    assert!(length.abs_diff(500) <= 60, "half a second, as its longest track says: {length} ms");
    assert_eq!((shown(&held, &film), shown(&held, &sound)), ((length, 64, 48, true), (100, 0, 0, false)));
    for id in [&film, &sound] {
        assert_eq!(shown(&again, id), shown(&held, id), "{id}");
        let click = again.slides[0].shapes.iter().find(|shape| json!(shape.id.0) == *id).expect("the clip").click.clone();
        assert_eq!(click, None, "playing on a click is what every clip does");
    }
    assert_eq!(again.media.len(), held.media.len(), "the pixel a sound is written with is no picture of the presentation");
    assert_eq!(slide_xml(&kition_slide_pptx::export(&again).expect("export")), slide_xml(&bytes));

    // A clip whose sound another program replaced is not said to be as long as the old one.
    let size = format!(r#"bytes="{}""#, wav().len());
    let replaced = kition_slide_pptx::import(&patched(&bytes, &size, r#"bytes="9""#)).expect("import");
    assert_eq!((shown(&replaced, &sound).0, shown(&replaced, &film).0), (0, length));
}

/// Saved over its file with another slide, the pixel a sound is written with keeps its part.
#[test]
fn the_pixel_of_a_sound_keeps_its_part_when_its_slide_is_changed() {
    let (s, [_, sound, _]) = deck();
    let bytes = kition_slide_pptx::export(&file(&s)).expect("export");
    let mut s = Session::new();
    run(&mut s, "file.openBytes", json!({ "name": "Deck.pptx", "data": base64_encode(&bytes) }));
    run(&mut s, "media.options", json!({ "ids": [sound], "volume": 0.5 }));
    let saved = s.document_bytes("pptx").expect("save");
    assert_eq!(media_parts(&saved), media_parts(&bytes));
    assert_eq!(clip(&kition_slide_pptx::import(&saved).expect("import"), &sound).poster, None);
}

/// Also from a file that names neither, as another program writes it.
#[test]
fn clip_length_and_size_reopen() {
    let (s, ids) = deck();
    let original = file(&s);
    let bytes = kition_slide_pptx::export(&original).unwrap();
    let unnamed = patched(&bytes, "https://kition.ai/ns/slide/clip/1", "https://example.org/clip");
    for bytes in [bytes, unnamed] {
        let back = kition_slide_engine::cmd::file::open_slide_file("Clips.pptx", &bytes).unwrap();
        for id in &ids {
            let (before, after) = (clip(&original, id), clip(&back, id));
            assert!(before.duration_ms > 0);
            assert_eq!(before.video, before.width > 0 && before.height > 0);
            assert_eq!((after.duration_ms, after.width, after.height), (before.duration_ms, before.width, before.height));
        }
    }
}
