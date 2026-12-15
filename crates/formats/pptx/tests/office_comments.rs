//! Comments as ISO/IEC 29500 §19.4 (legacy `p:cmLst`, `p:cmAuthorLst`, replies through
//! `p15:threadingInfo`) and [MS-PPTX] (modern `p188:cmLst`, `p188:authorLst`, the slide's
//! `p188:commentRel` extension) define them: what a saved package holds after an edit.

use std::io::{Read, Write};
use std::sync::Arc;

use kition_slide_model::{Comment, CommentKept, SlideFile, defaults};

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main""#;
const AC: &str = "http://schemas.microsoft.com/office/drawing/2013/main/command";
const PC: &str = "http://schemas.microsoft.com/office/powerpoint/2013/main/command";

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    (0..z.len())
        .map(|i| {
            let mut e = z.by_index(i).expect("entry");
            let mut d = Vec::new();
            e.read_to_end(&mut d).expect("read");
            (e.name().to_string(), d)
        })
        .collect()
}

fn part_text(bytes: &[u8], prefix: &str) -> String {
    parts(bytes).into_iter().find(|(n, _)| n.starts_with(prefix)).map(|(_, d)| String::from_utf8(d).expect("utf-8")).unwrap_or_default()
}

fn names(bytes: &[u8]) -> Vec<String> {
    parts(bytes).into_iter().map(|(n, _)| n).collect()
}

/// `bytes` with the first part whose name starts with `prefix` replaced by `xml`.
fn replace_part(bytes: &[u8], prefix: &str, xml: &str) -> Vec<u8> {
    let mut zout = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut done = false;
    for (name, mut data) in parts(bytes) {
        if !done && name.starts_with(prefix) {
            data = xml.as_bytes().to_vec();
            done = true;
        }
        zout.start_file(name, zip::write::SimpleFileOptions::default()).expect("start");
        zout.write_all(&data).expect("write");
    }
    assert!(done, "no part {prefix}");
    zout.finish().expect("finish").into_inner()
}

fn said(author: &str, text: &str, date: &str) -> Comment {
    Comment { author: author.into(), text: text.into(), date: date.into(), ..Default::default() }
}

fn modern(c: Comment) -> Comment {
    Comment { kept: Some(Box::new(CommentKept { modern: true, ..Default::default() })), ..c }
}

fn slide_file_with(comments: Vec<Comment>) -> SlideFile {
    let mut p = defaults::new_slide_file(None);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.comments = comments;
    slide.id = kition_slide_model::SlideId(256);
    p
}

/// A package whose slide holds the modern comment part `comments` (written by hand from
/// [MS-PPTX]) and whose authors part is `authors`.
fn modern_package(comments: &str, authors: &str) -> Vec<u8> {
    let p = slide_file_with(vec![modern(said("Ann", "placeholder", "2026-10-19T10:00:00Z"))]);
    let bytes = kition_slide_pptx::export(&p).expect("export");
    replace_part(&replace_part(&bytes, "ppt/authors.xml", authors), "ppt/comments/modernComment_", comments)
}

const ONE_AUTHOR: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:authorLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main"><p188:author id="{11111111-2222-3333-4444-555555555555}" name="Ann Lee" initials="AL" userId="Ann Lee" providerId="None"/></p188:authorLst>"#;

fn one_comment(status: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:cmLst {NS}><p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000" status="{status}"><pc:sldMkLst xmlns:pc="{PC}"><pc:docMk/><pc:sldMk cId="0" sldId="256"/></pc:sldMkLst><p188:pos x="1270000" y="635000"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Check</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>"#
    )
}

/// The `status` attribute of the first `p188:cm` of the saved package.
fn saved_status(p: &SlideFile) -> Option<String> {
    let xml = part_text(&kition_slide_pptx::export(p).expect("export"), "ppt/comments/modernComment_");
    let cm = xml.split("<p188:cm ").nth(1).expect("a comment").split('>').next().expect("its tag").to_owned();
    cm.split("status=\"").nth(1).map(|rest| rest.split('"').next().unwrap_or_default().to_owned())
}

