//! An independent writer changes what a deck-level write rests on (history, the
//! slide and its shapes, threads, the deck's slide list and properties, a slide's place) or
//! something it does not read; the write with `basis` refuses the first and applies over the
//! second.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use kition_slide_model::{Comment, LayoutType, PhType, SlideFile};
use serde_json::{Value, json};

const NAME: &str = "Rests.pptx";

/// Three slides, each with a text box: a title slide and a Title and Content slide with a thread
/// each, and a blank slide. The kit opens it on the first slide with nothing selected.
struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let mut doc = SlideDocument::create(NAME, 960, 540).unwrap();
        doc.execute("textBox.insert", json!({ "text": "First", "frame": {"x": 60, "y": 400, "width": 240, "height": 80} })).unwrap();
        let page = |doc: &mut SlideDocument, index: usize| doc.execute("slide.inspect", json!({ "index": index })).unwrap()["id"].clone();
        let first = page(&mut doc, 0);
        doc.execute(
            "comment.add",
            json!({ "anchor": { "page": first }, "body": "Opening", "author": "reader", "name": "Reader", "created": "2026-11-13T09:00:00Z" }),
        )
        .unwrap();
        doc.execute("slide.new", json!({ "layout": "titleAndContent", "title": "Results", "body": "One" })).unwrap();
        doc.execute("slide.go", json!({ "index": 1 })).unwrap();
        doc.execute("textBox.insert", json!({ "text": "Box", "frame": {"x": 60, "y": 400, "width": 240, "height": 80} })).unwrap();
        let second = page(&mut doc, 1);
        doc.execute(
            "comment.add",
            json!({ "anchor": { "page": second }, "body": "Check", "author": "reader", "name": "Reader", "created": "2026-11-13T10:00:00Z" }),
        )
        .unwrap();
        doc.execute("slide.new", json!({ "layout": "blank" })).unwrap();
        doc.execute("slide.go", json!({ "index": 2 })).unwrap();
        doc.execute("textBox.insert", json!({ "text": "Last", "frame": {"x": 60, "y": 60, "width": 240, "height": 80} })).unwrap();
        doc.execute("slide.go", json!({ "index": 0 })).unwrap();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::write(workspace.path().join(NAME), doc.save(Some(NAME)).unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        Self { kits, workspace }
    }

    fn file(&self) -> PathBuf {
        self.workspace.path().join(NAME)
    }

    fn deck(&self) -> SlideFile {
        kition_slide_engine::cmd::file::open_slide_file(NAME, &std::fs::read(self.file()).unwrap()).unwrap()
    }

    fn rewrite(&self, change: impl FnOnce(&mut SlideFile)) {
        let mut deck = self.deck();
        change(&mut deck);
        let modified = std::fs::metadata(self.file()).unwrap().modified().unwrap() - Duration::from_secs(3600);
        std::fs::write(self.file(), kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap()).unwrap();
        std::fs::File::options().write(true).open(self.file()).unwrap().set_modified(modified).unwrap();
    }

    async fn call(&self, action: &str, mut params: Value) -> Result<Value, Value> {
        params["path"] = json!(NAME);
        match parts::call_as(&self.kits, self.workspace.path(), &format!("slide_{action}"), &params, CallOptions::default(), "rests-agent").await {
            Some(Ok(output)) => Ok(output.output),
            Some(Err(error)) => Err(error.structured()),
            None => panic!("slide_{action} is missing"),
        }
    }

    async fn basis(&self, slide: usize) -> String {
        let seen = self.call("inspect", json!({ "target": { "slide": slide } })).await.unwrap();
        seen["revision"].as_str().unwrap().to_owned()
    }

    /// The step with `basis`: refused without a write when `must_refuse`, else applied.
    async fn run(&self, basis: &str, step: Value, must_refuse: bool) -> Value {
        let bytes = std::fs::read(self.file()).unwrap();
        let answer = self.call("run", json!({ "basis": basis, "steps": [step] })).await;
        if must_refuse {
            let error = answer.expect_err(&format!("{step} applied over a change it rests on"));
            assert_eq!(error["error"]["code"], "conflict", "{step}: {error}");
            assert_eq!(std::fs::read(self.file()).unwrap(), bytes, "refusal wrote the file");
            error
        } else {
            answer.unwrap_or_else(|error| panic!("{step}: unrelated change refused: {error}"))
        }
    }

    /// An agent's step of `command`, which the editor keeps for itself, is refused before anything
    /// runs, naming `instead`; the file is untouched.
    async fn refused_to_agent(&self, command: &str, params: Value, instead: &str) {
        let bytes = std::fs::read(self.file()).unwrap();
        let error =
            self.call("run", json!({"steps": [{"command": command, "params": params}]})).await.expect_err("an editor command run as an agent");
        assert_eq!(error["error"]["code"], "unknown-command", "{error}");
        assert!(error["error"]["message"].as_str().is_some_and(|message| message.contains(instead)), "{error}");
        assert_eq!(std::fs::read(self.file()).unwrap(), bytes, "refusal wrote the file");
    }
}

