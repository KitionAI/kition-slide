//! The pictures the slide show asks the engine for, and how long it shows a slide, next to a film of
//! the same slides.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;

use kition_kit::KitDocument;
use kition_slide_kit::SlideDocument;
use serde_json::{Value, json};

const WIDTH: u32 = 320;

fn run(doc: &mut SlideDocument, command: &str, params: Value) -> Value {
    doc.execute(command, params).unwrap_or_else(|error| panic!("{command}: {error}"))
}

/// A red rectangle on the current slide; its id.
fn block(doc: &mut SlideDocument, x: u32, y: u32) -> u64 {
    let id = run(doc, "shape.insert", json!({ "preset": "rect", "frame": { "x": x, "y": y, "width": 200, "height": 150 } }))["id"].as_u64().unwrap();
    run(doc, "shape.fill", json!({ "ids": [id], "color": { "rgb": "#f02020" } }));
    id
}

/// Whether the picture shows red at (`x`, `y`) of the slide.
fn red(rgba: &[u8], x: u32, y: u32) -> bool {
    let at = ((y / 3 * WIDTH + x / 3) * 4) as usize;
    rgba[at] > 180 && rgba[at + 1] < 90 && rgba[at + 3] > 180
}

/// A shape that shows only while it plays hides the other slide's shape with the same number in no
/// picture of a transition, whichever of them comes and whatever moves them.
#[test]
fn a_transition_hides_only_its_own_slides_clips() {
    let mut doc = SlideDocument::create("Ids.kslide", 960, 540).unwrap();
    // Numbers are a slide's own: the second slide has the numbers of the first again.
    let tone = kition_slide_engine::cmd::base64_encode(&kition_slide_engine::sounds::wav("laser").unwrap());
    let place = json!({ "x": 60, "y": 60, "width": 200, "height": 150 });
    let clip = run(&mut doc, "audio.insert", json!({ "name": "tone.wav", "data": tone, "frame": place }))["id"].clone();
    run(&mut doc, "media.options", json!({ "ids": [clip], "hide": true }));
    run(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let on_second = block(&mut doc, 600, 300);
    let saved = doc.save(Some("Ids.pptx")).unwrap();
    let doc = renumbered(&saved, on_second, clip.as_u64().unwrap());
    let motion = [0, 1].map(|at| doc.slide_playback(at, 0, None).unwrap());
    assert_eq!(motion[0]["clips"][0]["hide"], true);

    for (from, to) in [(0, 1), (1, 0)] {
        for steps in [Some(&[0][..]), None] {
            for (kind, option) in [("fade", ""), ("pan", "left"), ("morph", "")] {
                let picture =
                    doc.render_transition((Some(from), steps), (to, steps), WIDTH, (kind, option), if to == 1 { 0.99 } else { 0.01 }).unwrap();
                assert!(red(&picture, 700, 375), "{kind} from {from} to {to} with {steps:?}");
            }
            let content = doc.render_slide_part(1, WIDTH, steps, true).unwrap();
            assert!(red(&content, 700, 375), "the contents of the second slide with {steps:?}");
            let content = doc.render_slide_part(0, WIDTH, steps, true).unwrap();
            assert!(content.iter().all(|v| *v == 0), "the clip that does not play is not there");
        }
    }
}

/// The deck `bytes` with shape `from` of the second slide numbered `to`, as another program may have it.
fn renumbered(bytes: &[u8], from: u64, to: u64) -> SlideDocument {
    use std::io::{Cursor, Read, Write};
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut part = archive.by_index(index).unwrap();
        let name = part.name().to_owned();
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        if name == "ppt/slides/slide2.xml" {
            let xml = String::from_utf8(data).unwrap();
            let was = format!("<p:cNvPr id=\"{from}\"");
            assert_eq!(xml.matches(&was).count(), 1, "{xml}");
            data = xml.replace(&was, &format!("<p:cNvPr id=\"{to}\"")).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&data).unwrap();
    }
    SlideDocument::open("Ids.pptx", &out.finish().unwrap().into_inner()).unwrap()
}

