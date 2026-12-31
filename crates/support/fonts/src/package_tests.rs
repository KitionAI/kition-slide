use super::*;

/// A file of the kit's, from the kition-resources checkout.
fn read(file: &str) -> Option<Vec<u8>> {
    checkout().iter().find(|(font, _)| font.file == file).map(|(_, bytes)| bytes.to_vec())
}

/// A face as text is laid out with it.
fn measures(face: &FontFace) -> (String, String, [f64; 5], (f32, bool), Vec<([u8; 4], f32)>) {
    let units = [face.upem, face.ascent, face.descent, face.cap_height, face.x_height];
    (face.family.clone(), face.style.clone(), units, (face.weight, face.italic), face.coords.clone())
}

#[test]
fn a_font_to_come_measures_as_its_file_does() {
    let db = FontDb::with_font_dirs(Vec::new());
    db.keep_and_add(|_| false, to_come());
    for (at, shipped) in PACKAGE.iter().enumerate() {
        let font = shipped.font;
        let Some(bytes) = read(font.file) else {
            eprintln!("skipped: no {} in the kition-resources checkout", font.file);
            return;
        };
        let stood = FontFace::to_come(at, shipped);
        let axes = db.axes(font.family, stood[0].style.as_str());
        let before: Vec<_> = db.read_faces().iter().map(|face| measures(face)).collect();
        assert_eq!(db.settle_package(at, bytes), stood.len(), "{}", font.file);
        let faces: Vec<Arc<FontFace>> = db.read_faces().clone();
        assert_eq!(faces.iter().map(|face| measures(face)).collect::<Vec<_>>(), before, "{}: in the same places", font.file);
        assert_eq!(db.axes(font.family, stood[0].style.as_str()), axes, "{}", font.file);
        let own = faces.iter().find(|face| face.family == font.family && face.style == stood[0].style).unwrap();
        assert!(own.place_to_come().is_none() && font.names.iter().all(|name| own.is_named(name)), "{}", font.file);
        for c in (0..=0x10_FFFF).filter_map(char::from_u32) {
            assert_eq!(own.covers(c), stood[0].covers(c), "{} {c:?}", font.file);
        }
    }
}

/// A radical of Chinese characters, which text copied out of a PDF often holds for the ideograph, is
/// drawn with the ideograph by a font without it, before the font came and after. The text keeps its
/// own character.
#[test]
fn a_radical_is_drawn_with_the_ideograph_it_looks_like() {
    let db = FontDb::with_font_dirs(Vec::new());
    db.set_system_fallback(false);
    db.keep_and_add(|_| false, to_come());
    let (radicals, ideographs) = ("\u{2f45}\u{2f2f}\u{2ed3}", "\u{65b9}\u{5de5}\u{957f}");
    let droid = PACKAGE.iter().position(|shipped| shipped.font.family == "Droid Sans Fallback").unwrap();
    let set = |text: &str| {
        let face = db.fallback_for(text.chars().next().unwrap(), u32::MAX).unwrap();
        assert_eq!(face.family, "Droid Sans Fallback");
        crate::shape_range(&face, text, 0..text.len(), &crate::ShapeParams::default(), |c| c)
    };
    for (radical, ideograph) in radicals.chars().zip(ideographs.chars()) {
        assert_eq!(db.fallback_for(radical, u32::MAX).unwrap().drawn_as(radical), ideograph);
        assert_eq!(db.face("Inter", "Regular").drawn_as(radical), radical, "a font with neither draws neither");
    }
    let drawn = |glyphs: Vec<crate::ShapedGlyph>| glyphs.into_iter().map(|glyph| (glyph.gid, glyph.cluster, glyph.x_advance)).collect::<Vec<_>>();
    let before = drawn(set(radicals));
    assert!(before == drawn(set(ideographs)) && before[0].0 == u32::from('\u{65b9}'), "{before:?}");
    let Some(bytes) = read(PACKAGE[droid].font.file) else {
        eprintln!("skipped the rest: no Droid Sans Fallback in the kition-resources checkout");
        return;
    };
    db.settle_package(droid, bytes);
    let after = drawn(set(radicals));
    assert!(after == drawn(set(ideographs)) && after.iter().all(|(gid, ..)| *gid != 0), "{after:?}");
}