fn text_of(deck: &SlideFile, slide: usize, text: &str) -> usize {
    deck.slides[slide].shapes.iter().position(|shape| shape.text.as_ref().is_some_and(|body| body.text() == text)).unwrap()
}

fn set_text(deck: &mut SlideFile, slide: usize, from: &str, to: &str) {
    let at = text_of(deck, slide, from);
    Arc::make_mut(&mut deck.slides[slide]).shapes[at].text = Some(kition_slide_model::text::TextBody::plain(to));
}

/// Retaining by target examines every animation's target. In particular the
/// last old match can disappear from the premises the guard asks about after the file rewrite.
#[tokio::test(flavor = "multi_thread")]
async fn review_animation_remove_holds_membership_before_and_after_the_rewrite() {
    for was_matched in [false, true] {
        let f = Fixture::new();
        let deck = f.deck();
        let first = text_of(&deck, 0, "First");
        let id = deck.slides[0].shapes[first].id;
        let other = deck.slides[0].shapes.iter().find(|shape| shape.id != id).unwrap().id;
        let tool = kition_slide_engine::cmd::inspect::shape_tool_id(&deck.slides[0].shapes[first]);
        f.rewrite(|deck| {
            Arc::make_mut(&mut deck.slides[0]).animations =
                vec![kition_slide_model::Animation { shape: if was_matched { id } else { other }, ..Default::default() }];
        });
        let basis = f.basis(1).await;
        f.rewrite(|deck| Arc::make_mut(&mut deck.slides[0]).animations[0].shape = if was_matched { other } else { id });
        f.run(&basis, json!({ "command": "animation.remove", "params": { "ids": [tool] } }), true).await;
        f.kits.shutdown().await;
    }
}

/// Pasting into a placeholder being edited is the editor's (`text.edit`, then `edit.paste`): an
/// agent writes the placeholder's text with `drawing.text`, and each step is refused naming it.
#[tokio::test(flavor = "multi_thread")]
async fn pasting_into_an_edited_placeholder_is_the_editors_and_an_agent_writes_its_text() {
    let f = Fixture::new();
    let deck = f.deck();
    let title = deck.slides[0].shapes.iter().find(|shape| shape.ph_type().is_some_and(|kind| kind.is_title())).unwrap();
    let tool = kition_slide_engine::cmd::inspect::shape_tool_id(title);
    f.refused_to_agent("text.edit", json!({ "id": tool }), "drawing.text").await;
    f.refused_to_agent("edit.paste", json!({ "text": "Hi" }), "drawing.text").await;
    f.kits.shutdown().await;
}

/// Another shape the write reads: the current slide deleted takes its shapes; an edit of one is
/// lost, an edit on another slide is not.
#[tokio::test(flavor = "multi_thread")]
async fn slide_delete_holds_the_current_slides_shapes_but_not_another_slides() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis(1).await;
        f.rewrite(|deck| if related { set_text(deck, 0, "First", "Colleague's first") } else { set_text(deck, 2, "Last", "Colleague's last") });
        f.run(&basis, json!({ "command": "slide.delete" }), related).await;
        if !related {
            let deck = f.deck();
            assert_eq!(deck.slides.len(), 2);
            text_of(&deck, 1, "Colleague's last");
        }
        f.kits.shutdown().await;
    }
}

/// Comment thread: a slide deleted leaves its threads without a place; one that was answered since
/// the basis is not left so unseen.
#[tokio::test(flavor = "multi_thread")]
async fn slide_delete_holds_its_threads() {
    let f = Fixture::new();
    let basis = f.basis(2).await;
    f.rewrite(|deck| {
        let thread = &mut Arc::make_mut(&mut deck.slides[1]).comments[0];
        thread.replies.push(Comment { author: "colleague".into(), text: "Reply".into(), date: "2026-11-13T11:00:00Z".into(), ..Default::default() });
    });
    let second = format!("slide:{}", f.deck().slides[1].id.0);
    f.run(&basis, json!({ "command": "slide.delete", "params": { "ids": [second] } }), true).await;
    f.kits.shutdown().await;
}