/// Without its animations a slide is as it stands: what comes in later is there, and so is what goes
/// away, in every picture of it.
#[test]
fn without_animation_shows_the_slide_as_it_stands() {
    let mut doc = SlideDocument::create("Still.kslide", 960, 540).unwrap();
    run(&mut doc, "slide.new", json!({ "layout": "blank" }));
    let (comes, goes) = (block(&mut doc, 60, 60), block(&mut doc, 600, 300));
    run(&mut doc, "animation.add", json!({ "ids": [comes], "effect": "fade" }));
    run(&mut doc, "animation.add", json!({ "ids": [goes], "effect": "flyOut" }));
    let both = |picture: &[u8]| (red(picture, 160, 135), red(picture, 700, 375));

    let played = doc.slide_playback(1, 0, Some(&[])).unwrap();
    assert_eq!(played["cues"], json!([]));
    assert!(played["steps"].as_array().unwrap().iter().all(|step| step["length"] == 0.0), "{played}");
    assert_eq!(both(&doc.render_slide_played(1, WIDTH, &[], None, Some(&[])).unwrap()), (true, true));
    assert_eq!(both(&doc.render_slide_part(1, WIDTH, None, true).unwrap()), (true, true));
    for kind in ["fade", "morph"] {
        let of = |steps| doc.render_transition((Some(0), None), (1, steps), WIDTH, (kind, ""), 0.999).unwrap();
        assert_eq!(both(&of(None)), (true, true), "{kind}");
        // With them, the one that comes in is not there yet.
        assert_eq!(both(&of(Some(&[]))), (false, true), "{kind}");
    }
}

/// How long a slide that goes on by itself is there is one rule for the show and for a film of it.
#[test]
fn a_film_shows_a_slide_as_long_as_the_show() {
    const FPS: u32 = 20;
    let mut doc = SlideDocument::create("Timed.kslide", 960, 540).unwrap();
    let id = block(&mut doc, 100, 100);
    for (transition, after, animations) in
        [(0, 400, &[][..]), (500, 400, &[]), (500, 0, &[300, 200]), (300, 250, &[200, 200]), (300, 900, &[200, 200]), (700, 0, &[])]
    {
        run(&mut doc, "transition.set", json!({ "kind": if transition == 0 { "none" } else { "push" }, "duration": transition.max(100) }));
        run(&mut doc, "transition.timing", json!({ "advanceAfter": after }));
        for (at, duration) in animations.iter().enumerate() {
            let start = ["withPrevious", "onClick"][at];
            run(&mut doc, "animation.add", json!({ "ids": [id], "effect": "spin", "start": start, "duration": duration }));
        }
        let show = doc.slide_playback(0, 0, None).unwrap();
        let comes = if show["transition"]["kind"] == "none" { 0.0 } else { show["transition"]["duration"].as_f64().unwrap() };
        let there = comes + show["stay"].as_f64().unwrap();
        assert_eq!(there, f64::from(transition + after.max(animations.iter().sum())), "{show}");
        let film = run(&mut doc, "file.export", json!({ "format": "mp4", "fps": FPS, "secondsPerSlide": 3, "scale": 0.1 }));
        let bytes = Arc::new(kition_slide_engine::cmd::base64_decode(film["data"].as_str().unwrap()).unwrap());
        let pictures = kition_slide_media::probe(&bytes).unwrap().video.unwrap().frames;
        assert_eq!(pictures as f64, (there / 1000.0 * f64::from(FPS)).round(), "{transition} ms, then {after} ms or {animations:?}");
        if !animations.is_empty() {
            run(&mut doc, "animation.remove", json!({ "indices": (0..animations.len()).collect::<Vec<_>>() }));
        }
    }
    run(&mut doc, "transition.timing", json!({ "advanceAfter": null }));
    assert_eq!(doc.slide_playback(0, 0, None).unwrap()["stay"], Value::Null, "one without a time waits for a click");
}

/// The show tells which slides are set up for it, as the Slide Show tab shows.
#[test]
fn a_show_says_its_range() {
    let mut doc = SlideDocument::create("Range.kslide", 960, 540).unwrap();
    for _ in 0..3 {
        run(&mut doc, "slide.new", json!({ "layout": "blank" }));
    }
    assert_eq!(doc.show_plan().unwrap()["range"], Value::Null);
    run(&mut doc, "show.setup", json!({ "range": { "first": 2, "last": 3 } }));
    let plan = doc.show_plan().unwrap();
    assert_eq!((&plan["range"], &plan["slides"]), (&json!({ "first": 2, "last": 3 }), &json!([1, 2])));
    run(&mut doc, "show.setup", json!({ "range": null }));
    assert_eq!(doc.show_plan().unwrap()["slides"], json!([0, 1, 2, 3]));
}
