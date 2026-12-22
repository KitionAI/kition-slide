//! The `.kslide` file (S2, owner 2026-12-03): the slides' KDM content and their document id in
//! Kition's shared container, media as references to the host's assets. These are the invariants
//! the earlier `slide.json` file's tests held (`crates/formats/format`), for the new file.

mod common;

use std::io::{Cursor, Read};
use std::sync::Arc;

use common::{canonical, slide_file};
use kdm_model::kslide;
use kition_kit::kdm::ActorId;
use kition_slide_model::{SlideFile, TextBody, defaults};

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = kition_slide_kslide_zip(bytes);
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap_or_else(|error| panic!("entry: {error}"));
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap_or_else(|error| panic!("read: {error}"));
            (entry.name().to_owned(), data)
        })
        .collect()
}

fn kition_slide_kslide_zip(bytes: &[u8]) -> zip::ZipArchive<Cursor<&[u8]>> {
    zip::ZipArchive::new(Cursor::new(bytes)).unwrap_or_else(|error| panic!("zip: {error}"))
}

/// The file names its media and holds none of its bytes; reopened where the bytes are held (this
/// process's slides, or the host's store), the media reads back.
#[test]
fn roundtrip_with_media() {
    let mut p = SlideFile::default();
    let id = p.add_media("a.png", "image/png", vec![1, 2, 3, 4]);
    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    assert!(kslide::is_kslide(&bytes));
    assert!(
        !entries(&bytes).iter().any(|(name, data)| name.starts_with("media/") || data.as_slice() == [1u8, 2, 3, 4]),
        "no media bytes in the file"
    );
    let content = String::from_utf8(entries(&bytes).into_iter().find(|(name, _)| name == "content.json").map(|(_, data)| data).unwrap_or_default())
        .unwrap_or_else(|error| panic!("utf-8: {error}"));
    assert!(content.contains(&format!("kition-asset:{}", kition_kit::session::sha256_hex(&[1, 2, 3, 4]))), "the media is a reference");
    let q = kslide::decode(&bytes).unwrap_or_else(|error| panic!("load: {error}"));
    assert_eq!(q.slides.len(), p.slides.len());
    assert_eq!(q.media.first().map(|m| m.data.as_slice()), Some(&[1u8, 2, 3, 4][..]), "read from the bytes this process holds");
    let _ = id;
    assert_eq!(canonical(&q), canonical(&p));
}

/// What a save writes: `mimetype`, `meta.json` and `content.json` only; no view properties, no
/// writer name, no dates.
#[test]
fn a_file_holds_the_presentation_and_nothing_else() {
    let mut p = SlideFile::default();
    p.add_media("a.png", "image/png", vec![1, 2, 3, 4]);
    p.view_props = Some(r#"<p:viewPr xmlns:p="urn:p" lastView="sldSorterView"/>"#.into());
    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let names: Vec<String> = entries(&bytes).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["mimetype", "meta.json", "content.json"]);
    let mut zip = kition_slide_kslide_zip(&bytes);
    for i in 0..zip.len() {
        let entry = zip.by_index(i).unwrap_or_else(|error| panic!("entry: {error}"));
        assert_eq!(entry.last_modified(), Some(zip::DateTime::default()), "{} carries a date", entry.name());
    }
    let meta: serde_json::Value = serde_json::from_slice(&entries(&bytes)[1].1).unwrap_or_else(|error| panic!("meta: {error}"));
    let mut keys: Vec<&str> = meta.as_object().map(|map| map.keys().map(String::as_str).collect()).unwrap_or_default();
    keys.sort_unstable();
    assert_eq!(keys, ["docId", "format", "formatVersion", "kdm", "kit", "schemaVersion"]);
    assert_eq!(kslide::decode(&bytes).unwrap_or_else(|error| panic!("load: {error}")).view_props, None, "the view is not in the file");
}

