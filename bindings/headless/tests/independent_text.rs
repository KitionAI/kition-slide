//! Independent disk writers change inputs to text and table handlers.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::tools::CallOptions;
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use kition_slide_model::text::{Autofit, LevelStyle, RunProps, TextBody, TextDirection};
use kition_slide_model::{Fill, LayoutType, PhType, Placeholder, Shape, ShapeId, SlideFile};
use serde_json::{Value, json};

struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
    target: String,
}

impl Fixture {
    fn new(placeholder: bool, grouped: bool) -> Self {
        let mut doc = SlideDocument::create("Text.pptx", 960, 540).unwrap();
        let target = doc.execute("textBox.insert", json!({"text": "Before", "frame": {"x": 60, "y": 60, "width": 240, "height": 80}})).unwrap()["id"]
            .as_u64()
            .unwrap();
        if grouped {
            let neighbour = doc.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 320, "y": 60, "width": 40, "height": 80}})).unwrap()
                ["id"]
                .clone();
            doc.execute("arrange.group", json!({"ids": [target, neighbour]})).unwrap();
        }
        doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join("Text.pptx");
        std::fs::write(&path, doc.save(Some("Text.pptx")).unwrap()).unwrap();
        let mut deck = open(&path);
        let layout = deck.masters[0].layouts.iter().find(|layout| layout.kind == LayoutType::TitleAndContent).unwrap().id;
        Arc::make_mut(&mut deck.slides[0]).layout = layout;
        let target = ShapeId(target as u32);
        let shape = kition_slide_model::find_shape_mut(&mut Arc::make_mut(&mut deck.slides[0]).shapes, target).unwrap();
        shape.name = "Read target".into();
        shape.ph = placeholder.then_some(Placeholder { kind: PhType::Body, idx: 1, ..Default::default() });
        shape.text_box = !placeholder;
        shape.text = Some(TextBody::plain("Before"));
        shape.text.as_mut().unwrap().autofit =
            Some(if grouped { Autofit::Shrink { font_scale: 1.0, line_spacing_reduction: 0.0 } } else { Autofit::Resize });
        if grouped {
            shape.text.as_mut().unwrap().direction = Some(TextDirection::EastAsianVertical);
        }
        let target = kition_slide_engine::cmd::inspect::shape_tool_id(shape);
        if placeholder {
            let master = Arc::make_mut(&mut deck.masters[0]);
            let layout = master.layouts.iter_mut().find(|item| item.id == layout).unwrap();
            let parent =
                layout.shapes.iter_mut().find(|shape| shape.ph_type() == Some(PhType::Body) || shape.ph_type() == Some(PhType::Obj)).unwrap();
            parent.ph = Some(Placeholder { kind: PhType::Body, idx: 1, ..Default::default() });
            parent.text = Some(TextBody::default());
            parent
                .text
                .as_mut()
                .unwrap()
                .list_style
                .set(0, LevelStyle { run: RunProps { font_size: Some(18.0), ..Default::default() }, ..Default::default() });
        }
        std::fs::write(&path, kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        Self { kits, workspace, target }
    }

    fn file(&self) -> PathBuf {
        self.workspace.path().join("Text.pptx")
    }

    fn rewrite(&self, change: impl FnOnce(&mut SlideFile)) {
        let path = self.file();
        let mut deck = open(&path);
        change(&mut deck);
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap() - Duration::from_secs(3600);
        std::fs::write(&path, kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap()).unwrap();
        std::fs::File::options().write(true).open(path).unwrap().set_modified(modified).unwrap();
    }

    async fn call(&self, action: &str, mut params: Value) -> Result<Value, Value> {
        params["path"] = json!("Text.pptx");
        match parts::call_as(&self.kits, self.workspace.path(), &format!("slide_{action}"), &params, CallOptions::default(), "text-reader")
            .await
            .unwrap()
        {
            Ok(output) => Ok(output.output),
            Err(error) => Err(error.structured()),
        }
    }

    async fn basis(&self) -> String {
        self.call("inspect", json!({"target": {"slide": 1}})).await.unwrap()["revision"].as_str().unwrap().to_owned()
    }

    async fn write(&self, basis: &str, command: &str, related: bool) {
        let bytes = std::fs::read(self.file()).unwrap();
        let params = match command {
            "drawing.text" => json!({"ids": [self.target], "text": {"paragraphs": [{"runs": [{"text": "Mine"}]}]}}),
            _ => json!({"ids": [self.target]}),
        };
        let result = self.call("run", json!({"basis": basis, "steps": [{"command": command, "params": params}]})).await;
        if related {
            let error = result.expect_err("an input read by the handler changed on disk; the stale write must refuse");
            assert_eq!(error["error"]["code"], "conflict", "{error}");
            assert_eq!(std::fs::read(self.file()).unwrap(), bytes, "refusal wrote the file");
        } else {
            result.unwrap_or_else(|error| panic!("unrelated change refused: {error}"));
            let mut deck = open(&self.file());
            let shape = target_mut(&mut deck);
            if command == "drawing.text" {
                assert_eq!(shape.text.as_ref().unwrap().text(), "Mine");
            }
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

fn open(path: &std::path::Path) -> SlideFile {
    kition_slide_engine::cmd::file::open_slide_file("Text.pptx", &std::fs::read(path).unwrap()).unwrap()
}

fn target_mut(deck: &mut SlideFile) -> &mut Shape {
    let slide = Arc::make_mut(&mut deck.slides[0]);
    let id = {
        let mut id = None;
        kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
            if shape.name == "Read target" {
                id = Some(shape.id)
            }
        });
        id.unwrap()
    };
    kition_slide_model::find_shape_mut(&mut slide.shapes, id).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_font_size_step_resolving_the_layout_style_is_the_editors() {
    // A size relative to the layout's inherited one is the editor's step; an agent writes `fontSize` with drawing.text.
    let f = Fixture::new(true, false);
    f.refused_to_agent("format.increaseFontSize", json!({"ids": [f.target]}), "drawing.text").await;
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bold_toggle_resolving_the_master_style_is_the_editors() {
    // A toggle resolving the master's text style is the editor's step; an agent writes `bold` with drawing.text.
    let f = Fixture::new(true, false);
    f.refused_to_agent("format.bold", json!({"ids": [f.target]}), "drawing.text").await;
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn theme_fonts_are_held_but_master_name_is_not() {
    for related in [false, true] {
        let f = Fixture::new(false, false);
        let basis = f.basis().await;
        f.rewrite(|deck| {
            let master = Arc::make_mut(&mut deck.masters[0]);
            if related {
                master.theme.fonts.minor.latin = "Lora".into();
            } else {
                master.name = "Unrelated master name".into();
            }
        });
        f.write(&basis, "drawing.text", related).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_font_size_step_resolving_the_default_style_is_the_editors() {
    // A size relative to the deck's default text style is the editor's step; an agent writes `fontSize` with drawing.text.
    let f = Fixture::new(false, false);
    f.refused_to_agent("format.increaseFontSize", json!({"ids": [f.target]}), "drawing.text").await;
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ancestor_group_frame_is_held_but_another_slides_name_is_not() {
    for related in [false, true] {
        let f = Fixture::new(false, true);
        let basis = f.basis().await;
        f.rewrite(|deck| {
            if related {
                let group = Arc::make_mut(&mut deck.slides[0]).shapes.iter_mut().find(|shape| shape.is_group()).unwrap();
                group.xfrm.as_mut().unwrap().rotation = 90.0;
            } else {
                Arc::make_mut(&mut deck.slides[1]).name = "Unrelated".into();
            }
        });
        f.write(&basis, "drawing.text", related).await;
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn same_target_fill_change_does_not_refuse_text_set() {
    let f = Fixture::new(false, false);
    let basis = f.basis().await;
    f.rewrite(|deck| {
        target_mut(deck).fill = Some(Fill::None);
    });
    f.write(&basis, "drawing.text", false).await;
    assert_eq!(target_mut(&mut open(&f.file())).fill, Some(Fill::None));
    f.kits.shutdown().await;
}

/// The case regressions/issue-text-edit-creates-body names this test: entering text, which an agent
/// does with drawing.text, creates the body.
#[tokio::test(flavor = "multi_thread")]
async fn entering_text_edit_holds_the_body_it_may_create_but_allows_another_slide_name() {
    for related in [true, false] {
        let f = Fixture::new(false, false);
        // The handler creates a body only where there is none: a colleague who removed the
        // body makes the stale edit create one, so the write must refuse.
        if !related {
            f.rewrite(|deck| target_mut(deck).text = None);
        }
        let basis = f.basis().await;
        f.rewrite(|deck| {
            if related {
                target_mut(deck).text = None;
            } else {
                Arc::make_mut(&mut deck.slides[1]).name = "Unrelated".into();
            }
        });
        // An agent writes text with drawing.text (text.edit, the editor's caret, is not an agent's).
        f.write(&basis, "drawing.text", related).await;
        if !related {
            assert!(target_mut(&mut open(&f.file())).text.is_some(), "the command's stored body must be saved");
        }
        f.kits.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_text_caret_is_the_editors() {
    // The caret family is the editor's; an agent changes a shape's text with drawing.text.
    let f = Fixture::new(false, false);
    f.refused_to_agent("text.edit", json!({"id": f.target}), "drawing.text").await;
    f.refused_to_agent("text.insert", json!({"text": {"paragraphs": [{"runs": [{"text": "x"}]}]}}), "drawing.text").await;
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn formatting_a_shape_without_text_is_the_editors() {
    // Formatting a shape without a body is the editor's step; an agent writes the text with drawing.text.
    let f = Fixture::new(false, false);
    f.refused_to_agent("format.bold", json!({"ids": [f.target]}), "drawing.text").await;
    f.kits.shutdown().await;
}

// The editor still needs the exact inputs of relative formatting when an outside writer edits
// the presentation. Check the engine's read set and the agent boundary independently.
fn editor_format_inputs(f: &Fixture, command: &str) -> Vec<kition_kit::Premise> {
    let bytes = std::fs::read(f.file()).unwrap();
    let mut doc = SlideDocument::open("Text.pptx", &bytes).unwrap();
    doc.version().unwrap();
    let under = doc.under(command, &json!({"ids": [f.target]})).unwrap().unwrap();
    let deck = open(&f.file());
    let other = kition_slide_engine::cmd::inspect::slide_tool_id(deck.slides[1].id);
    for premise in &under.premises {
        if premise.id == other {
            assert!(premise.fields.as_ref().is_some_and(|fields| fields.iter().all(|field| field != "name")), "{premise:?}");
        }
    }
    assert_eq!(std::fs::read(f.file()).unwrap(), bytes);
    under.premises
}

#[tokio::test(flavor = "multi_thread")]
async fn layout_placeholder_text_style_is_held_but_another_slides_name_is_not() {
    let f = Fixture::new(true, false);
    f.rewrite(|deck| {
        let layout_id = deck.slides[0].layout;
        let layout = Arc::make_mut(&mut deck.masters[0]).layouts.iter_mut().find(|layout| layout.id == layout_id).unwrap();
        let shape = layout.shapes.iter_mut().find(|shape| shape.ph_type() == Some(PhType::Body)).unwrap();
        let body = shape.text.as_mut().unwrap();
        body.list_style.set(0, LevelStyle { run: RunProps { font_size: Some(37.0), ..Default::default() }, ..Default::default() });
        Arc::make_mut(&mut deck.slides[1]).name = "Unrelated".into();
    });
    let held = editor_format_inputs(&f, "format.increaseFontSize");
    assert!(
        held.iter().any(|p| {
            p.id.as_str().is_some_and(|id| id.starts_with("layout:"))
                && p.fields.as_ref().is_some_and(|fields| fields.iter().any(|field| field.starts_with("shapes.") && field.ends_with(".text.props")))
        }),
        "missing the inherited layout style: {held:?}"
    );
    assert!(
        held.iter().any(|p| p.fields.as_ref().is_some_and(|fields| fields.iter().any(|field| field == "props"))),
        "missing the TextBody register: {held:?}"
    );
    f.refused_to_agent("format.increaseFontSize", json!({"ids":[f.target]}), "drawing.text").await;
    f.kits.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn formatting_without_a_body_holds_default_typography_but_allows_another_slide_name() {
    let f = Fixture::new(false, false);
    f.rewrite(|deck| {
        let shape = target_mut(deck);
        shape.text = None;
        shape.text_box = false;
        deck.default_text_style.set(0, LevelStyle { run: RunProps { bold: Some(true), ..Default::default() }, ..Default::default() });
        Arc::make_mut(&mut deck.slides[1]).name = "Unrelated".into();
    });
    assert!(target_mut(&mut open(&f.file())).text.is_none());
    let held = editor_format_inputs(&f, "format.bold");
    assert!(
        held.iter().any(|p| p.id == "slide-file" && p.fields.as_ref().is_some_and(|fields| fields.iter().any(|field| field == "defaultTextStyle"))),
        "missing default typography: {held:?}"
    );
    f.refused_to_agent("format.bold", json!({"ids":[f.target]}), "drawing.text").await;
    f.kits.shutdown().await;
}
