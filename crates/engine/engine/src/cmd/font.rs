//! Fonts the presentation carries: `font.embed` adds a font file to the deck, so its text is drawn
//! with it here and a `.pptx` written from it holds it.

use std::collections::BTreeSet;

use kition_slide_model::{ShapeKind, SlideFile};
use kition_slide_pptx::fontdata;
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        "font.embed",
        "Embed Font",
        [],
        None,
        "{path? | data: base64, name?, fontFamily?: the name to embed every face of the file under (left out: the font's own family name the deck uses, else the one in the deck's language, else the English one)} → {families: [str]}",
        has_doc,
        embed
    )]
}

/// The family names the deck's themes and text ask for.
fn requested(doc: &SlideFile) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut take = |name: &Option<String>| {
        if let Some(name) = name.as_ref().filter(|n| !n.is_empty() && !n.starts_with('+')) {
            names.insert(name.clone());
        }
    };
    let shapes = |list: &[kition_slide_model::Shape], take: &mut dyn FnMut(&Option<String>)| {
        kition_slide_model::walk(list, &mut |shape, _| {
            if let Some(body) = &shape.text {
                for run in body.paragraphs.iter().flat_map(|p| &p.runs) {
                    take(&run.props.font_family);
                    take(&run.props.font_family_east_asian);
                    take(&run.props.font_family_complex_script);
                }
            }
            if let ShapeKind::Table(table) = &shape.kind {
                for cell in table.rows.iter().flat_map(|row| &row.cells) {
                    for run in cell.text.paragraphs.iter().flat_map(|p| &p.runs) {
                        take(&run.props.font_family);
                        take(&run.props.font_family_east_asian);
                    }
                }
            }
        });
    };
    for master in &doc.masters {
        let fonts = &master.theme.fonts;
        for family in [&fonts.major.latin, &fonts.major.east_asian, &fonts.minor.latin, &fonts.minor.east_asian] {
            take(&Some(family.clone()));
        }
        shapes(&master.shapes, &mut take);
        for layout in &master.layouts {
            shapes(&layout.shapes, &mut take);
        }
    }
    for slide in &doc.slides {
        shapes(&slide.shapes, &mut take);
    }
    names
}

/// The language the deck's text is written in, as the low bits of a Windows language id: Chinese
/// (0x04) for Han text without kana or hangul, Japanese (0x11) with kana, Korean (0x12) with
/// hangul; `None` for text in none of them.
fn deck_language(doc: &SlideFile) -> Option<u16> {
    let (mut han, mut kana, mut hangul) = (0usize, 0usize, 0usize);
    let mut count = |text: &str| {
        for c in text.chars() {
            match c as u32 {
                0x3040..=0x30FF => kana += 1,
                0xAC00..=0xD7AF | 0x1100..=0x11FF => hangul += 1,
                0x3400..=0x4DBF | 0x4E00..=0x9FFF => han += 1,
                _ => {}
            }
        }
    };
    let all = doc.masters.iter().flat_map(|m| m.layouts.iter().map(|l| &l.shapes).chain([&m.shapes])).chain(doc.slides.iter().map(|s| &s.shapes));
    for shapes in all {
        kition_slide_model::walk(shapes, &mut |shape, _| {
            if let Some(body) = &shape.text {
                count(&body.text());
            }
        });
    }
    if kana > 0 {
        Some(0x11)
    } else if hangul > 0 {
        Some(0x12)
    } else if han > 0 {
        Some(0x04)
    } else {
        None
    }
}