/// Two readers of the same file that save it unchanged write byte-identical files, and the very
/// file they read.
#[test]
fn an_unchanged_save_writes_the_same_bytes() {
    let mut p = defaults::blank_slide_file(defaults::WIDE, kition_slide_model::theme::default_theme(), false);
    kition_slide_format::outline_to_slides(&mut p, "Intro\n\tPoint one\nSecond\n\tMore");
    p.add_media("a.png", "image/png", vec![1, 2, 3, 4]);
    p.add_media("b.wav", "audio/wav", vec![5, 6, 7]);
    let original = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let again = |bytes: &[u8]| {
        let kdm_state = kslide::open(bytes, ActorId::random()).unwrap_or_else(|error| panic!("open: {error}"));
        kslide::write(&kdm_state, &kslide::read(bytes).unwrap_or_else(|error| panic!("read: {error}")).extra)
            .unwrap_or_else(|error| panic!("write: {error}"))
    };
    let (one, two) = (again(&original), again(&original));
    assert!(one == two, "two unchanged saves differ");
    assert!(one == original, "an unchanged save differs from the file it read");
}

/// The slides and their document id: the same document opened again, and a file of a newer schema
/// or format is refused unread.
#[test]
fn a_file_is_its_document_and_another_version_is_refused_unread() {
    let p = slide_file();
    let bytes = kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"));
    let kdm_state = kslide::open(&bytes, ActorId::random()).unwrap_or_else(|error| panic!("open: {error}"));
    let q = kslide::decode(&bytes).unwrap_or_else(|error| panic!("load: {error}"));
    assert_eq!(q.doc_id, Some(kdm_state.doc_id().to_string()), "the slides carry the file's document id");
    assert_eq!(canonical(&q), canonical(&p));
    let mut parts: Vec<(String, Vec<u8>)> = entries(&bytes);
    let mut meta: serde_json::Value = serde_json::from_slice(&parts[1].1).unwrap_or_else(|error| panic!("meta: {error}"));
    meta["formatVersion"] = serde_json::json!(2);
    parts[1].1 = serde_json::to_vec(&meta).unwrap_or_else(|error| panic!("json: {error}"));
    let newer = zip_of(&parts);
    let error = kslide::decode(&newer).err().map(|error| error.to_string()).unwrap_or_default();
    assert!(error.starts_with("too-new:"), "{error}");
}

