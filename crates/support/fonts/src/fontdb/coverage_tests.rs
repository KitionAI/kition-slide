use super::*;

fn range_font() -> Vec<u8> {
    // Derive transient test bytes from the existing openly licensed bundled font.
    // No system font, new font asset or modified font file is required.
    let mut bytes = crate::UBUNTU_LIGHT.to_vec();
    let count = usize::from(u16::from_be_bytes(bytes[4..6].try_into().unwrap()));
    let offset = bytes[12..12 + count * 16]
        .as_chunks::<16>()
        .0
        .iter()
        .find(|record| &record[..4] == b"head")
        .map(|record| u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize)
        .unwrap();
    let flags = u16::from_be_bytes(bytes[offset + 16..offset + 18].try_into().unwrap()) | (1 << 14);
    bytes[offset + 16..offset + 18].copy_from_slice(&flags.to_be_bytes());
    bytes
}

fn face(symbolic: bool) -> Arc<FontFace> {
    let bytes = if symbolic { FontBytes::Owned(Arc::new(range_font())) } else { FontBytes::Static(crate::UBUNTU_LIGHT) };
    Arc::new(make_face(bytes, 0, if symbolic { "Range Symbols" } else { "Character Face" }.into(), "Regular".into(), vec![]).unwrap())
}

#[test]
fn generic_range_font_keeps_glyph_mapping_without_claiming_coverage() {
    let symbolic = face(true);
    let normal = face(false);
    for ch in ['A', 'a', '7'] {
        assert_ne!(symbolic.glyph_for(ch), 0);
        assert_eq!(symbolic.glyph_for(ch), normal.glyph_for(ch));
        assert!(!symbolic.covers(ch));
        assert!(normal.covers(ch));
    }
    assert!(symbolic_ranges(&symbolic.skrifa().unwrap()));
    assert!(!symbolic_ranges(&normal.skrifa().unwrap()));
}

#[test]
fn range_symbols_do_not_block_later_character_fallback_or_requested_faces() {
    let db = FontDb::with_font_dirs(vec![]);
    db.set_system_fallback(false);
    let symbolic = face(true);
    let normal = face(false);
    *db.faces.write().unwrap() = vec![symbolic.clone(), normal.clone()];
    assert_eq!(db.fallback_for('A', u32::MAX).unwrap().id(), normal.id());
    assert_eq!(db.cascade(&['A'], std::slice::from_ref(&symbolic), "Regular").id(), normal.id());
    assert_eq!(db.cascade(&['A'], std::slice::from_ref(&normal), "Regular").id(), normal.id());
    assert!(!crate::covers_cluster(&symbolic, &['A']));
    *db.faces.write().unwrap() = vec![symbolic];
    assert!(db.fallback_for('A', u32::MAX).is_none());
}

/// Korean text takes the Korean face, and nothing else moves to it: what the Chinese face draws
/// (ideographs, kana, its few syllables) stays in that one, which comes first. Each is picked before
/// its file is there, and only a text that is measured asks for the file.
#[test]
fn hangul_takes_the_korean_face_and_what_the_chinese_face_draws_stays_in_it() {
    let bytes = |family: &str| {
        let font = crate::package::checkout().iter().find(|(font, _)| font.family == family);
        font.unwrap_or_else(|| panic!("{family} is in the kition-resources checkout (KITION_RESOURCES_DIR)")).1.to_vec()
    };
    let db = FontDb::with_font_dirs(vec![]);
    db.set_system_fallback(false);
    db.keep_and_add(|face| face.is_named("Inter"), crate::package::to_come());
    let inter = db.face("Inter", "Regular");
    let drawn = |c: char| db.cascade(&[c], std::slice::from_ref(&inter), "Regular");
    // The ideograph "middle", a hiragana, a full stop and the first syllable, "ga".
    let chinese = ['\u{4E2D}', '\u{3042}', '\u{3002}', '\u{AC00}'];
    // "annyeonghaseyo", "hangug-eo".
    let korean = "\u{C548}\u{B155}\u{D558}\u{C138}\u{C694}\u{D55C}\u{AD6D}\u{C5B4}";
    let as_picked = || {
        for c in chinese {
            assert_eq!(drawn(c).family, CJK_FALLBACK_FAMILY, "{c}");
        }
        for c in korean.chars() {
            let face = drawn(c);
            assert_eq!(face.family, "NanumGothic", "{c}");
            assert_ne!(face.glyph_for(c), 0, "{c}");
        }
        assert_eq!(drawn('A').family, inter.family);
        assert_eq!(drawn('\u{F8F0}').glyph_for('\u{F8F0}'), 0, "a character no face has: the missing-glyph box");
    };
    let ((), needed) = crate::package::needed_by(|| chinese.into_iter().chain(korean.chars()).for_each(|c| drop(drawn(c))));
    assert!(needed.is_empty(), "looking a face up asks for nothing: {needed:?}");
    as_picked();

    // Whichever file comes first, each text stays in its face.
    let place = |family: &str| db.face(family, "Regular").place_to_come().unwrap();
    assert_eq!(db.settle_package(place("NanumGothic"), bytes("NanumGothic")), 1);
    as_picked();
    assert_eq!(db.settle_package(place(CJK_FALLBACK_FAMILY), bytes(CJK_FALLBACK_FAMILY)), 1);
    as_picked();
    assert!(
        db.read_faces()
            .iter()
            .filter(|face| [CJK_FALLBACK_FAMILY, "NanumGothic"].contains(&face.family.as_str()))
            .all(|face| face.place_to_come().is_none())
    );
}
