//! `slide_export` of a movie longer than one message of the Kit Process Protocol (64 MiB, 48 MB of a
//! file in base64), through the kits' MCP server's tools and the `kition-slide` executable: the answer
//! comes in parts (the feature `answer.parts`), and the file is a whole movie. The host skipped such an
//! answer, and the export never ended (case `regressions/issue-large-movie-in-one-message`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::control::Limits;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_slide_engine::cmd::base64_encode;
use kition_slide_kit::SlideDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");
/// In base64 this is more than a message holds.
const MORE_THAN_A_MESSAGE: usize = 48 << 20;
/// Slides of two million points each, one picture of the movie each, of some 2.5 MB.
const SLIDES: usize = 32;

/// A picture as large as the movie's in black, white and the six colours between, in no order: what a
/// movie holds least well.
fn noise(seed: u64) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64 ^ seed.wrapping_mul(0x2545_f491_4f6c_dd1d);
    let picture = image::RgbImage::from_fn(1920, 1080, |_, _| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        image::Rgb([0, 1, 2].map(|bit| if state >> (40 + bit) & 1 == 1 { 255 } else { 0 }))
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// Two slides, each filled by a noise of its own, again and again: no picture of the movie is like the
/// one before it.
fn deck() -> Vec<u8> {
    let mut doc = SlideDocument::create("Noise.pptx", 960, 540).unwrap();
    doc.execute("slide.layout", json!({ "layout": "blank" })).unwrap();
    let whole = json!({ "x": 0, "y": 0, "width": 960, "height": 540 });
    for seed in 1..=2 {
        if seed > 1 {
            doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
        }
        doc.execute("image.insert", json!({ "name": format!("noise{seed}.png"), "data": base64_encode(&noise(seed)), "frame": whole })).unwrap();
    }
    let slides = |doc: &mut SlideDocument| doc.execute("file.inspect", json!({})).unwrap()["slides"].as_array().unwrap().clone();
    let pair: Vec<_> = slides(&mut doc).iter().map(|slide| slide["id"].clone()).collect();
    for _ in 1..SLIDES / 2 {
        doc.execute("slide.duplicate", json!({ "ids": pair })).unwrap();
    }
    assert_eq!(slides(&mut doc).len(), SLIDES);
    doc.save(Some("Noise.pptx")).unwrap()
}

/// The names of the boxes an MP4 file consists of; `None` when the last one does not end with the file.
fn boxes(movie: &[u8]) -> Option<Vec<String>> {
    let (mut at, mut names) = (0, Vec::new());
    while at < movie.len() {
        let size = u32::from_be_bytes(movie.get(at..at + 4)?.try_into().ok()?);
        names.push(String::from_utf8_lossy(movie.get(at + 4..at + 8)?).into_owned());
        at += usize::try_from(size).ok().filter(|size| *size >= 8)?;
    }
    (at == movie.len()).then_some(names)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_movie_larger_than_a_message_arrives_whole() {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("Noise.pptx"), deck()).unwrap();
    let definition = KitDefinition::from_manifest_text(MANIFEST).unwrap();
    // How long a build without optimization takes to make the movie is not what is asked here.
    let limits = Limits { call_timeout: Duration::from_secs(900), ..Limits::default() };
    let kits = KitManager::new(Some(workspace.path().to_owned()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))])
        .with_limits(limits)
        .unwrap();

    // One picture of the movie for each slide, a point of the picture for each point of the noise.
    let input = json!({ "path": "Noise.pptx", "to": "Noise.mp4", "options": { "fps": 20, "secondsPerSlide": 0.05, "scale": 2, "audio": false } });
    let answer = match tools::call_as(&kits, "slide_export", &input, CallOptions::default(), "agent-me").await {
        Some(Ok(output)) => output.output,
        Some(Err(error)) => panic!("slide_export: {}", error.structured()),
        None => panic!("slide_export is no tool"),
    };
    let movie = std::fs::read(workspace.path().join("Noise.mp4")).unwrap();
    assert!(movie.len() > MORE_THAN_A_MESSAGE, "{} bytes are one message", movie.len());
    assert_eq!(answer["files"][0]["path"], "Noise.mp4", "{answer}");
    assert_eq!(answer["bytes"], json!(movie.len()), "{answer}");
    let boxes = boxes(&movie).unwrap();
    for name in ["ftyp", "moov", "mdat"] {
        assert!(boxes.iter().any(|found| found == name), "{name} is in {boxes:?}");
    }
    kits.shutdown().await;
}