/// The family a face is embedded under: `fontFamily` when given; else, of its family and typographic
/// family names (`name` IDs 1 and 16, in every language the font gives), the one the deck already
/// asks for; else its family name in the deck's language ([`deck_language`]); else the US
/// English one.
fn family_for(face: &fontdata::Face, given: Option<&str>, requested: &BTreeSet<String>, language: Option<u16>) -> Option<String> {
    if let Some(given) = given {
        return Some(given.to_owned());
    }
    if let Some((_, _, name)) = face.names.iter().find(|(_, _, name)| requested.iter().any(|r| r.eq_ignore_ascii_case(name))) {
        return Some(name.clone());
    }
    if let Some(language) = language
        && let Some((_, _, name)) = face.names.iter().find(|(id, lang, _)| *id == 1 && *lang != 0 && lang & 0x3FF == language)
    {
        return Some(name.clone());
    }
    face.families.first().cloned()
}

fn embed(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "font.embed";
    let (name, bytes) = insert::media_bytes(s, p, CMD)?;
    let faces = fontdata::faces(&bytes)
        .filter(|faces| !faces.is_empty())
        .ok_or_else(|| bad(CMD, format!("{name} is not a TrueType or OpenType font (.ttf, .otf, .ttc)")))?;
    if let Some(face) = faces.iter().find(|face| !face.embeddable()) {
        return Err(bad(
            CMD,
            format!(
                "{name}: the licence of \"{}\" does not allow embedding it in a document (OS/2 fsType {:#06x}); choose a font whose licence allows embedding",
                face.families.first().map_or("the font", String::as_str),
                face.fs_type
            ),
        ));
    }
    let given = match p.get("fontFamily") {
        None | Some(Value::Null) => None,
        Some(Value::String(family)) if !family.trim().is_empty() => Some(family.trim().to_owned()),
        Some(other) => return Err(bad(CMD, format!("`fontFamily` is {other}: the family name to embed the font under, as text"))),
    };
    let requested = requested(&s.doc()?.doc);
    let language = deck_language(&s.doc()?.doc);
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_owned();
    let mut families: Vec<String> = Vec::new();
    // (family, style, file name, content type, the face's bytes) to add.
    let mut adds: Vec<(String, String, String, &'static str, Vec<u8>)> = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        let family =
            family_for(face, given.as_deref(), &requested, language).ok_or_else(|| bad(CMD, format!("{name}: a face has no family name")))?;
        let data = fontdata::single_face(&bytes, i).ok_or_else(|| bad(CMD, format!("{name}: face {i} cannot be read")))?;
        if !families.contains(&family) {
            families.push(family.clone());
        }
        let doc = &s.doc()?.doc;
        let same = doc.embedded_fonts.iter().any(|(f, media)| f.eq_ignore_ascii_case(&family) && doc.media(*media).is_some_and(|m| *m.data == data));
        if same {
            continue;
        }
        let file =
            if faces.len() == 1 { format!("{stem}.{}", if data.starts_with(b"OTTO") { "otf" } else { "ttf" }) } else { format!("{stem}-{i}.ttf") };
        let content_type = if data.starts_with(b"OTTO") { "font/otf" } else { "font/ttf" };
        adds.push((family, face.style.clone(), file, content_type, data));
    }
    if !adds.is_empty() {
        s.edit(|doc, _| {
            for (family, style, file, content_type, data) in adds {
                // A face of the same family and style embedded before is replaced by this one.
                let replaced = |doc: &SlideFile, (f, media): &(String, kition_slide_model::MediaId)| {
                    f.eq_ignore_ascii_case(&family)
                        && doc
                            .media(*media)
                            .and_then(|m| fontdata::faces(&m.data))
                            .and_then(|faces| faces.into_iter().next())
                            .is_some_and(|face| face.style.eq_ignore_ascii_case(&style))
                };
                let keep: Vec<bool> = doc.embedded_fonts.iter().map(|entry| !replaced(doc, entry)).collect();
                let mut keep = keep.into_iter();
                doc.embedded_fonts.retain(|_| keep.next().unwrap_or(true));
                let media = doc.add_media(&file, content_type, data);
                doc.embedded_fonts.push((family, media));
            }
            Ok(())
        })?;
    }
    Ok(json!({ "families": families }))
}