/// The earlier `slide.json` layout, another program's ZIP and garbage are refused, never a panic.
#[test]
fn another_format_and_garbage_are_errors_not_panics() {
    let mime: &[u8] = b"application/vnd.kition.slide+zip";
    let old = zip_of(&[("mimetype".into(), mime.to_vec()), ("slide.json".into(), br#"{"format":"kslide","version":1,"slide":{}}"#.to_vec())]);
    assert!(kslide::decode(&old).is_err(), "the earlier layout is not read");
    assert!(kslide::decode(b"").is_err());
    assert!(kslide::decode(b"PK\x03\x04garbage").is_err());
    assert!(kslide::decode(&[0u8; 1000]).is_err());
    let mut bytes = kslide::encode(&SlideFile::default()).unwrap_or_else(|error| panic!("save: {error}"));
    let half = bytes.len() / 2;
    bytes.truncate(half);
    assert!(kslide::decode(&bytes).is_err());
}

/// A file holds content, no host's snapshot (KDM C10): one whose `content.json` is a snapshot is
/// damaged. A fork, which is given a snapshot, still writes content.
#[test]
fn a_file_holding_a_host_snapshot_is_damaged() {
    let bytes = kslide::encode(&SlideFile::default()).unwrap_or_else(|error| panic!("save: {error}"));
    let snapshot =
        kslide::open(&bytes, ActorId::random()).and_then(|state| Ok(state.snapshot()?)).unwrap_or_else(|error| panic!("snapshot: {error}"));
    let mut parts = entries(&bytes);
    let content = parts.iter_mut().find(|(name, _)| name == "content.json").unwrap_or_else(|| panic!("content.json"));
    content.1 = snapshot.clone();
    let error = kslide::read(&zip_of(&parts)).err().map(|error| error.to_string()).unwrap_or_default();
    assert!(error.starts_with("damaged:"), "{error}");
    let forked = kslide::replace_kdm_state(&bytes, &snapshot).unwrap_or_else(|error| panic!("fork: {error}"));
    assert!(kslide::read(&forked).is_ok(), "a fork's file opens");
}

/// Members unlike their default come back from the file (a slide not showing its master's shapes,
/// a hidden slide, notes, a run's bold, a table cell's text, a locked group member, a show not
/// using timings, a section).
#[test]
fn members_unlike_their_default_are_kept() {
    let mut p = SlideFile::default();
    let layout = p.masters[0].layouts[0].id;
    let mut slide = defaults::new_slide(&mut p, layout);
    slide.show_master_shapes = false;
    slide.hidden = true;
    slide.notes = kition_slide_model::text::TextBody::plain("Notes\nmore");
    let mut shape = kition_slide_model::Shape { id: kition_slide_model::ShapeId(p.alloc_id()), name: "Box".into(), ..Default::default() };
    shape.text = Some(kition_slide_model::text::TextBody::plain("Bold"));
    if let Some(run) = shape.text.as_mut().and_then(|t| t.paragraphs.first_mut()).and_then(|para| para.runs.first_mut()) {
        run.props.bold = Some(true);
    }
    let mut table = kition_slide_model::Shape { id: kition_slide_model::ShapeId(p.alloc_id()), name: "Table".into(), ..Default::default() };
    let mut grid = kition_slide_model::Table::new(2, 2, 200.0, 30.0);
    grid.rows[1].cells[0].text = kition_slide_model::text::TextBody::plain("cell");
    grid.header_row = false;
    table.kind = kition_slide_model::ShapeKind::Table(grid);
    let mut group = kition_slide_model::Shape { id: kition_slide_model::ShapeId(p.alloc_id()), name: "Group".into(), ..Default::default() };
    let inner = kition_slide_model::Shape { id: kition_slide_model::ShapeId(p.alloc_id()), name: "Inner".into(), locked: true, ..Default::default() };
    group.kind = kition_slide_model::ShapeKind::Group { children: vec![inner], child: kition_slide_model::Xfrm::new(0.0, 0.0, 10.0, 10.0) };
    slide.shapes.extend([shape, table, group]);
    p.slides.push(Arc::new(slide));
    p.show.use_timings = false;
    p.sections = vec![kition_slide_model::Section { identity: String::new(), name: "One".into(), slides: p.slides.iter().map(|s| s.id).collect() }];
    let q = kslide::decode(&kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"))).unwrap_or_else(|error| panic!("load: {error}"));
    assert_eq!(canonical(&q), canonical(&p));
    assert!(!q.slides[1].show_master_shapes && q.slides[1].hidden && !q.show.use_timings);
}

/// Kept text 3-D properties come back from the file.
#[test]
fn kept_text_3d_properties_survive_native_save_and_load() {
    let mut p = SlideFile::default();
    let scene = r#"<a:scene3d xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:camera prst="obliqueBottomRight"/><a:lightRig rig="flat" dir="t"/></a:scene3d>"#;
    for text in [r#"<a:sp3d extrusionH="254000"/>"#, r#"<a:flatTx z="0"/>"#, "<a:sp3d/>"] {
        let body = Arc::make_mut(&mut p.slides[0]).shapes[0].text.as_mut().unwrap_or_else(|| panic!("text"));
        body.raw_scene3d = Some(scene.into());
        body.raw_text3d = Some(text.into());
        let q = kslide::decode(&kslide::encode(&p).unwrap_or_else(|error| panic!("save: {error}"))).unwrap_or_else(|error| panic!("load: {error}"));
        assert_eq!(q.slides[0].shapes[0].text.as_ref().map(TextBody::frame), p.slides[0].shapes[0].text.as_ref().map(TextBody::frame));
    }
}

/// A ZIP of `entries` as Kition's container lays them out (`mimetype` first and stored).
fn zip_of(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    use std::io::Write;
    let mut out = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut out);
        for (name, data) in entries {
            let method = if name == "mimetype" { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
            let options = zip::write::SimpleFileOptions::default().compression_method(method).last_modified_time(zip::DateTime::default());
            zip.start_file(name.as_str(), options).unwrap_or_else(|error| panic!("zip: {error}"));
            zip.write_all(data).unwrap_or_else(|error| panic!("zip: {error}"));
        }
        zip.finish().unwrap_or_else(|error| panic!("zip: {error}"));
    }
    out.into_inner()
}