/// Deck-level read: Apply to All copies onto every slide the deck has; a slide added is missed.
#[tokio::test(flavor = "multi_thread")]
async fn apply_all_holds_the_slide_list_but_not_slide_names() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis(1).await;
        f.rewrite(|deck| {
            if related {
                let layout = deck.slides[2].layout;
                let slide = kition_slide_model::defaults::new_slide(deck, layout);
                deck.slides.push(Arc::new(slide));
            } else {
                Arc::make_mut(&mut deck.slides[2]).name = "Colleague's name".into();
            }
        });
        f.run(&basis, json!({ "command": "transition.applyAll", "at": { "part": { "slide": 1 } } }), related).await;
        if !related {
            assert_eq!(f.deck().slides[2].name, "Colleague's name");
        }
        f.kits.shutdown().await;
    }
}

/// Deck-level read: a document property replaced; another property is not read.
#[tokio::test(flavor = "multi_thread")]
async fn properties_hold_the_replaced_property_only() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis(1).await;
        f.rewrite(|deck| if related { deck.props.title = "Colleague's title".into() } else { deck.props.author = "Colleague".into() });
        f.run(&basis, json!({ "command": "file.properties", "params": { "set": { "title": "Mine" } } }), related).await;
        if !related {
            let deck = f.deck();
            assert_eq!((deck.props.title.as_str(), deck.props.author.as_str()), ("Mine", "Colleague"));
        }
        f.kits.shutdown().await;
    }
}

/// A thread is named by its id (`thread:<id>`), not by its place: slides reordered, the reply
/// still goes to it; the thread deleted meanwhile, the reply is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_holds_its_thread_not_the_slides_place() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis(2).await;
        let target = f.deck().slides[1].comments[0].id.clone();
        f.rewrite(|deck| {
            if related {
                Arc::make_mut(&mut deck.slides[1]).comments.remove(0);
            } else {
                deck.slides.swap(0, 1)
            }
        });
        let id = format!("thread:{target}");
        f.run(&basis, json!({ "command": "comment.reply", "params": { "id": id, "body": "Mine" } }), related).await;
        if !related {
            let deck = f.deck();
            let thread = deck.slides[0].comments.iter().find(|thread| thread.id == target).expect("the thread, on its slide now first");
            assert_eq!(thread.replies.last().unwrap().text, "Mine");
        }
        f.kits.shutdown().await;
    }
}

/// The slide's own field: the current slide's background is replaced whole.
#[tokio::test(flavor = "multi_thread")]
async fn background_holds_the_current_slides_background_but_not_its_name() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis(1).await;
        f.rewrite(|deck| {
            let slide = Arc::make_mut(&mut deck.slides[0]);
            if related {
                slide.background = Some(kition_slide_model::Background::Fill {
                    fill: kition_slide_model::Fill::solid(kition_slide_model::Color::theme(kition_slide_model::SchemeSlot::Accent2)),
                });
            } else {
                slide.name = "Colleague's name".into();
            }
        });
        f.run(&basis, json!({ "command": "slide.background", "params": { "color": {"rgb": "#336699"} } }), related).await;
        if !related {
            let deck = f.deck();
            assert_eq!(deck.slides[0].name, "Colleague's name");
            assert!(deck.slides[0].background.is_some());
        }
        f.kits.shutdown().await;
    }
}

/// Inherited read: a layout change copies the chosen layout's placeholders.
#[tokio::test(flavor = "multi_thread")]
async fn slide_layout_holds_the_chosen_layouts_placeholders() {
    let f = Fixture::new();
    let basis = f.basis(3).await;
    f.rewrite(|deck| {
        let master = Arc::make_mut(&mut deck.masters[0]);
        let layout = master.layouts.iter_mut().find(|layout| layout.kind == LayoutType::TwoContent).unwrap();
        let title = layout.shapes.iter_mut().find(|shape| shape.ph_type().is_some_and(|kind| kind.is_title())).unwrap();
        title.name = "Colleague's placeholder".into();
    });
    let third = format!("slide:{}", f.deck().slides[2].id.0);
    f.run(&basis, json!({ "command": "slide.layout", "params": { "ids": [third], "layout": "twoContent" } }), true).await;
    f.kits.shutdown().await;
}

