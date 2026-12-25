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
