//! `font.embed`: a font file from the workspace or from base64 bytes becomes one of the deck's
//! embedded fonts, its text is drawn with it, a font whose licence forbids embedding is refused,
//! and a `.pptx` written from the deck holds the font.
use kition_slide_engine::Session;
use kition_slide_engine::cmd::base64_encode;
use serde_json::json;

const HACK: &[u8] = include_bytes!("../../../../assets/fonts/Hack-Regular.ttf");

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Where table `tag` of a single font starts.
fn table_at(font: &[u8], tag: &[u8; 4]) -> usize {
    (0..usize::from(be16(font, 4))).map(|i| 12 + 16 * i).find(|r| &font[*r..*r + 4] == tag).map(|r| be32(font, r + 8) as usize).unwrap()
}

/// A `name` table of Windows Unicode records (language, name id, text).
fn name_table(records: &[(u16, u16, &str)]) -> Vec<u8> {
    let mut strings = Vec::new();
    let mut table = Vec::new();
    table.extend_from_slice(&0u16.to_be_bytes());
    table.extend_from_slice(&(records.len() as u16).to_be_bytes());
    table.extend_from_slice(&((6 + 12 * records.len()) as u16).to_be_bytes());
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

/// Hack with another `name` table: a family no machine has, named in English and in Chinese, its
/// typographic family apart from its family (as a weight of a larger family names itself).
fn test_font() -> Vec<u8> {
    let name = name_table(&[
        (0x0409, 1, "Kition Embed W3"),
        (0x0409, 2, "Regular"),
        (0x0409, 4, "Kition Embed W3"),
        (0x0409, 5, "Version 1.0"),
        (0x0409, 16, "Kition Embed"),
        (0x0409, 17, "W3"),
        (0x0804, 1, "测试体 W3"),
        (0x0804, 2, "Regular"),
        (0x0804, 4, "测试体 W3"),
        (0x0804, 16, "测试体"),
        (0x0804, 17, "W3"),
    ]);
    // The table directory with `name` moved to the end, its old bytes left where they were.
    let mut font = HACK.to_vec();
    while !font.len().is_multiple_of(4) {
        font.push(0);
    }
    let at = font.len() as u32;
    font.extend_from_slice(&name);
    let record = (0..usize::from(be16(HACK, 4))).map(|i| 12 + 16 * i).find(|r| &HACK[*r..*r + 4] == b"name").unwrap();
    font[record + 8..record + 12].copy_from_slice(&at.to_be_bytes());
    font[record + 12..record + 16].copy_from_slice(&(name.len() as u32).to_be_bytes());
    font
}

/// `font` with its OS/2 fsType set to `fs_type`.
fn with_fs_type(font: &[u8], fs_type: u16) -> Vec<u8> {
    let mut font = font.to_vec();
    let at = table_at(&font, b"OS/2") + 8;
    font[at..at + 2].copy_from_slice(&fs_type.to_be_bytes());
    font
}

fn embedded(s: &Session) -> Vec<(String, Vec<u8>)> {
    let doc = &s.doc().unwrap().doc;
    doc.embedded_fonts.iter().map(|(family, media)| (family.clone(), doc.media(*media).unwrap().data.to_vec())).collect()
}

#[test]
fn a_font_from_data_is_embedded_once_and_undone_in_one_step() {
    let font = test_font();
    let mut s = Session::with_new();
    let answer = s.execute("font.embed", &json!({ "name": "KitionEmbed-W3.ttf", "data": base64_encode(&font) })).unwrap();
    assert_eq!(answer, json!({ "families": ["Kition Embed W3"] }));
    assert_eq!(embedded(&s), vec![("Kition Embed W3".to_owned(), font.clone())]);
    // The same font again changes nothing and answers the same.
    let before = s.doc().unwrap().doc.clone();
    let again = s.execute("font.embed", &json!({ "data": base64_encode(&font) })).unwrap();
    assert_eq!(again, answer);
    assert!(std::sync::Arc::ptr_eq(&before, &s.doc().unwrap().doc), "a font embedded already is no edit");
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(embedded(&s).is_empty(), "one undo takes the font out again");
}

#[test]
fn the_family_the_deck_asks_for_names_the_font_and_draws_its_text() {
    let font = test_font();
    let mut s = Session::with_new();
    let id =
        s.execute("textBox.insert", &json!({ "frame": {"x": 40, "y": 40, "width": 400, "height": 60}, "text": "Embedded" })).unwrap()["id"].clone();
    s.execute("format.fontName", &json!({ "ids": [id], "fontFamily": "测试体 W3" })).unwrap();
    let answer = s.execute("font.embed", &json!({ "name": "TestW3.ttf", "data": base64_encode(&font) })).unwrap();
    assert_eq!(answer, json!({ "families": ["测试体 W3"] }), "the name the deck uses, not the English one");
    let db = kition_slide_fonts::FontDb::global();
    // Found by its family name (name ID 1) in either language, not only by its typographic family.
    for family in ["测试体 W3", "Kition Embed W3"] {
        assert!(db.has_family(family), "{family}");
        assert_eq!(db.face(family, "Regular").data(), font.as_slice(), "{family} is drawn with the embedded face");
    }
}

/// The font a host lends at `fonts/Test.ttf`; any other path is refused.
fn lend(path: &str) -> Result<Vec<u8>, String> {
    if path == "fonts/Test.ttf" { Ok(test_font()) } else { Err(format!("{path}: not lent")) }
}

#[test]
fn a_font_from_a_path_is_read_through_the_host() {
    let mut s = Session::with_new();
    s.set_host_files_only(true);
    s.set_host_reader(Some(lend));
    let answer = s.execute("font.embed", &json!({ "path": "fonts/Test.ttf" })).unwrap();
    assert_eq!(answer, json!({ "families": ["Kition Embed W3"] }));
    assert_eq!(embedded(&s), vec![("Kition Embed W3".to_owned(), test_font())]);
    let doc = &s.doc().unwrap().doc;
    assert_eq!(doc.media(doc.embedded_fonts[0].1).unwrap().name, "Test.ttf");
    assert!(s.execute("font.embed", &json!({ "path": "elsewhere/Test.ttf" })).is_err(), "a path the host does not lend");
}

#[test]
fn a_font_from_a_path_on_disk() {
    let dir = std::env::temp_dir().join(format!("kition-slide-font-embed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Hack-Regular.ttf");
    std::fs::write(&path, HACK).unwrap();
    let mut s = Session::with_new();
    let answer = s.execute("font.embed", &json!({ "path": path.to_string_lossy() }));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(answer.unwrap(), json!({ "families": ["Hack"] }));
    assert_eq!(embedded(&s), vec![("Hack".to_owned(), HACK.to_vec())]);
}

#[test]
fn what_is_no_font_or_may_not_be_embedded_is_refused() {
    let mut s = Session::with_new();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";
    let error = s.execute("font.embed", &json!({ "name": "red.png", "data": png })).unwrap_err().to_string();
    assert!(error.contains("not a TrueType or OpenType font"), "{error}");
    let restricted = with_fs_type(HACK, 0x0002);
    let error = s.execute("font.embed", &json!({ "name": "Restricted.ttf", "data": base64_encode(&restricted) })).unwrap_err().to_string();
    assert!(error.contains("does not allow embedding"), "{error}");
    assert!(s.execute("font.embed", &json!({})).is_err(), "neither path nor data");
    assert!(embedded(&s).is_empty());
    // Editable embedding (fsType 8) is allowed.
    let editable = with_fs_type(HACK, 0x0008);
    s.execute("font.embed", &json!({ "name": "Editable.ttf", "data": base64_encode(&editable) })).unwrap();
    assert_eq!(embedded(&s).len(), 1);
}

#[test]
fn a_pptx_holds_the_font_and_reads_it_back_once() {
    let font = test_font();
    let mut s = Session::with_new();
    s.execute("font.embed", &json!({ "name": "Test.ttf", "data": base64_encode(&font) })).unwrap();
    let doc = s.doc().unwrap().doc.clone();
    let first = kition_slide_pptx::import(&kition_slide_pptx::export(&doc).unwrap()).unwrap();
    let fonts = |p: &kition_slide_model::SlideFile| -> Vec<(String, Vec<u8>)> {
        p.embedded_fonts.iter().map(|(family, media)| (family.clone(), p.media(*media).unwrap().data.to_vec())).collect()
    };
    assert_eq!(fonts(&first), vec![("Kition Embed W3".to_owned(), font.clone())]);
    let second = kition_slide_pptx::import(&kition_slide_pptx::export(&first).unwrap()).unwrap();
    assert_eq!(fonts(&second), fonts(&first), "a second write and read neither loses nor repeats it");
    // Opened from the file, the deck draws with it as well.
    let mut opened = Session::with_new();
    let data = kition_slide_pptx::export(&second).unwrap();
    opened.execute("file.openBytes", &json!({ "name": "Deck.pptx", "data": base64_encode(&data) })).unwrap();
    assert_eq!(opened.doc().unwrap().doc.embedded_fonts.len(), 1);
}

#[test]
fn a_chinese_deck_embeds_under_the_chinese_family_name() {
    let font = test_font();
    let mut s = Session::with_new();
    s.execute("textBox.insert", &json!({ "frame": {"x": 40, "y": 40, "width": 400, "height": 60}, "text": "年度回顾" })).unwrap();
    let answer = s.execute("font.embed", &json!({ "name": "TestW3.ttf", "data": base64_encode(&font) })).unwrap();
    assert_eq!(answer, json!({ "families": ["测试体 W3"] }), "the deck's language picks the name");
    // The typographic family the deck asks for is a name too.
    let mut s = Session::with_new();
    let id =
        s.execute("textBox.insert", &json!({ "frame": {"x": 40, "y": 40, "width": 400, "height": 60}, "text": "Embedded" })).unwrap()["id"].clone();
    s.execute("format.fontName", &json!({ "ids": [id], "fontFamily": "Kition Embed" })).unwrap();
    let answer = s.execute("font.embed", &json!({ "name": "TestW3.ttf", "data": base64_encode(&font) })).unwrap();
    assert_eq!(answer, json!({ "families": ["Kition Embed"] }));
}

#[test]
fn family_names_the_font_and_draws_text_set_in_it() {
    let font = test_font();
    let mut s = Session::with_new();
    let answer = s.execute("font.embed", &json!({ "name": "TestW3.ttf", "data": base64_encode(&font), "fontFamily": "Brand Sans Test" })).unwrap();
    assert_eq!(answer, json!({ "families": ["Brand Sans Test"] }));
    assert_eq!(embedded(&s), vec![("Brand Sans Test".to_owned(), font.clone())]);
    let db = kition_slide_fonts::FontDb::global();
    assert!(db.has_family("Brand Sans Test"));
    assert_eq!(db.face("Brand Sans Test", "Regular").data(), font.as_slice());
    // A .pptx names it by that family.
    let doc = s.doc().unwrap().doc.clone();
    let back = kition_slide_pptx::import(&kition_slide_pptx::export(&doc).unwrap()).unwrap();
    assert_eq!(back.embedded_fonts.iter().map(|(f, _)| f.as_str()).collect::<Vec<_>>(), ["Brand Sans Test"]);
    assert!(s.execute("font.embed", &json!({ "data": base64_encode(&font), "fontFamily": 3 })).is_err());
}