/// Held fields the call does not read: an animation set on a shape does not read its text.
#[tokio::test(flavor = "multi_thread")]
async fn animation_on_a_shape_allows_its_text_to_change() {
    let f = Fixture::new();
    let deck = f.deck();
    let target = format!("shape:{}", deck.slides[1].shapes[text_of(&deck, 1, "Box")].identity);
    let basis = f.basis(2).await;
    f.rewrite(|deck| set_text(deck, 1, "Box", "Colleague's box"));
    f.run(&basis, json!({ "command": "animation.set", "params": { "effect": "zoom", "ids": [target] } }), false).await;
    let deck = f.deck();
    text_of(&deck, 1, "Colleague's box");
    assert_eq!(deck.slides[1].animations.len(), 1);
    f.kits.shutdown().await;
}

/// Held an object the call does not read: a layout change re-maps placeholders; a text box on the
/// slide stays as it is.
#[tokio::test(flavor = "multi_thread")]
async fn slide_layout_allows_a_text_box_on_the_slide_to_change() {
    let f = Fixture::new();
    let basis = f.basis(2).await;
    f.rewrite(|deck| set_text(deck, 1, "Box", "Colleague's box"));
    let second = format!("slide:{}", f.deck().slides[1].id.0);
    f.run(&basis, json!({ "command": "slide.layout", "params": { "ids": [second], "layout": "twoContent" } }), false).await;
    let deck = f.deck();
    text_of(&deck, 1, "Colleague's box");
    assert_eq!(deck.layout(deck.slides[1].layout).unwrap().1.kind, LayoutType::TwoContent);
    f.kits.shutdown().await;
}

/// A reset clears what was set on the placeholders; a text box on the slide stays as it is.
#[tokio::test(flavor = "multi_thread")]
async fn slide_reset_holds_its_placeholders_but_not_a_text_box() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis(2).await;
        f.rewrite(|deck| if related { set_text(deck, 1, "Results", "Colleague's title") } else { set_text(deck, 1, "Box", "Colleague's box") });
        let second = format!("slide:{}", f.deck().slides[1].id.0);
        f.run(&basis, json!({ "command": "slide.reset", "params": { "id": second } }), related).await;
        if !related {
            let deck = f.deck();
            text_of(&deck, 1, "Colleague's box");
            text_of(&deck, 1, "Results");
        }
        f.kits.shutdown().await;
    }
}

/// The footer row is written on every slide: a footer someone changed is held, a text box is not.
#[tokio::test(flavor = "multi_thread")]
async fn footers_hold_the_slides_footers_but_not_a_text_box() {
    for related in [true, false] {
        let f = Fixture::new();
        f.call("run", json!({ "steps": [{ "command": "slide.headerFooter", "params": { "footerText": "Draft" } }] })).await.unwrap();
        let basis = f.basis(2).await;
        f.rewrite(|deck| if related { set_text(deck, 1, "Draft", "Colleague's footer") } else { set_text(deck, 1, "Box", "Colleague's box") });
        f.run(&basis, json!({ "command": "slide.headerFooter", "params": { "footerText": "Final" } }), related).await;
        if !related {
            let deck = f.deck();
            text_of(&deck, 1, "Colleague's box");
            text_of(&deck, 1, "Final");
        }
        f.kits.shutdown().await;
    }
}

/// A shape someone made an ordinary one is no longer the placeholder the write would change: another
/// would be put beside it.
fn plain(deck: &mut SlideFile, slide: usize, text: &str) {
    let at = text_of(deck, slide, text);
    let shape = &mut Arc::make_mut(&mut deck.slides[slide]).shapes[at];
    shape.ph = None;
    shape.xfrm = Some(Default::default());
}

/// A reset takes away an empty placeholder its layout has no place for: whatever someone changed of it
/// would go with it. A shape that was a placeholder at the read is held as one.
#[tokio::test(flavor = "multi_thread")]
async fn slide_reset_holds_what_it_takes_away() {
    for change in ["name", "placeholder"] {
        let f = Fixture::new();
        f.call("run", json!({ "steps": [{ "command": "slide.headerFooter", "params": { "footerText": "Draft" } }] })).await.unwrap();
        f.rewrite(|deck| set_text(deck, 1, "Draft", ""));
        let footer = |deck: &SlideFile| deck.slides[1].shapes.iter().position(|shape| shape.ph_type() == Some(PhType::Footer)).unwrap();
        let basis = f.basis(2).await;
        f.rewrite(|deck| match change {
            "name" => {
                let at = footer(deck);
                Arc::make_mut(&mut deck.slides[1]).shapes[at].name = "Colleague's footer".into();
            }
            _ => plain(deck, 1, "Results"),
        });
        let second = format!("slide:{}", f.deck().slides[1].id.0);
        f.run(&basis, json!({ "command": "slide.reset", "params": { "id": second } }), true).await;
        f.kits.shutdown().await;
    }
}

