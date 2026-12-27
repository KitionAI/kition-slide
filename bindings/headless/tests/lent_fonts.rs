//! The fonts installed where the host runs reach a presentation (engine contract E9b): a host
//! that lends them (`KitManager::with_fonts`) sees Chinese text drawn, checked and exported in the
//! face the text names, by its Chinese name and out of a collection, as `微软雅黑` is installed.
//!
//! Case: `regressions/issue-host-fonts`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kition_kit::fonts::{FontFamilyEntry, FontUse};
use kition_kit_host::fonts::{FontFace, FontSource};
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use serde_json::{Value, json};

const TITLE: &str = "中文标题";

/// Fonts installed on the host: the family, its Chinese names, the file and the face's index.
struct Installed(Vec<(&'static str, &'static [&'static str], PathBuf, u32)>);

impl FontSource for Installed {
    fn families(&self) -> Vec<FontFamilyEntry> {
        let names = |chinese: &[&str]| chinese.iter().map(|name| (*name).into()).collect();
        self.0.iter().map(|(family, chinese, ..)| FontFamilyEntry { font_family: (*family).into(), local_names: names(chinese) }).collect()
    }

    fn faces(&self, wanted: &FontUse) -> Vec<FontFace> {
        let named = |name: &str| wanted.font_family.eq_ignore_ascii_case(name);
        let found = self.0.iter().filter(|(family, chinese, ..)| named(family) || chinese.iter().any(|name| named(name)));
        found
            .map(|(family, _, path, index)| FontFace { path: path.clone(), font_family: (*family).into(), weight: 400, italic: false, index: *index })
            .collect()
    }
}

fn u32_at(font: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(font[at..at + 4].try_into().unwrap())
}

/// Where the record of table `tag` is in the font's directory.
fn record(font: &[u8], tag: &[u8; 4]) -> usize {
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    (0..count).map(|i| 12 + 16 * i).find(|r| &font[*r..*r + 4] == tag).unwrap()
}

/// `font` as another family, named in English and in Chinese (Traditional first, when there are two
/// names), with the licence bits `fs_type`.
fn renamed(font: &[u8], family: &str, chinese: &[&str], postscript: &str, fs_type: u16) -> Vec<u8> {
    let mut records = vec![(0x0409u16, 1u16, family), (0x0409, 2, "Regular"), (0x0409, 6, postscript)];
    let languages = [0x0404u16, 0x0804];
    records.extend(languages[languages.len() - chinese.len()..].iter().zip(chinese).map(|(language, name)| (*language, 1, *name)));
    let (mut table, mut strings) = (Vec::new(), Vec::new());
    for v in [0, records.len() as u16, (6 + 12 * records.len()) as u16] {
        table.extend_from_slice(&v.to_be_bytes());
    }
    for (language, id, text) in records {
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, language, id, utf16.len() as u16, strings.len() as u16] {
            table.extend_from_slice(&v.to_be_bytes());
        }
        strings.extend_from_slice(&utf16);
    }
    table.extend_from_slice(&strings);
    let mut font = font.to_vec();
    font.resize(font.len().next_multiple_of(4), 0);
    let (at, name) = (font.len() as u32, record(&font, b"name"));
    font.extend_from_slice(&table);
    font[name + 8..name + 12].copy_from_slice(&at.to_be_bytes());
    font[name + 12..name + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
    let licence = u32_at(&font, record(&font, b"OS/2") + 8) as usize + 8;
    font[licence..licence + 2].copy_from_slice(&fs_type.to_be_bytes());
    font
}

/// A collection of `fonts`.
fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
    let mut file = b"ttcf\x00\x01\x00\x00".to_vec();
    file.extend_from_slice(&(fonts.len() as u32).to_be_bytes());
    let mut at = 12 + 4 * fonts.len();
    for font in fonts {
        file.extend_from_slice(&(at as u32).to_be_bytes());
        at += font.len().next_multiple_of(4);
    }
    for font in fonts {
        let base = file.len() as u32;
        let mut font = font.clone();
        for i in 0..usize::from(u16::from_be_bytes([font[4], font[5]])) {
            let offset = 12 + 16 * i + 8;
            let to = u32_at(&font, offset) + base;
            font[offset..offset + 4].copy_from_slice(&to.to_be_bytes());
        }
        font.resize(font.len().next_multiple_of(4), 0);
        file.extend_from_slice(&font);
    }
    file
}

async fn call(kits: &KitManager, tool: &str, input: Value) -> Value {
    match tools::call_as(kits, tool, &input, CallOptions::default(), "author").await.unwrap() {
        Ok(answer) => answer.output,
        Err(error) => panic!("{tool}: {}", error.message),
    }
}

/// A new deck with the title in `family`, checked and exported: what the run and the check
/// answered, and the PDF.
async fn titled(kits: &KitManager, workspace: &Path, name: &str, family: &str) -> (Value, Value, Vec<u8>) {
    let (deck, pdf) = (format!("{name}.pptx"), format!("{name}.pdf"));
    call(kits, "slide_create", json!({ "path": deck })).await;
    let seen = call(kits, "slide_inspect", json!({ "path": deck })).await;
    let slide = parts::slide_ids(&workspace.join(&deck))[0].clone();
    let run = json!({ "text": TITLE, "fontFamily": family, "fontFamilyEastAsian": family });
    let ran = call(
        kits,
        "slide_run",
        json!({
            "path": deck,
            "basis": seen["revision"],
            "target": { "id": slide },
            "steps": [{
                "command": "drawing.insert",
                "params": {
                    "kind": "textBox",
                    "frame": { "x": 60, "y": 60, "width": 600, "height": 80 },
                    "text": { "paragraphs": [{ "runs": [run] }] }
                }
            }]
        }),
    )
    .await;
    assert_eq!(ran["saved"], true, "{ran}");
    let check = call(kits, "slide_check", json!({ "path": deck })).await;
    call(kits, "kit_export", json!({ "path": deck, "to": pdf })).await;
    let pdf = std::fs::read(workspace.join(pdf)).unwrap();
    (ran, check, pdf)
}

fn holds(pdf: &[u8], text: &str) -> bool {
    pdf.windows(text.len()).any(|window| window == text.as_bytes())
}

#[tokio::test(flavor = "multi_thread")]
async fn chinese_text_is_drawn_checked_and_exported_in_the_fonts_the_host_lends() {
    let fonts = std::env::var_os("KITION_RESOURCES_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../kition-resources")));
    let han = std::fs::read(fonts.join("fonts/ma-shan-zheng/MaShanZheng-Regular.ttf")).expect("needs the kition-resources checkout");
    let installed = tempfile::tempdir().unwrap();
    let hei = installed.path().join("hei.ttc");
    let song = renamed(kition_slide_fonts::HACK_REGULAR, "Kition Test Song", &["测试宋体"], "KitionTestSong", 8);
    std::fs::write(&hei, collection(&[song, renamed(&han, "Kition Test Hei", &["测试黑体"], "KitionTestHei", 8)])).unwrap();
    let kai = installed.path().join("kai.ttf");
    let (hei_names, kai_names): (&[&str], &[&str]) = (&["测试黑体"], &["測試楷體", "测试楷体"]);
    std::fs::write(&kai, renamed(&han, "Kition Test Kai", kai_names, "KitionTestKai", 2)).unwrap();
    let source = Installed(vec![("Kition Test Hei", hei_names, hei, 1), ("Kition Test Kai", kai_names, kai, 0)]);

    let workspace = tempfile::tempdir().unwrap();
    let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
    let program = PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"));
    let kits = KitManager::new(Some(workspace.path().to_owned()), vec![(definition, Some(program))]).with_fonts(Arc::new(source));

    let (ran, check, pdf) = titled(&kits, workspace.path(), "Hei", "测试黑体").await;
    assert!(!ran.to_string().contains("not installed"), "a font the host lends is not said to be missing: {ran}");
    assert!(!check.to_string().contains("slide.font-substituted"), "{check}");
    assert!(holds(&pdf, "KitionTestHei"), "the PDF carries the font the title names");
    assert!(holds(&pdf, "/ToUnicode"), "its text can be read back");

    // A font whose licence forbids embedding is drawn, and stays out of the file. It is known by its
    // Simplified Chinese name too, which comes after the Traditional one.
    let (ran, check, pdf) = titled(&kits, workspace.path(), "Kai", "测试楷体").await;
    assert!(!ran.to_string().contains("not installed"), "every name of a font the host lends is known: {ran}");
    assert!(!check.to_string().contains("slide.font-substituted"), "{check}");
    assert!(!holds(&pdf, "KitionTestKai"), "a restricted font is not embedded");
    assert!(holds(&pdf, "/ToUnicode"), "its text can still be read back");

    // A font nobody has is still reported.
    let (_, check, _) = titled(&kits, workspace.path(), "Missing", "Kition Test Missing").await;
    assert!(check.to_string().contains("slide.font-substituted"), "{check}");
    kits.shutdown().await;
}
