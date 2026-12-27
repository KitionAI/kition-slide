//! Faces a host lends (engine contract E9b).

use super::*;

/// A `name` table: (language, name id, text) records, Windows Unicode.
fn name_table(records: &[(u16, u16, &str)]) -> Vec<u8> {
    let mut strings: Vec<u8> = Vec::new();
    let mut table = Vec::new();
    for v in [0, records.len() as u16, (6 + 12 * records.len()) as u16] {
        table.extend_from_slice(&v.to_be_bytes());
    }
    for (language, id, text) in records {
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, *language, *id, utf16.len() as u16, strings.len() as u16] {
            table.extend_from_slice(&v.to_be_bytes());
        }
        strings.extend_from_slice(&utf16);
    }
    table.extend_from_slice(&strings);
    table
}

/// Where the record of table `tag` is in the font's directory.
fn record(font: &[u8], tag: &[u8; 4]) -> usize {
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    (0..count).map(|i| 12 + 16 * i).find(|r| &font[*r..*r + 4] == tag).unwrap()
}

/// `font` under another family, in English and in Chinese.
fn renamed(font: &[u8], family: &str, chinese: &str) -> Vec<u8> {
    let name = name_table(&[(0x0409, 1, family), (0x0409, 2, "Regular"), (0x0804, 1, chinese)]);
    let mut font = font.to_vec();
    font.resize(font.len().next_multiple_of(4), 0);
    let (at, record) = (font.len() as u32, record(&font, b"name"));
    font.extend_from_slice(&name);
    font[record + 8..record + 12].copy_from_slice(&at.to_be_bytes());
    font[record + 12..record + 16].copy_from_slice(&(name.len() as u32).to_be_bytes());
    font
}

/// A collection of `fonts`.
fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
    let mut file = b"ttcf\x00\x01\x00\x00".to_vec();
    file.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
    let mut at = (12 + 4 * fonts.len()).next_multiple_of(4);
    for font in fonts {
        file.extend_from_slice(&(at as u32).to_be_bytes());
        at += font.len().next_multiple_of(4);
    }
    for font in fonts {
        let base = file.len() as u32;
        let mut font = font.clone();
        for i in 0..usize::from(u16::from_be_bytes([font[4], font[5]])) {
            let offset = 12 + 16 * i + 8;
            let to = u32::from_be_bytes(font[offset..offset + 4].try_into().unwrap()) + base;
            font[offset..offset + 4].copy_from_slice(&to.to_be_bytes());
        }
        font.resize(font.len().next_multiple_of(4), 0);
        file.extend_from_slice(&font);
    }
    file
}

fn database() -> FontDb {
    let db = FontDb::with_font_dirs(vec![]);
    db.set_system_fallback(false);
    db
}

#[test]
fn a_lent_face_is_drawn_before_the_shipped_one_of_its_name() {
    let db = database();
    let shipped = db.face("Inter", "Regular");
    assert!(!shipped.is_lent());
    let lent = renamed(crate::HACK_REGULAR, "Inter", "Inter");
    assert_eq!(db.add_lent_fonts(vec![(lent.clone(), vec![])]), 1);
    let face = db.face("Inter", "Regular");
    assert!(face.is_lent());
    assert_eq!(face.data(), lent.as_slice());
    assert_eq!(db.add_lent_fonts(vec![(lent, vec![])]), 0, "a face is lent once");
}

#[test]
fn a_collection_lends_the_faces_asked_for_by_any_of_their_names() {
    let file =
        collection(&[renamed(crate::UBUNTU_LIGHT, "Kition Test Song", "测试宋体"), renamed(crate::HACK_REGULAR, "Kition Test Hei", "测试黑体")]);
    let db = database();
    assert!(!db.has_family("测试黑体"));
    assert_eq!(db.add_lent_fonts(vec![(file.clone(), vec![1])]), 1);
    for name in ["Kition Test Hei", "测试黑体"] {
        assert!(db.has_family(name), "{name}");
        let face = db.face(name, "Regular");
        assert_eq!((face.family.as_str(), face.index()), ("Kition Test Hei", 1), "{name}");
    }
    assert!(!db.has_family("测试宋体"), "only the face asked for is added");
    assert_eq!(db.add_lent_fonts(vec![(file, vec![])]), 1, "every face, but for the one lent before");
    assert_eq!(db.face("测试宋体", "Regular").index(), 0);
}

