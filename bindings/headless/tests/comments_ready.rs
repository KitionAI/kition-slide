//! The seven comment commands as an agent runs them, in every kit alike (KitCommon CM-C2a), through
//! kition-sdk's shared contract (`kition_headless::comments_ready`) against the backend `kition-slide`
//! serves: a thread on a shape, moved to a point of its slide, and `orphaned` once its shape is gone
//! (case `slide.review.comments/agent`).
#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use kition_headless::comments_ready::{self, CommentPlace, CommentPlaces, Comments, Orphan, RunAsAgent, Selection};
use kition_headless::{FileIdentity, Headless, KitInfo};
use kition_kit::KitDocument;
use kition_kit::comments::CommentMembers;
use kition_slide::SlideFiles;
use kition_slide_kit::{EDITOR_STATE, SANDBOXED, SlideDocument};
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../../../kit.json");

fn kit() -> Headless<SlideDocument> {
    let info = KitInfo::from_manifest(MANIFEST, SANDBOXED, EDITOR_STATE).unwrap();
    Headless::<SlideDocument>::with_kdm_state_port(info).with_comment_members().with_file_identity(FileIdentity::Embedded(Arc::new(SlideFiles)))
}

/// An oval of the test's own on the first slide, at its marker's corner, and a point of that slide.
fn places(run: &mut RunAsAgent<'_>) -> Result<CommentPlaces, String> {
    let frame = json!({ "x": 360, "y": 200, "width": 120, "height": 120 });
    let made = run("drawing.insert", json!({ "kind": "shape", "geometry": { "preset": "ellipse" }, "frame": frame }))?;
    let shape = made["id"].clone();
    let slide = run("file.inspect", json!({}))?["slides"][0]["id"].clone();
    if !shape.is_string() || !slide.is_string() {
        return Err(format!("no ids of the oval and its slide: {made}, {slide}"));
    }
    let on = json!({ "ids": [shape], "page": slide, "point": { "x": 480, "y": 200 } });
    let beside = json!({ "page": slide, "point": { "x": 60, "y": 40 } });
    let listed = |anchor: &Value, more: Value| {
        let mut listed = anchor.clone();
        for (member, value) in more.as_object().into_iter().flatten() {
            listed[member.as_str()] = value.clone();
        }
        listed
    };
    Ok(CommentPlaces {
        anchor: CommentPlace { listed: listed(&on, json!({ "label": "Slide 1", "frame": frame })), ..CommentPlace::new(on) },
        elsewhere: CommentPlace { listed: listed(&beside, json!({ "label": "Slide 1" })), ..CommentPlace::new(beside) },
        orphan: Orphan::After(vec![("drawing.delete".to_owned(), json!({ "ids": [shape] }))]),
    })
}

/// Selects what an anchor is on as the person does: the shape, or nothing for a point of the slide.
fn select(doc: &mut SlideDocument, anchor: &Value) -> Result<(), String> {
    match anchor.get("ids") {
        Some(ids) => doc.execute("edit.select", json!({ "ids": ids })),
        None => doc.execute("edit.deselectAll", json!({})),
    }?;
    Ok(())
}

#[test]
fn an_agents_comments_are_as_in_every_kit() {
    let repo = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    kition_slide_kit::serve_agents_only();
    // A `.kslide` holds its threads whole. (A `.pptx` has no place for a thread whose shape is gone:
    // it is on its slide there; `crates/engine/engine/tests/office_comments.rs`.)
    let comments = Comments {
        file: "basic.kslide",
        places,
        select: Selection::By(select),
        role: |doc: &mut SlideDocument, role| doc.set_comment_role(role),
        undoes: true,
    };
    if let Err(failures) = comments_ready::check(MANIFEST, repo, kit, comments) {
        panic!("{failures:#?}");
    }
}