// regressions/issue-comment-status-after-resolve: a status read from the file (`closed`) is
// written back only while the thread keeps it; resolving it in Kition writes `resolved`.
#[test]
fn a_read_status_gives_way_to_a_resolve_made_in_kition() {
    let q = kition_slide_pptx::import(&modern_package(&one_comment("closed"), ONE_AUTHOR)).expect("import");
    assert_eq!(saved_status(&q).as_deref(), Some("closed"), "unchanged, the status is written as read");
    let mut resolved = q.clone();
    Arc::make_mut(&mut resolved.slides[0]).comments[0].resolved = true;
    assert_eq!(saved_status(&resolved).as_deref(), Some("resolved"));
}

/// `bytes` with the part `name` added (or replaced) as `data`.
fn put_part(bytes: &[u8], name: &str, data: &str) -> Vec<u8> {
    let mut zout = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, d) in parts(bytes) {
        if n != name {
            zout.start_file(n, zip::write::SimpleFileOptions::default()).expect("start");
            zout.write_all(&d).expect("write");
        }
    }
    zout.start_file(name, zip::write::SimpleFileOptions::default()).expect("start");
    zout.write_all(data.as_bytes()).expect("write");
    zout.finish().expect("finish").into_inner()
}

/// `bytes` with `from` replaced by `to` in part `name`.
fn edit_part(bytes: &[u8], name: &str, from: &str, to: &str) -> Vec<u8> {
    let text = part_text(bytes, name);
    assert!(text.contains(from), "{from} in {name}: {text}");
    put_part(bytes, name, &text.replacen(from, to, 1))
}

/// The `p188:cm` elements of the saved package's first modern comment part, each as written.
fn modern_cms(bytes: &[u8]) -> Vec<String> {
    let xml = part_text(bytes, "ppt/comments/modernComment_");
    xml.split("<p188:cm ").skip(1).map(|cm| cm.split("</p188:cm>").next().unwrap_or_default().to_owned()).collect()
}