#[test]
fn a_file_that_cannot_be_read_leaves_no_face_and_no_name() {
    let db = FontDb::with_font_dirs(Vec::new());
    db.set_system_fallback(false);
    db.keep_and_add(|_| true, to_come());
    let nanum = PACKAGE.iter().position(|shipped| shipped.font.family == "NanumGothic").unwrap();
    assert_eq!(db.fallback_for('\u{C548}', u32::MAX).map(|face| face.family.clone()).as_deref(), Some("NanumGothic"));
    let others = db.read_faces().iter().filter(|face| face.place_to_come() != Some(nanum)).count();
    assert_eq!(db.settle_package(nanum, Vec::new()), 0);
    assert_eq!(db.read_faces().len(), others);
    assert!(db.read_faces().iter().all(|face| face.place_to_come() != Some(nanum)));
}

#[test]
fn a_guess_leaves_marks_and_joiners_no_room() {
    assert_eq!(
        guessed_width(&NANUM_GOTHIC_REGULAR, '\u{C548}'),
        f64::from(NANUM_GOTHIC_REGULAR.full_width.unwrap()) / 1000.0,
        "the width the font has"
    );
    for (c, width) in [('a', 0.5), ('\u{4E2D}', 1.0), ('\u{C548}', 1.0), ('\u{2014}', 0.5), ('\u{0301}', 0.0), ('\u{200D}', 0.0), ('\u{FF66}', 0.5)] {
        assert_eq!(guessed_width(&INTER_VARIABLE, c), width, "{c:?}");
    }
}

/// Emoji have a face of the kit, a sign U+FE0F follows too, which keeps to itself: a digit beside one is
/// the text's.
#[test]
fn emoji_are_drawn_in_colour_by_a_font_of_the_kit() {
    let db = FontDb::with_font_dirs(Vec::new());
    db.set_system_fallback(false);
    db.keep_and_add(|_| false, to_come());
    let inter = db.face("Inter", "Regular");
    let picked = |cluster: &str| {
        let cluster: Vec<char> = cluster.chars().collect();
        db.cascade(&cluster, std::slice::from_ref(&inter), "Regular")
    };
    let all_picked = || {
        for emoji in ["\u{1f680}", "\u{1f469}\u{200d}\u{1f4bb}", "\u{1f1ef}\u{1f1f5}", "1\u{fe0f}\u{20e3}", "\u{2764}\u{fe0f}"] {
            assert_eq!(picked(emoji).family, crate::EMOJI_FAMILY, "{emoji}");
        }
        let emoji = picked("\u{1f680}");
        assert!(emoji.is_emoji() && !emoji.goes_on(&[' ']) && !emoji.goes_on(&['2']), "the text goes on in its own face");
        assert!(inter.goes_on(&['2']) && !inter.goes_on(&['2', '\u{fe0f}', '\u{20e3}']));
        assert_eq!(picked("2").family, "Inter");
        emoji
    };
    let to_come = all_picked();
    assert!(!to_come.is_in_colour(to_come.glyph_for('\u{1f680}')), "nothing to draw yet");
    let at = PACKAGE.iter().position(|shipped| shipped.font.family == crate::EMOJI_FAMILY).unwrap();
    let Some(bytes) = read(PACKAGE[at].font.file) else { return };
    assert_eq!(db.settle_package(at, bytes), 1);
    let emoji = all_picked();
    let rocket = emoji.glyph_for('\u{1f680}');
    assert!(rocket != 0 && emoji.is_in_colour(rocket) && !emoji.is_in_colour(0));
    assert_eq!((emoji.file().as_ref().as_ref(), inter.is_in_colour(rocket)), (emoji.data(), false));
}
