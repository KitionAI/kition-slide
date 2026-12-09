//! Fonts the presentation carries: `font.embed` adds a font file to the deck, so its text is drawn
//! with it here and a `.pptx` written from it holds it.

use std::collections::BTreeSet;

use kition_slide_model::{ShapeKind, SlideFile};
use kition_slide_pptx::fontdata;
use serde_json::{Value, json};

use super::*;
use crate::{Result, Session};

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!("font.embed", "Embed Font", [], None, "{path? | data: base64, name?} → {families: [str]}", has_doc, embed)]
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

/// The family a face is embedded under: of its family names (`name` ID 1, in every language the
/// font gives), the one the deck already asks for, else the US English one.
fn family_for(face: &fontdata::Face, requested: &BTreeSet<String>) -> Option<String> {
    face.families.iter().find(|name| requested.iter().any(|r| r.eq_ignore_ascii_case(name))).or_else(|| face.families.first()).cloned()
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
    let requested = requested(&s.doc()?.doc);
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_owned();
    let mut families: Vec<String> = Vec::new();
    // (family, style, file name, content type, the face's bytes) to add.
    let mut adds: Vec<(String, String, String, &'static str, Vec<u8>)> = Vec::new();
    for (i, face) in faces.iter().enumerate() {
        let family = family_for(face, &requested).ok_or_else(|| bad(CMD, format!("{name}: a face has no family name")))?;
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