// regressions/issue-comment-extension-list: a legacy comment's own extensions, written into a
// modern comment (the deck turned modern), are inside a `p188:extLst`; every extension of a
// modern comment, Kition's own too, is a `p:ext` (the extension list's element), never a
// `p188:ext`.
#[test]
fn extensions_of_a_comment_written_as_modern_are_inside_its_extension_list() {
    let legacy = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cm authorId="0" dt="2026-09-09T14:21:45.983" idx="1"><p:pos x="1016" y="762"/><p:text>One</p:text><p:extLst><p:ext uri="{FFFFFFFF-0000-0000-0000-000000000001}"><x:mine xmlns:x="urn:example:kept" v="1"/></p:ext></p:extLst></p:cm></p:cmLst>"#;
    let p = slide_file_with(vec![said("Ann", "placeholder", "2026-09-09T14:21:45.983")]);
    let bytes = replace_part(&kition_slide_pptx::export(&p).expect("export"), "ppt/comments/comment", legacy);
    let mut q = kition_slide_pptx::import(&bytes).expect("import");
    // Resolved, the deck is written with modern comments.
    let thread = &mut Arc::make_mut(&mut q.slides[0]).comments[0];
    thread.resolved = true;
    thread.id = "thread-1".into();
    thread.head = "comment-1".into();
    let saved = kition_slide_pptx::export(&q).expect("export");
    let cms = modern_cms(&saved);
    assert_eq!(cms.len(), 1, "{cms:?}");
    let cm = &cms[0];
    let list = cm.split("<p188:extLst>").nth(1).expect("an extension list").split("</p188:extLst>").next().expect("closed");
    assert!(list.contains(r#"<x:mine xmlns:x="urn:example:kept" v="1"/>"#), "the comment's own extension is in its list: {cm}");
    assert!(list.contains(r#"uri="https://kition.ai/ns/slide/comments/1""#), "and Kition's: {cm}");
    assert!(!cm.contains("<p188:ext ") && cm.matches("<p188:extLst>").count() == 1, "{cm}");
    assert!(cm.ends_with("</p188:extLst>"), "the extension list is the comment's last element: {cm}");
    // Read again, the comment keeps its extension once.
    let again = kition_slide_pptx::export(&kition_slide_pptx::import(&saved).expect("import")).expect("export");
    let cm = &modern_cms(&again)[0];
    assert_eq!(cm.matches("<x:mine ").count(), 1, "{cm}");
}

// regressions/issue-comment-parts-both-forms: a slide whose comments are in both a legacy and a
// modern part (the same comment in each) reads each comment once.
#[test]
fn a_comment_in_both_forms_of_part_reads_once() {
    let bytes = modern_package(&one_comment("active"), ONE_AUTHOR);
    let legacy = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cm authorId="0" dt="2026-10-19T09:00:00.000" idx="1"><p:pos x="800" y="400"/><p:text>Check</p:text></p:cm><p:cm authorId="0" dt="2026-10-19T09:05:00.000" idx="2"><p:pos x="10" y="10"/><p:text>Only here</p:text></p:cm></p:cmLst>"#;
    let authors = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:cmAuthorLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cmAuthor id="0" name="Ann Lee" initials="AL" lastIdx="2" clrIdx="0"/></p:cmAuthorLst>"#;
    let bytes = put_part(&bytes, "ppt/comments/comment1.xml", legacy);
    let bytes = put_part(&bytes, "ppt/commentAuthors.xml", authors);
    let bytes = edit_part(
        &bytes,
        "ppt/slides/_rels/slide1.xml.rels",
        "</Relationships>",
        r#"<Relationship Id="rId900" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="../comments/comment1.xml"/></Relationships>"#,
    );
    let bytes = edit_part(
        &bytes,
        "ppt/_rels/presentation.xml.rels",
        "</Relationships>",
        r#"<Relationship Id="rId900" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors" Target="commentAuthors.xml"/></Relationships>"#,
    );
    let q = kition_slide_pptx::import(&bytes).expect("import");
    let texts: Vec<&str> = q.slides[0].comments.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts.iter().filter(|t| **t == "Check").count(), 1, "{texts:?}");
    assert!(texts.contains(&"Only here"), "a comment only one part holds stays: {texts:?}");
    let saved = kition_slide_pptx::export(&q).expect("export");
    assert!(!names(&saved).iter().any(|n| n.starts_with("ppt/comments/comment")), "one form per file: {:?}", names(&saved));
    assert_eq!(modern_cms(&saved).len(), 2);
}

// regressions/issue-modern-comment-parts: a slide with modern comments names its comment part in
// its `p188:commentRel` extension; a new author has no identity provider (`None`) and its name as
// user id; a comment, a reply and an anchor on a shape carry every attribute [MS-PPTX] gives them.
#[test]
fn modern_comments_are_written_with_their_slide_relationship_authors_and_anchors() {
    let mut first = said("Ann", "Fix the title", "2026-10-19T10:00:00Z");
    first.resolved = true;
    first.replies = vec![said("Bob", "Done", "2026-10-19T10:05:00Z")];
    let mut p = slide_file_with(vec![]);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.shapes[0].identity = kition_slide_model::identity::canonical("{0A1B2C3D-4E5F-4061-8293-A4B5C6D7E8F9}").expect("an identity");
    first.shape = Some(slide.shapes[0].id);
    let shape = slide.shapes[0].id.0;
    slide.comments = vec![first];
    let bytes = kition_slide_pptx::export(&p).expect("export");

    let slide_xml = part_text(&bytes, "ppt/slides/slide1.xml");
    let rel = slide_xml
        .split(r#"<p:ext uri="{6950BFC3-D8DA-4A85-94F7-54DA5524770B}"><p188:commentRel xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main" r:id=""#)
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("the slide names its comment part: {slide_xml}"));
    let rels = part_text(&bytes, "ppt/slides/_rels/slide1.xml.rels");
    assert!(
        rels.contains(&format!(
            r#"Id="{rel}" Type="http://schemas.microsoft.com/office/2018/10/relationships/comments" Target="../comments/modernComment_100_"#
        )),
        "{rel} in {rels}"
    );
    let authors = part_text(&bytes, "ppt/authors.xml");
    assert!(authors.contains(r#"name="Ann" initials="An" userId="Ann" providerId="None""#), "{authors}");
    assert!(authors.contains(r#"name="Bob" initials="Bo" userId="Bob" providerId="None""#), "{authors}");
    let cm = &modern_cms(&bytes)[0];
    for attribute in [r#"id="{"#, r#"authorId="{"#, r#"created="2026-10-19T10:00:00Z""#, r#"status="resolved""#] {
        assert!(cm.contains(attribute), "{attribute} in {cm}");
    }
    assert!(
        cm.contains(&format!(
            r#"<ac:deMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="0" sldId="256"/><ac:spMk id="{shape}" creationId="{{0A1B2C3D-4E5F-4061-8293-A4B5C6D7E8F9}}"/></ac:deMkLst>"#
        )),
        "{cm}"
    );
    assert!(cm.contains(r#"<p188:replyLst><p188:reply id="{"#) && cm.contains(r#"created="2026-10-19T10:05:00Z""#), "{cm}");

    // Read and written again: one relationship extension, the comment on its shape.
    let q = kition_slide_pptx::import(&bytes).expect("import");
    assert!(q.slides[0].raw_ext.as_deref().is_none_or(|x| !x.contains("commentRel")), "{:?}", q.slides[0].raw_ext);
    assert_eq!(q.slides[0].comments[0].shape.map(|s| s.0), Some(shape));
    let again = kition_slide_pptx::export(&q).expect("export");
    assert_eq!(part_text(&again, "ppt/slides/slide1.xml").matches("p188:commentRel").count(), 1);
}

// regressions/issue-modern-comment-parts: the slide's other extensions stay beside its comment
// part's relationship.
#[test]
fn a_slide_keeps_its_extensions_beside_its_comment_relationship() {
    let bytes = modern_package(&one_comment("active"), ONE_AUTHOR);
    let slide_xml = part_text(&bytes, "ppt/slides/slide1.xml");
    let at = slide_xml.find(r#"<p:ext uri="{6950BFC3"#).unwrap_or_else(|| panic!("a comment relationship: {slide_xml}"));
    let mut edited = slide_xml.clone();
    edited.insert_str(at, r#"<p:ext uri="{FFFFFFFF-0000-0000-0000-00000000AAAA}"><x:mine xmlns:x="urn:example:kept" v="2"/></p:ext>"#);
    let bytes = put_part(&bytes, "ppt/slides/slide1.xml", &edited);
    let again = kition_slide_pptx::export(&kition_slide_pptx::import(&bytes).expect("import")).expect("export");
    let slide_xml = part_text(&again, "ppt/slides/slide1.xml");
    assert!(slide_xml.contains(r#"<x:mine xmlns:x="urn:example:kept" v="2"/>"#), "{slide_xml}");
    assert_eq!(slide_xml.matches("p188:commentRel").count(), 1, "{slide_xml}");
}

/// A deck whose first shape holds `text` and whose slide holds a modern comment on that shape's
/// characters `range`.
fn text_comment(text: &str, range: (usize, usize)) -> SlideFile {
    let mut p = slide_file_with(vec![]);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.shapes[0].text = Some(kition_slide_model::TextBody::plain(text));
    let shape = slide.shapes[0].id;
    slide.comments = vec![Comment {
        shape: Some(shape),
        range: Some(kition_slide_model::CharRange { start: range.0, end: range.1 }),
        ..modern(said("Ann", "On the text", "2026-10-19T10:00:00Z"))
    }];
    p
}

// slide.review.comments/text-anchors: a thread on text is written as a text anchor
// (`ac:txMkLst`, `cp` and `len` in UTF-16 units of its shape's text, a paragraph break one) and
// read back on the same characters; an anchor read with its `ac:context` is written as read while
// the shape's text and the range stay, and without the context (which describes the old text)
// once they changed.
#[test]
fn a_text_anchor_is_written_in_utf16_units_and_kept_while_its_text_stays() {
    // Characters 2 to 4 of "😀 ab": UTF-16 units 3 to 5.
    let p = text_comment("😀 ab", (2, 4));
    let shape = p.slides[0].shapes[0].id.0;
    let bytes = kition_slide_pptx::export(&p).expect("export");
    let cm = &modern_cms(&bytes)[0];
    assert!(cm.contains(&format!(r#"<ac:spMk id="{shape}"/><ac:txMk cp="3" len="2"/></ac:txMkLst>"#)), "{cm}");
    let q = kition_slide_pptx::import(&bytes).expect("import");
    let c = &q.slides[0].comments[0];
    assert_eq!((c.shape.map(|s| s.0), c.range.map(|r| (r.start, r.end))), (Some(shape), Some((2, 4))));

    // An anchor as a file has it, with the context of its text, over two paragraphs.
    let mut p = text_comment("One", (0, 1));
    Arc::make_mut(&mut p.slides[0]).shapes[0].text = Some(kition_slide_model::TextBody {
        paragraphs: kition_slide_model::TextBody::plain("Northern")
            .paragraphs
            .into_iter()
            .chain(kition_slide_model::TextBody::plain("lights").paragraphs)
            .collect(),
        ..Default::default()
    });
    let bytes = kition_slide_pptx::export(&p).expect("export");
    let part = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:cmLst {NS}><p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000"><ac:txMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="1234" sldId="256"/><ac:spMk id="{shape}" creationId="{{0A1B2C3D-4E5F-4061-8293-A4B5C6D7E8F9}}"/><ac:txMk cp="6" len="5"><ac:context len="16" hash="1"/></ac:txMk></ac:txMkLst><p188:pos x="0" y="0"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Across</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>"#
    );
    let bytes = replace_part(&replace_part(&bytes, "ppt/authors.xml", ONE_AUTHOR), "ppt/comments/modernComment_", &part);
    let q = kition_slide_pptx::import(&bytes).expect("import");
    let c = &q.slides[0].comments[0];
    assert_eq!(c.range.map(|r| (r.start, r.end)), Some((6, 11)), "\"rs\\nlig\": a paragraph break is one");
    let cm = &modern_cms(&kition_slide_pptx::export(&q).expect("export"))[0];
    // The context is the one the shape's text gives, not the one read (owner, 2026-12-15).
    assert!(
        cm.contains(&format!(r#"<ac:txMk cp="6" len="5">{}</ac:txMk>"#, context_of(&["Northern", "lights"]))) && cm.contains(r#"cId="1234""#),
        "kept: {cm}"
    );

    // The text changed: the anchor is written again, its slide's creation id kept, no context.
    let mut edited = q.clone();
    let slide = Arc::make_mut(&mut edited.slides[0]);
    slide.shapes[0].text = Some(kition_slide_model::TextBody::plain("The Northern lights"));
    slide.comments[0].range = Some(kition_slide_model::CharRange { start: 10, end: 15 });
    let cm = &modern_cms(&kition_slide_pptx::export(&edited).expect("export"))[0];
    assert!(cm.contains(r#"<ac:txMk cp="10" len="5"/>"#) && !cm.contains("ac:context") && cm.contains(r#"cId="1234""#), "{cm}");
}

// regressions/issue-comment-anchor-creation-id: an anchor read from a file and written as read
// names its shape by the creation id the shape has ([MS-ODRAWXML] 2.29.3.17), not by a stale one
// the file's comment part held; a shape without a creation id keeps the one read.
#[test]
fn a_kept_shape_anchor_names_the_creation_id_its_shape_has() {
    let mut p = slide_file_with(vec![]);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.shapes[0].identity = kition_slide_model::identity::canonical("{0A1B2C3D-4E5F-4061-8293-A4B5C6D7E8F9}").expect("an identity");
    let shape = slide.shapes[0].id;
    slide.comments = vec![Comment { shape: Some(shape), ..modern(said("Ann", "placeholder", "2026-10-19T10:00:00Z")) }];
    let bytes = kition_slide_pptx::export(&p).expect("export");
    let stale = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:cmLst {NS}><p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000"><ac:deMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="0" sldId="256"/><ac:spMk id="{}" creationId="{{BBBBBBBB-0000-0000-0000-000000000002}}"/></ac:deMkLst><p188:pos x="0" y="0"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>On the shape</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>"#,
        shape.0
    );
    let bytes = replace_part(&replace_part(&bytes, "ppt/authors.xml", ONE_AUTHOR), "ppt/comments/modernComment_", &stale);
    let q = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(q.slides[0].comments[0].shape, Some(shape), "the comment is on its shape");
    let cm = &modern_cms(&kition_slide_pptx::export(&q).expect("export"))[0];
    assert!(cm.contains(&format!(r#"<ac:spMk id="{}" creationId="{{0A1B2C3D-4E5F-4061-8293-A4B5C6D7E8F9}}"/>"#, shape.0)), "{cm}");
    assert!(!cm.contains("BBBBBBBB"), "{cm}");
}

/// The `ac:context` [MS-ODRAWXML] 2.29.3.22 gives a shape whose paragraphs are `paragraphs`: the
/// length in UTF-16 units of their text with a paragraph mark (`\r`) after each, and its hash
/// (1.3.9.1: over those units, `h * 33 + unit`).
fn context_of(paragraphs: &[&str]) -> String {
    let text: String = paragraphs.iter().map(|p| format!("{p}\r")).collect();
    let hash = text.encode_utf16().fold(0u32, |h, unit| h.wrapping_mul(33).wrapping_add(u32::from(unit)));
    format!(r#"<ac:context len="{}" hash="{hash}"/>"#, text.encode_utf16().count())
}

// regressions/issue-comment-anchor-context: a text anchor read with a context that does not
// describe its shape's text (a wrong length and hash) is written with the context of the text
// the shape holds (owner, 2026-12-15: the context is always computed, never the one read).
#[test]
fn a_text_anchor_is_written_with_the_context_of_its_shape_text() {
    let p = text_comment("Northern lights", (9, 15));
    let shape = p.slides[0].shapes[0].id.0;
    let bytes = kition_slide_pptx::export(&p).expect("export");
    let part = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p188:cmLst {NS}><p188:cm id="{{AAAAAAAA-0000-0000-0000-000000000001}}" authorId="{{11111111-2222-3333-4444-555555555555}}" created="2026-10-19T09:00:00.000"><ac:txMkLst xmlns:ac="{AC}"><pc:docMk xmlns:pc="{PC}"/><pc:sldMk xmlns:pc="{PC}" cId="0" sldId="256"/><ac:spMk id="{shape}"/><ac:txMk cp="9" len="6"><ac:context len="99" hash="1"/></ac:txMk></ac:txMkLst><p188:pos x="0" y="0"/><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>On lights</a:t></a:r></a:p></p188:txBody></p188:cm></p188:cmLst>"#
    );
    let bytes = replace_part(&replace_part(&bytes, "ppt/authors.xml", ONE_AUTHOR), "ppt/comments/modernComment_", &part);
    let q = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(q.slides[0].comments[0].range.map(|r| (r.start, r.end)), Some((9, 15)));
    let cm = &modern_cms(&kition_slide_pptx::export(&q).expect("export"))[0];
    assert!(cm.contains(&format!(r#"<ac:txMk cp="9" len="6">{}</ac:txMk>"#, context_of(&["Northern lights"]))), "{cm}");
    assert!(!cm.contains(r#"hash="1""#), "{cm}");
}
