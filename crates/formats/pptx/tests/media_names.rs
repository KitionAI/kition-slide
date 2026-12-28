//! What a picture, a sound or a film is called is kept in a `.pptx`, whose parts are called as every
//! program can read them: a name with a space or in another script, and one that two pictures have.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;

use kition_slide_model::style::{picture_fill, picture_media};
use kition_slide_model::{MediaClip, Shape, ShapeKind, SlideFile, Xfrm, defaults};

const SLIDE: &str = "ppt/slides/slide1.xml";

fn picture(seed: u8) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n".as_slice(), &[seed; 40]].concat()
}

/// A slide with a picture of each name in `pictures`, a sound and a film whose picture has a name too.
fn deck(pictures: &[(&str, &str)]) -> SlideFile {
    let mut deck = defaults::new_slide_file(None);
    let mut kinds: Vec<ShapeKind> = Vec::new();
    for (seed, (name, content_type)) in (1u8..).zip(pictures) {
        let media = deck.add_media(name, content_type, picture(seed));
        kinds.push(ShapeKind::Picture { fill: picture_fill(media) });
    }
    let sound = deck.add_media("our voices.wav", "audio/wav", b"RIFF....WAVE sound".to_vec());
    kinds.push(ShapeKind::Media(MediaClip { media: sound, volume: 1.0, ..Default::default() }));
    let film = deck.add_media("the opening.mp4", "video/mp4", b"....ftypmp42 film".to_vec());
    let poster = deck.add_media("the opening.png", "image/png", picture(200));
    kinds.push(ShapeKind::Media(MediaClip { media: film, video: true, poster: Some(poster), volume: 1.0, ..Default::default() }));
    let slide = Arc::make_mut(&mut deck.slides[0]);
    slide.shapes = kinds
        .into_iter()
        .enumerate()
        .map(|(at, kind)| Shape {
            id: kition_slide_model::ShapeId(u32::try_from(at).unwrap() + 2),
            name: format!("Object {at}"),
            xfrm: Some(Xfrm::new(20.0 * at as f64, 20.0, 60.0, 40.0)),
            kind,
            ..Default::default()
        })
        .collect();
    deck.fix_next_id();
    deck
}

/// What each object of the first slide shows and plays is called, in the order of the slide.
fn names(deck: &SlideFile) -> Vec<String> {
    let name = |id| deck.media(id).expect("the media item").name.clone();
    deck.slides[0]
        .shapes
        .iter()
        .flat_map(|shape| match &shape.kind {
            ShapeKind::Picture { fill } => vec![name(picture_media(fill))],
            ShapeKind::Media(clip) => clip.poster.into_iter().chain([clip.media]).map(name).collect(),
            other => panic!("neither a picture nor a clip: {other:?}"),
        })
        .collect()
}

#[test]
fn pictures_sounds_and_films_keep_their_names_in_a_pptx() {
    let given = [
        ("plain.png", "image/png"),
        ("photo.jpg", "image/jpeg"),
        ("picture 10.png", "image/png"),
        ("\u{3b1}\u{3b2}\u{3b3} & \"d\".png", "image/png"),
        ("plain.png", "image/png"),
        ("no extension", "image/png"),
    ];
    let mut expected: Vec<&str> = given.iter().map(|(name, _)| *name).collect();
    expected.extend(["our voices.wav", "the opening.png", "the opening.mp4"]);
    let deck = deck(&given);
    let bytes = kition_slide_pptx::export(&deck).expect("export");
    let again = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(names(&again), expected);
    assert_eq!(common::text(&kition_slide_pptx::export(&again).expect("export"), SLIDE), common::text(&bytes, SLIDE));
    // The parts are called as every program reads them, and only an item that is called otherwise says so.
    let parts: Vec<String> = common::parts(&bytes).into_iter().map(|(name, _)| name).filter(|name| name.starts_with("ppt/media/")).collect();
    assert!(parts.iter().all(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))), "{parts:?}");
    assert!(["ppt/media/plain.png", "ppt/media/photo.jpg"].iter().all(|own| parts.iter().any(|name| name == own)), "{parts:?}");
    let slide = common::text(&bytes, SLIDE);
    assert_eq!((slide.matches("name=\"plain.png\"").count(), slide.matches("name=\"photo.jpg\"").count()), (1, 0), "{slide}");
}

/// Another program put another picture in the part: it is not called what the first one was.
#[test]
fn a_replaced_picture_has_not_the_name_of_the_first() {
    let bytes = kition_slide_pptx::export(&deck(&[("picture 10.png", "image/png")])).expect("export");
    let part = common::parts(&bytes).into_iter().find(|(_, data)| *data == picture(1)).expect("the picture's part").0;
    let replaced = common::repack(&bytes, |parts| {
        for (name, data) in parts.iter_mut() {
            if *name == part {
                data.push(0);
            }
        }
    });
    let read = kition_slide_pptx::import(&replaced).expect("import");
    assert_eq!(format!("ppt/media/{}", names(&read)[0]), part);
}
