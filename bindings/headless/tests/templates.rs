//! `template.instantiate` (`KitTemplates 1.0`, the kits' engine row of section 12) on the Slide kit,
//! as a host calls it: kition-headless's conformance check (`template_ready`) with sample
//! presentations. A `.potx` with a comment is written as a `.pptx` presentation, its comment left
//! out by default and kept on request (TF2, TI5); a `.potm` is written as a `.pptx` without its VBA
//! project and reports `macros_dropped` (TF3); a plain `.pptx` stays a `.pptx` with no Kition id; a
//! `.kslide` embeds its KDM state, so a new presentation made from one is a fork under a new
//! internal id with no history (TI1), its comment threads left out unless kept. A file of another
//! format and a package of another kit's document are refused, and an existing target is never
//! replaced (TI6). The engine's own `fork_file` and `instantiate_format`, the editor's steps, are
//! checked on the same samples (`check_with_page`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{Read, Write};
use std::sync::Arc;

use kition_headless::template_ready::{self, Page, Template, TemplateProbe};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use kition_slide::SlideFiles;
use kition_slide_kit::SlideDocument;
use serde_json::json;

const MANIFEST: &str = include_str!("../../../kit.json");

/// The comments a presentation holds: the threads of a PowerPoint package's slides, or the
/// `Comment` objects of a `.kslide`'s KDM state.
struct Probe;

impl TemplateProbe for Probe {
    fn comments(&self, file: &[u8], format: &str) -> Result<usize, String> {
        if format == "slide" {
            return template_ready::kdm_comments(&SlideFiles, file);
        }
        let doc = kition_slide_engine::cmd::file::open_slide_file(&format!("file.{format}"), file).map_err(|error| error.to_string())?;
        Ok(doc.slides.iter().map(|slide| slide.comments.len()).sum())
    }
}

/// A title slide with a box, saved as `name` (its extension gives the format), with a comment on
/// the box when `comment` is set.
fn deck(name: &str, comment: bool) -> Vec<u8> {
    let mut doc = SlideDocument::create(name, 960, 540).unwrap();
    let answer = doc
        .execute("shape.insert", json!({ "preset": "rect", "frame": { "x": 100, "y": 300, "width": 120, "height": 80 }, "text": "Logo" }))
        .unwrap();
    if comment {
        let page = doc.execute("slide.inspect", json!({ "index": 0 })).unwrap()["id"].clone();
        doc.execute(
            "comment.add",
            json!({ "anchor": { "page": page, "ids": [answer["id"].clone()] }, "body": "Put the client's logo here.", "author": "Ann" }),
        )
        .unwrap();
    }
    doc.save(Some(name)).unwrap()
}

