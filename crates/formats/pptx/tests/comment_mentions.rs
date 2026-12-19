//! Where a comment's mentions live in a .pptx (office-comments-1214 I1): the standard part holds
//! only the text "@Name"; the names and their ranges (no user id, KitCommon CM-C13) are Kition's own extension
//! (`https://kition.ai/ns/slide/mentions/1`) in the extension list of the comment or reply that
//! says them, in a modern comment (`p188:extLst`) and a legacy one (`p:extLst`) alike.

use std::io::{Read, Write};
use std::sync::Arc;

use kition_slide_model::{Comment, SlideFile, defaults};
use serde_json::{Value, json};

const EXT: &str = r#"<p:ext uri="https://kition.ai/ns/slide/mentions/1"><k:mentions xmlns:k="https://kition.ai/ns/slide/mentions/1">"#;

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

/// `bytes` with `from` replaced by `to` in the first part whose name starts with `prefix`.
fn edit_part(bytes: &[u8], prefix: &str, from: &str, to: &str) -> Vec<u8> {
    let mut zout = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut done = false;
    for (name, mut data) in parts(bytes) {
        if !done && name.starts_with(prefix) {
            let text = String::from_utf8(data).expect("utf-8");
            assert!(text.contains(from), "{from} in {text}");
            data = text.replacen(from, to, 1).into_bytes();
            done = true;
        }
        zout.start_file(name, zip::write::SimpleFileOptions::default()).expect("start");
        zout.write_all(&data).expect("write");
    }
    assert!(done, "no part {prefix}");
    zout.finish().expect("finish").into_inner()
}

/// A comment as the model reads it from JSON (`mentions` among its members).
fn comment(value: Value) -> Comment {
    serde_json::from_value(value).expect("a comment")
}

fn deck(comments: Vec<Comment>) -> SlideFile {
    let mut p = defaults::new_slide_file(None);
    let slide = Arc::make_mut(&mut p.slides[0]);
    slide.comments = comments;
    slide.id = kition_slide_model::SlideId(256);
    p
}

/// The mentions of the deck's first thread: its first comment's and each reply's.
fn mentions(p: &SlideFile) -> Vec<Value> {
    let c = serde_json::to_value(&p.slides[0].comments[0]).expect("json");
    let mut out = vec![c.get("mentions").cloned().unwrap_or(json!([]))];
    for r in c["replies"].as_array().into_iter().flatten() {
        out.push(r.get("mentions").cloned().unwrap_or(json!([])));
    }
    out
}

/// `mentions` as the file gives them back: each named by its name (the file holds no user id).
fn by_name(mentions: Vec<Value>) -> Vec<Value> {
    mentions
        .into_iter()
        .map(|list| {
            Value::Array(
                list.as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|mut m| {
                        m["person"] = m["name"].clone();
                        m
                    })
                    .collect(),
            )
        })
        .collect()
}

fn thread(modern: bool) -> Comment {
    let kept = if modern { json!({"modern": true}) } else { Value::Null };
    comment(json!({
        "author": "Ann Lee", "text": "@Bob Stone & @Zoë: check", "date": "2026-12-15T09:00:00Z", "kept": kept,
        "mentions": [
            {"person": "user:bob", "name": "Bob Stone", "start": 0, "length": 10},
            {"person": "user:zoe", "name": "Zoë", "start": 13, "length": 4}
        ],
        "replies": [{
            "author": "Bob Stone", "text": "Done, @Ann Lee", "date": "2026-12-15T09:05:00Z", "kept": kept,
            "mentions": [{"person": "user:ann", "name": "Ann Lee", "start": 6, "length": 8}]
        }]
    }))
}

// slide.review.comments/mentions-saved: a modern comment and its reply say their mentions in
// their own `p188:extLst`, by name only; the text is the plain "@Name"; read again, each keeps its
// mentions, the name standing for the person.
#[test]
fn modern_comments_keep_their_mentions_in_their_extension_lists() {
    let p = deck(vec![thread(true)]);
    let bytes = kition_slide_pptx::export(&p).expect("export");
    let xml = part_text(&bytes, "ppt/comments/modernComment_");
    let reply = xml.split("<p188:reply ").nth(1).expect("a reply").split("</p188:reply>").next().expect("closed");
    assert!(
        reply.contains(&format!(r#"<p188:extLst>{EXT}<k:mention name="Ann Lee" start="6" length="8"/></k:mentions></p:ext></p188:extLst>"#)),
        "{reply}"
    );
    let cm = xml.split("</p188:replyLst>").nth(1).expect("after the replies");
    assert!(cm.contains(r#"<a:t>@Bob Stone &amp; @Zoë: check</a:t>"#), "the text says the names: {cm}");
    assert!(
        cm.contains(&format!(
            r#"{EXT}<k:mention name="Bob Stone" start="0" length="10"/><k:mention name="Zoë" start="13" length="4"/></k:mentions></p:ext>"#
        )),
        "{cm}"
    );
    let q = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(mentions(&q), by_name(mentions(&p)));
    let again = kition_slide_pptx::export(&q).expect("export");
    assert_eq!(part_text(&again, "ppt/comments/modernComment_").matches("slide/mentions/1\"><k:mentions").count(), 2, "written once each");
}

// slide.review.comments/mentions-saved: a legacy comment and reply say their mentions in their
// `p:extLst`, beside the reply's threading; read again, each keeps its mentions.
#[test]
fn legacy_comments_keep_their_mentions_in_their_extension_lists() {
    let p = deck(vec![thread(false)]);
    let bytes = kition_slide_pptx::export(&p).expect("export");
    let xml = part_text(&bytes, "ppt/comments/comment");
    assert!(xml.contains("<p:cmLst") && xml.contains("<p:text>@Bob Stone &amp; @Zoë: check</p:text>"), "{xml}");
    assert!(xml.contains(&format!(r#"<p:extLst>{EXT}<k:mention name="Bob Stone""#)), "{xml}");
    assert!(xml.contains(&format!(r#"</p15:threadingInfo></p:ext>{EXT}<k:mention name="Ann Lee""#)), "{xml}");
    let q = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(mentions(&q), by_name(mentions(&p)));
    assert!(q.slides[0].comments[0].kept.as_deref().is_none_or(|k| k.ext_xml.is_none()), "not kept as an unknown extension");
}

// slide.review.comments/mentions-saved: a mention whose text another program changed (the body
// no longer says "@" + the name there) is not read; the others are.
#[test]
fn a_mention_the_text_no_longer_says_is_not_read() {
    let bytes = kition_slide_pptx::export(&deck(vec![thread(true)])).expect("export");
    let bytes =
        edit_part(&bytes, "ppt/comments/modernComment_", "<a:t>@Bob Stone &amp; @Zoë: check</a:t>", "<a:t>@Rob Stone &amp; @Zoë: check</a:t>");
    let q = kition_slide_pptx::import(&bytes).expect("import");
    assert_eq!(mentions(&q)[0], json!([{"person": "Zoë", "name": "Zoë", "start": 13, "length": 4}]));
}
