//! Raw prefixes may be incomplete only in an isolated premise plan, and the plan's copy is made of
//! a slide as it is, with its media, whatever was edited before.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use kition_kit::KitDocument;
use kition_kit::session::model::Exchange;
use kition_slide_kit::SlideDocument;
use serde_json::json;

#[test]
fn detached_prefix_is_only_allowed_in_an_unsaveable_isolated_plan() {
    let created = SlideDocument::create("Plan.kslide", 960, 540).unwrap();
    let bytes = created.save(None).unwrap();
    let mut source = SlideDocument::open("Plan.kslide", &bytes).unwrap();
    let before = Exchange::new().kdm_state(&mut source).unwrap().state_json().unwrap();
    let detached = json!({"origin":{"kind":"agent", "principal":"planner"}, "ops":[
        {"op":"create", "type":"Shape", "ref":"$new", "fields":{"kind":"shape", "name":"Pending"}}
    ]});
    let error = Exchange::new().batch(&mut source, &detached, false).unwrap_err();
    assert!(error.message.contains("no stored container"), "{error:?}");
    assert_eq!(Exchange::new().kdm_state(&mut source).unwrap().state_json().unwrap(), before);
    let mut plan = source.fork_for_premises().unwrap();
    assert_eq!(Exchange::new().kdm_state(&mut plan).unwrap().state_json().unwrap(), before);
    Exchange::new().batch(&mut plan, &detached, false).unwrap();
    assert!(plan.save(None).is_err(), "a temporary detached object must never be saved");
    let destination = std::env::temp_dir().join(format!("kition-slide-premise-plan-{}.kslide", std::process::id()));
    let result = plan.execute("file.save", json!({"path":destination}));
    let wrote = destination.exists();
    if wrote {
        std::fs::remove_file(&destination).unwrap();
    }
    assert!(result.is_err() && !wrote, "a plan must never write a file through a command: {result:?}");
    assert_eq!(Exchange::new().kdm_state(&mut source).unwrap().state_json().unwrap(), before);
    assert_eq!(source.save(None).unwrap(), bytes);
}

/// The copy of a deck that holds media and has edits to undo, saved or not, holds what the deck
/// holds, the media's bytes with it; the deck and its undo history stay as they are.
#[test]
fn a_deck_with_media_is_copied_after_an_edit() {
    const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4wcAAAAJcAMlDyBJGAAAAAElFTkSuQmCC";
    let created = SlideDocument::create("Plan.pptx", 960, 540).unwrap();
    let mut source = SlideDocument::open("Plan.pptx", &created.save(Some("Plan.pptx")).unwrap()).unwrap();
    let frame = json!({"x": 100, "y": 100, "width": 50, "height": 50});
    source.execute("image.insert", json!({"name": "red.png", "data": RED, "frame": frame})).unwrap();
    for commenter in [None, Some("person:reader")] {
        if let Some(me) = commenter {
            source.set_comment_only(me);
        }
        let before = Exchange::new().kdm_state(&mut source).unwrap().state_json().unwrap();
        let (assets, undo) = (source.assets(), source.can_undo());
        let mut plan = source.fork_for_premises().unwrap();
        assert_eq!(Exchange::new().kdm_state(&mut plan).unwrap().state_json().unwrap(), before);
        assert_eq!(assets.as_array().map(Vec::len), Some(1), "{assets}");
        assert_eq!((plan.assets(), plan.wanted_assets()), (assets.clone(), Vec::new()), "the picture's bytes are there");
        assert!(!plan.can_undo(), "the copy has no history of its own");
        let edit = json!({"kind": "shape", "frame": {"x": 1, "y": 1, "width": 9, "height": 9}, "geometry": {"kind": "preset", "preset": "rect"}});
        let _ = plan.execute("drawing.insert", edit);
        assert_eq!(Exchange::new().kdm_state(&mut source).unwrap().state_json().unwrap(), before);
        assert_eq!((source.assets(), source.can_undo()), (assets, undo));
    }
}
