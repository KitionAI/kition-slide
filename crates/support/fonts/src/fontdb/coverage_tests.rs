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
/// (ideographs, kana, its few syllables) stays in that one, whose faces are given first. Until the
/// Korean face is there the text asks for it (`wantsFonts`), which Latin and Chinese text do not.
#[test]
fn hangul_takes_the_korean_face_and_what_the_chinese_face_draws_stays_in_it() {
    let bytes = |family: &str| {
        let font = crate::KITION_FONTS.iter().find(|font| font.family == family);
        font.unwrap_or_else(|| panic!("{family} is embedded from the kition-fonts checkout (KITION_FONTS_DIR)")).bytes.to_vec()
    };
    let db = FontDb::with_font_dirs(vec![]);
    db.set_system_fallback(false);
    db.faces.write().unwrap().retain(|face| face.is_named("Inter"));
    let inter = db.face("Inter", "Regular");
    let drawn = |c: char| db.cascade(&[c], std::slice::from_ref(&inter), "Regular");
    assert!(db.add_font(bytes(CJK_FALLBACK_FAMILY)) > 0);
    // The ideograph "middle", a hiragana, a full stop and the first syllable, "ga".
    let chinese = ['\u{4E2D}', '\u{3042}', '\u{3002}', '\u{AC00}'];
    // "annyeonghaseyo", "hangug-eo".
    let korean = "\u{C548}\u{B155}\u{D558}\u{C138}\u{C694}\u{D55C}\u{AD6D}\u{C5B4}";
    for c in chinese {
        assert_eq!(drawn(c).family, CJK_FALLBACK_FAMILY, "{c}");
    }
    assert_eq!(drawn('A').family, inter.family);
    assert!(!db.take_wanted(), "no character was missing");
    assert_eq!(drawn('\u{C548}').glyph_for('\u{C548}'), 0, "the missing-glyph box");
    assert!(db.take_wanted(), "a character no face has");
    assert!(!db.take_wanted(), "asking clears it");

    assert!(db.add_font(bytes("NanumGothic")) > 0);
    for c in korean.chars() {
        let face = drawn(c);
        assert_eq!(face.family, "NanumGothic", "{c}");
        assert_ne!(face.glyph_for(c), 0, "{c}");
    }
    for c in chinese {
        assert_eq!(drawn(c).family, CJK_FALLBACK_FAMILY, "{c}");
    }
    assert_eq!(drawn('A').family, inter.family);
    assert!(!db.take_wanted());
}