#[test]
fn a_lent_face_never_draws_what_other_faces_lack() {
    let db = database();
    let before = db.fallback_for('A', u32::MAX).unwrap().id();
    // Thonburi is a family the kit looks for by name when a text's own font has no Thai.
    let lent = ["Kition Test Hei", "Thonburi"].map(|family| (renamed(crate::HACK_REGULAR, family, family), vec![]));
    assert_eq!(db.add_lent_fonts(lent.into()), 2);
    assert_eq!(db.fallback_for('A', u32::MAX).unwrap().id(), before, "a shipped face draws it still");
    assert!(db.face("Thonburi", "Regular").is_lent(), "text that names it is drawn with it");
    assert!(db.stand_in("Thonburi", "Regular").is_none(), "text that does not is not");
    let only = FontDb { faces: RwLock::new(db.read_faces().iter().filter(|face| face.is_lent()).cloned().collect()), ..database() };
    assert!(only.fallback_for('A', u32::MAX).is_none(), "nor with no other face");
}

#[test]
fn a_family_the_host_can_lend_is_known_by_both_its_names() {
    let db = database();
    assert!(!db.can_lend("Microsoft YaHei"));
    db.set_lendable(vec![("Microsoft YaHei".into(), vec!["微软雅黑".into()]), ("Georgia".into(), vec![])]);
    for name in ["Microsoft YaHei", "microsoft yahei", "微软雅黑", "Georgia"] {
        assert!(db.can_lend(name), "{name}");
    }
    assert!(!db.can_lend("SimSun"));
}

/// Regression (issue-font-known-by-every-name): a font gives its Traditional Chinese name before its
/// Simplified Chinese one, and the presentation names it by either.
#[test]
fn a_family_the_host_can_lend_is_known_by_every_name_it_has() {
    let db = database();
    db.set_lendable(vec![("Songti SC".into(), vec!["宋體-簡".into(), "宋体-简".into()])]);
    for name in ["Songti SC", "songti sc", "宋體-簡", "宋体-简"] {
        assert!(db.can_lend(name), "{name}");
    }
}

/// Regression (issue-embedded-font-before-the-computers): the presentation's own font draws its text,
/// not the one of that name the computer has, whichever came first and by any of its names.
#[test]
fn a_font_the_presentation_brings_is_drawn_before_a_lent_one_of_its_name() {
    let own = renamed(crate::UBUNTU_LIGHT, "Kition Test Own", "测试自带");
    let lent = renamed(crate::HACK_REGULAR, "Kition Test Own", "测试自带");
    for lent_first in [true, false] {
        let db = database();
        let lend = || assert_eq!(db.add_lent_fonts(vec![(lent.clone(), vec![])]), 1);
        if lent_first {
            lend();
            assert!(db.face("Kition Test Own", "Regular").is_lent());
        }
        assert_eq!(db.add_font_named(own.clone(), "Brand"), 1);
        if !lent_first {
            lend();
        }
        for name in ["Kition Test Own", "测试自带", "Brand"] {
            assert!(db.face(name, "Regular").data() == own.as_slice(), "{name}, lent first: {lent_first}");
        }
    }
    // A font the kit has as well, which stands for the one the presentation brings.
    let db = database();
    assert_eq!(db.add_lent_fonts(vec![(renamed(crate::HACK_REGULAR, "Inter", "Inter"), vec![])]), 1);
    assert!(db.face("Inter", "Regular").is_lent());
    assert_eq!(db.add_font_named(renamed(crate::HACK_REGULAR, "Inter", "Inter"), "Inter"), 0);
    assert!(!db.face("Inter", "Regular").is_lent());
}

#[test]
fn a_restricted_licence_forbids_embedding() {
    let with = |fs_type: u16| {
        let mut font = crate::HACK_REGULAR.to_vec();
        let at = record(&font, b"OS/2") + 8;
        let at = u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize + 8;
        font[at..at + 2].copy_from_slice(&fs_type.to_be_bytes());
        make_face(FontBytes::Owned(Arc::new(font)), 0, "Hack".into(), "Regular".into(), vec![]).unwrap().embeddable()
    };
    for (fs_type, embeddable) in [(0, true), (4, true), (8, true), (2, false), (0x0100, false), (0x0200, false)] {
        assert_eq!(with(fs_type), embeddable, "fsType {fs_type:#06x}");
    }
}

/// A face with no outline (bitmaps only) would draw nothing: the text keeps the face it has.
#[test]
fn a_face_without_outlines_is_not_taken() {
    let mut font = renamed(crate::HACK_REGULAR, "Kition Test Bitmap", "测试点阵");
    let loca = record(&font, b"loca");
    let field = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
    let (at, length) = (field(loca + 8), field(loca + 12));
    font[at..at + length].fill(0);
    let db = database();
    assert_eq!(db.add_lent_fonts(vec![(font, vec![])]), 0);
    assert!(!db.has_family("Kition Test Bitmap"));
}