/// `bytes` (a zip package) with `change` applied to each entry's name and bytes, and `added`
/// entries at its end.
fn repack(bytes: &[u8], change: impl Fn(&str, Vec<u8>) -> Vec<u8>, added: &[(&str, &[u8])]) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().to_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        out.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(&change(&name, data)).unwrap();
    }
    for (name, data) in added {
        out.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        out.write_all(data).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// A `.potm`: a template with a VBA project, its main part the macro-enabled template's.
fn macro_template() -> Vec<u8> {
    let text = |data: Vec<u8>| String::from_utf8(data).unwrap();
    repack(
        &deck("macros.pptx", false),
        |name, data| {
            match name {
            "[Content_Types].xml" => text(data)
                .replace(
                    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
                    "application/vnd.ms-powerpoint.template.macroEnabled.main+xml",
                )
                .replace("</Types>", r#"<Override PartName="/ppt/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/></Types>"#)
                .into_bytes(),
            "ppt/_rels/presentation.xml.rels" => text(data)
                .replace(
                    "</Relationships>",
                    r#"<Relationship Id="rIdVba" Type="http://schemas.microsoft.com/office/2006/relationships/vbaProject" Target="vbaProject.bin"/></Relationships>"#,
                )
                .into_bytes(),
            _ => data,
        }
        },
        &[("ppt/vbaProject.bin", &[0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3])],
    )
}

#[test]
fn presentations_instantiate_as_templates_by_the_rules() {
    let templates = [
        Template::new("pitch.potx", deck("pitch.potx", true)).comments(1),
        Template::new("macros.potm", macro_template()).lossy(&["macros_dropped"]),
        Template::new("plain.pptx", deck("plain.pptx", false)),
        Template::new("reviewed.kslide", deck("reviewed.kslide", true)).comments(1),
    ];
    let kit = || {
        let info = KitInfo::from_manifest(MANIFEST, kition_slide_kit::SANDBOXED, kition_slide_kit::EDITOR_STATE).unwrap();
        Headless::<SlideDocument>::with_kdm_state_port(info).with_file_identity(FileIdentity::Embedded(Arc::new(SlideFiles)))
    };
    if let Err(failures) = template_ready::check_with_page(MANIFEST, &templates, &Probe, Page::of::<SlideDocument>(), kit) {
        panic!("template.instantiate breaks the rules:\n{}", failures.join("\n"));
    }
}

/// The text of the part `name` of the zip package `bytes`.
fn part(bytes: &[u8], name: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    archive.by_name(name).map(|mut entry| entry.read_to_string(&mut text).unwrap()).ok().map(|_| text)
}

/// TF2 and TI4 on a `.potx`: the new presentation's main part is the presentation's, it holds no
/// comment part, its core properties carry `now` as the creation and modification times with no
/// revision, and the author and title given; the answer names the properties written.
#[test]
fn a_potx_becomes_a_presentation_with_new_core_properties() {
    use kition_kit::template::{InstantiateFormatParams, TemplateComments, TemplateProperties};
    let template = deck("pitch.potx", true);
    let params = InstantiateFormatParams {
        instantiates_as: Some("pptx".into()),
        now: "2026-12-19T09:30:00Z".into(),
        properties: TemplateProperties { author: Some("Bo".into()), title: Some("Pitch 2027".into()) },
        comments: TemplateComments::Drop,
    };
    let made = SlideDocument::instantiate_format(&template, "potx", &params).unwrap();
    assert_eq!(made.format, "pptx");
    assert_eq!(made.properties, params.properties);
    assert!(made.lossy.is_empty(), "{:?}", made.lossy);
    let types = part(&made.bytes, "[Content_Types].xml").unwrap();
    assert!(types.contains("presentationml.presentation.main+xml") && !types.contains("template.main+xml"), "{types}");
    assert!(!types.contains("comments+xml") && !types.contains("comment+xml"), "the comment parts are left out: {types}");
    let core = part(&made.bytes, "docProps/core.xml").unwrap();
    for wanted in [
        "<dc:creator>Bo</dc:creator>",
        "<dc:title>Pitch 2027</dc:title>",
        ">2026-12-19T09:30:00Z</dcterms:created>",
        ">2026-12-19T09:30:00Z</dcterms:modified>",
    ] {
        assert!(core.contains(wanted), "{wanted} in {core}");
    }
    assert!(!core.contains("cp:revision"), "{core}");
    // The `.potm`'s VBA project goes neither into the package nor into its relationships.
    let made = SlideDocument::instantiate_format(&macro_template(), "potm", &params).unwrap();
    assert_eq!(made.lossy.iter().map(|lossy| lossy.code.as_str()).collect::<Vec<_>>(), ["macros_dropped"]);
    assert!(part(&made.bytes, "ppt/vbaProject.bin").is_none());
    assert!(!part(&made.bytes, "ppt/_rels/presentation.xml.rels").unwrap().contains("vbaProject"));
}

/// `file.saveAs { format: "potx" }` writes a PowerPoint template: the engine's bytes in that format
/// (`file.saveBytes`, which `file.saveAs` writes to its path) and a save to a `.potx` name have the
/// template's main part, and open again as the same slides.
#[test]
fn save_as_writes_a_potx() {
    let mut session = kition_slide_engine::Session::with_new();
    let answer = session.execute("file.saveBytes", &json!({ "format": "potx" })).unwrap();
    let saved = kition_slide_engine::cmd::base64_decode(answer["data"].as_str().unwrap()).unwrap();
    let types = part(&saved, "[Content_Types].xml").unwrap();
    assert!(types.contains("presentationml.template.main+xml"), "{types}");
    let slides = session.doc().unwrap().doc.slides.len();
    let reopened = kition_slide_engine::cmd::file::open_slide_file("Pitch.potx", &saved).unwrap();
    assert_eq!(reopened.slides.len(), slides);

    let mut doc = SlideDocument::create("Pitch.pptx", 960, 540).unwrap();
    doc.execute("shape.insert", json!({ "preset": "rect", "frame": { "x": 100, "y": 300, "width": 120, "height": 80 }, "text": "Logo" })).unwrap();
    let saved = doc.save(Some("Pitch.potx")).unwrap();
    assert!(part(&saved, "[Content_Types].xml").unwrap().contains("presentationml.template.main+xml"));
    let pptx = doc.save(Some("Pitch.pptx")).unwrap();
    assert!(part(&pptx, "[Content_Types].xml").unwrap().contains("presentationml.presentation.main+xml"));
    SlideDocument::open("Pitch.potx", &saved).unwrap();
}