/// The deck's first master again, as a second one with ids of its own; its Two Content layout has no place
/// for a body.
fn second_master(deck: &mut SlideFile) -> usize {
    use kition_slide_model::{LayoutId, MasterId, Shape, ShapeId, identity};
    fn own(deck: &mut SlideFile, shapes: &mut [Shape]) {
        for shape in shapes {
            shape.id = ShapeId(deck.alloc_id());
            shape.identity = identity::fresh();
        }
    }
    deck.fix_next_id();
    let mut master = (*deck.masters[0]).clone();
    master.id = MasterId(deck.alloc_id());
    master.name = "Second".into();
    own(deck, &mut master.shapes);
    for layout in &mut master.layouts {
        layout.id = LayoutId(deck.alloc_id());
        layout.identity = identity::fresh();
        if layout.kind == LayoutType::TwoContent {
            layout.shapes.retain(|shape| shape.ph_type().is_some_and(|kind| kind.is_title()));
        }
        own(deck, &mut layout.shapes);
    }
    deck.masters.push(Arc::new(master));
    deck.masters.len() - 1
}

/// A layout type is looked up in the master of the slide it is given to, which need not be the master of
/// the slide being shown: what that layout takes away is held, and the other master's layout is not.
#[tokio::test(flavor = "multi_thread")]
async fn slide_layout_holds_the_layout_of_the_target_slides_master() {
    for related in [true, false] {
        let f = Fixture::new();
        f.rewrite(|deck| {
            let second = second_master(deck);
            let layout = deck.masters[second].layouts.iter().find(|layout| layout.kind == LayoutType::TitleAndContent).unwrap().id;
            Arc::make_mut(&mut deck.slides[1]).layout = layout;
            set_text(deck, 1, "One", "");
        });
        let deck = f.deck();
        let master = |slide: usize| deck.masters.iter().position(|master| master.layout(deck.slides[slide].layout).is_some()).unwrap();
        assert_eq!((master(0), master(1)), (0, 1), "the slides shown and changed are of two masters");
        let body = |deck: &SlideFile| {
            deck.slides[1].shapes.iter().position(|shape| shape.ph.is_some() && shape.text.as_ref().is_none_or(|text| text.is_empty())).unwrap()
        };
        let basis = f.basis(2).await;
        f.rewrite(|deck| {
            if related {
                let at = body(deck);
                Arc::make_mut(&mut deck.slides[1]).shapes[at].name = "Colleague's body".into();
            } else {
                let layouts = &mut Arc::make_mut(&mut deck.masters[0]).layouts;
                layouts.iter_mut().find(|layout| layout.kind == LayoutType::TwoContent).unwrap().shapes[0].name = "Colleague's title".into();
            }
        });
        let second = format!("slide:{}", f.deck().slides[1].id.0);
        f.run(&basis, json!({ "command": "slide.layout", "params": { "ids": [second], "layout": "twoContent" } }), related).await;
        if !related {
            let deck = f.deck();
            let (master, layout) = deck.layout(deck.slides[1].layout).unwrap();
            assert_eq!((master.id, layout.kind), (deck.masters[1].id, LayoutType::TwoContent));
            assert!(deck.slides[1].shapes.iter().all(|shape| shape.ph.is_none() || shape.text.as_ref().is_some_and(|text| !text.is_empty())));
        }
        f.kits.shutdown().await;
    }
}

/// The footers hold which shapes are placeholders, and whole only the parts the call asks for.
#[tokio::test(flavor = "multi_thread")]
async fn footers_hold_the_parts_they_ask_for() {
    for related in [true, false] {
        let f = Fixture::new();
        let row = json!({ "footerText": "Draft", "date": true, "dateText": "May" });
        f.call("run", json!({ "steps": [{ "command": "slide.headerFooter", "params": row }] })).await.unwrap();
        let basis = f.basis(2).await;
        f.rewrite(|deck| if related { plain(deck, 1, "Draft") } else { set_text(deck, 1, "May", "June") });
        f.run(&basis, json!({ "command": "slide.headerFooter", "params": { "footerText": "Final" } }), related).await;
        if !related {
            let deck = f.deck();
            text_of(&deck, 1, "June");
            text_of(&deck, 1, "Final");
        }
        f.kits.shutdown().await;
    }
}
