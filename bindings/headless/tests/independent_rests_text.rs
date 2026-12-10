//! Text, format and table writes hold what their handlers read and no more.
//! An independent writer changes the file between the basis and the write: a change the handler
//! reads refuses the stale write, an unrelated one lets it apply.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod parts;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kition_kit::KitDocument;
use kition_kits::tools::{self, CallOptions};
use kition_kits::{KitDefinition, KitManager};
use kition_slide_kit::SlideDocument;
use kition_slide_model::text::{Autofit, TextBody};
use kition_slide_model::{Shape, SlideFile};
use serde_json::{Value, json};

const FILE: &str = "Rests.pptx";

struct Fixture {
    kits: KitManager,
    workspace: tempfile::TempDir,
}

/// Slide 1: "Filler" (a plain rectangle), "Plain" (a rectangle with text, no autofit), "Group"
/// of "Member A" and "Member B" (rectangles with text), "Grid" (a 2x2 table). Slide 2: blank.
impl Fixture {
    fn new() -> Self {
        let mut doc = SlideDocument::create(FILE, 960, 540).unwrap();
        doc.execute("slide.new", json!({"layout": "blank"})).unwrap();
        doc.execute("slide.go", json!({"index": 0})).unwrap();
        let number = |value: Value| value["id"].as_u64().unwrap() as u32;
        let filler = number(doc.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 20, "y": 20, "width": 40, "height": 40}})).unwrap());
        let plain = number(doc.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 100, "y": 20, "width": 200, "height": 80}})).unwrap());
        let a = number(doc.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 100, "y": 200, "width": 120, "height": 60}})).unwrap());
        let b = number(doc.execute("shape.insert", json!({"preset": "rect", "frame": {"x": 260, "y": 200, "width": 120, "height": 60}})).unwrap());
        doc.execute("arrange.group", json!({"ids": [a, b]})).unwrap();
        let grid =
            number(doc.execute("table.insert", json!({"rows": 2, "columns": 2, "frame": {"x": 500, "y": 300, "width": 200, "height": 80}})).unwrap());
        let workspace = tempfile::tempdir().unwrap();
        let path = workspace.path().join(FILE);
        std::fs::write(&path, doc.save(Some(FILE)).unwrap()).unwrap();
        let mut deck = open(&path);
        let slide = Arc::make_mut(&mut deck.slides[0]);
        for (id, name, text) in
            [(filler, "Filler", None), (plain, "Plain", Some("Plain text")), (a, "Member A", Some("Alpha")), (b, "Member B", Some("Beta"))]
        {
            let shape = kition_slide_model::find_shape_mut(&mut slide.shapes, kition_slide_model::ShapeId(id)).unwrap();
            shape.name = name.into();
            if let Some(text) = text {
                let mut body = TextBody::plain(text);
                body.autofit = Some(Autofit::None);
                shape.text = Some(body);
            }
        }
        kition_slide_model::find_shape_mut(&mut slide.shapes, kition_slide_model::ShapeId(grid)).unwrap().name = "Grid".into();
        slide.shapes.iter_mut().find(|shape| shape.is_group()).unwrap().name = "Group".into();
        std::fs::write(&path, kition_slide_engine::cmd::file::save_bytes(&deck, "pptx").unwrap()).unwrap();
        let definition = KitDefinition::from_manifest_text(include_str!("../../../kit.json")).unwrap();
        let kits = KitManager::new(Some(workspace.path().to_path_buf()), vec![(definition, Some(PathBuf::from(env!("CARGO_BIN_EXE_kition-slide"))))]);
        Self { kits, workspace }
    }

    fn file(&self) -> PathBuf {
        self.workspace.path().join(FILE)
    }

    fn deck(&self) -> SlideFile {
        open(&self.file())
    }

    /// The tool id of the shape named `name` on slide 1.
    fn id(&self, name: &str) -> String {
        let mut deck = self.deck();
        kition_slide_engine::cmd::inspect::shape_tool_id(named(&mut deck, name))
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
        params["path"] = json!(FILE);
        match parts::call_as(&self.kits, self.workspace.path(), &format!("slide_{action}"), &params, CallOptions::default(), "rests-text")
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

    /// Runs `command` with `basis`: refused untouched when `related`, else applied.
    async fn write(&self, basis: &str, command: &str, params: Value, related: bool) {
        let bytes = std::fs::read(self.file()).unwrap();
        let result = self.call("run", json!({"basis": basis, "steps": [{"command": command, "params": params}]})).await;
        if related {
            let error = result.expect_err("an input read by the handler changed on disk; the stale write must refuse");
            assert_eq!(error["error"]["code"], "conflict", "{error}");
            assert_eq!(std::fs::read(self.file()).unwrap(), bytes, "refusal wrote the file");
        } else {
            result.unwrap_or_else(|error| panic!("unrelated change refused: {error}"));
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
    kition_slide_engine::cmd::file::open_slide_file(FILE, &std::fs::read(path).unwrap()).unwrap()
}

fn named<'a>(deck: &'a mut SlideFile, name: &str) -> &'a mut Shape {
    let slide = Arc::make_mut(&mut deck.slides[0]);
    let mut id = None;
    kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
        if shape.name == name {
            id = Some(shape.id)
        }
    });
    kition_slide_model::find_shape_mut(&mut slide.shapes, id.unwrap()).unwrap()
}

fn bold(shape: &Shape) -> bool {
    shape.text.as_ref().unwrap().paragraphs.iter().flat_map(|p| &p.runs).all(|run| run.props.bold == Some(true))
}

fn rename_slide_2(deck: &mut SlideFile) {
    Arc::make_mut(&mut deck.slides[1]).name = "Unrelated".into();
}

/// Formatting a group's members' text is the editor's (`format.bold` on the group): an agent writes
/// each member's text with `drawing.text`, and the step is refused naming it.
#[tokio::test(flavor = "multi_thread")]
async fn formatting_a_group_is_the_editors_and_an_agent_writes_each_members_text() {
    let f = Fixture::new();
    f.refused_to_agent("format.bold", json!({"ids": [f.id("Group")], "on": true}), "drawing.text").await;
    f.kits.shutdown().await;
}

/// Held positions the call does not depend on: writing text does not read where the shape is.
#[tokio::test(flavor = "multi_thread")]
async fn formatting_allows_a_z_order_change_but_holds_the_text() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.rewrite(|deck| {
            if related {
                named(deck, "Plain").text = Some(TextBody::plain("Colleague"));
            } else {
                let shapes = &mut Arc::make_mut(&mut deck.slides[0]).shapes;
                let at = shapes.iter().position(|shape| shape.name == "Filler").unwrap();
                let filler = shapes.remove(at);
                shapes.push(filler);
            }
        });
        let italic = json!({"ids": [f.id("Plain")], "text": {"paragraphs": [{"runs": [{"text": "Plain text", "italic": true}]}]}});
        f.write(&basis, "drawing.text", italic, related).await;
        if !related {
            let mut deck = f.deck();
            let shape = named(&mut deck, "Plain");
            assert!(shape.text.as_ref().unwrap().paragraphs[0].runs.iter().all(|run| run.props.italic == Some(true)));
            assert_eq!(deck.slides[0].shapes.last().unwrap().name, "Filler");
        }
        f.kits.shutdown().await;
    }
}

/// Held fields the call does not read: a box that does not fit its text keeps its frame.
#[tokio::test(flavor = "multi_thread")]
async fn formatting_a_box_that_does_not_fit_allows_its_frame_to_move() {
    let f = Fixture::new();
    let basis = f.basis().await;
    f.rewrite(|deck| named(deck, "Plain").xfrm.as_mut().unwrap().x = 333.0);
    let bold_text = json!({"ids": [f.id("Plain")], "text": {"paragraphs": [{"runs": [{"text": "Plain text", "bold": true}]}]}});
    f.write(&basis, "drawing.text", bold_text, false).await;
    let mut deck = f.deck();
    let shape = named(&mut deck, "Plain");
    assert!(bold(shape));
    assert_eq!(shape.xfrm.unwrap().x, 333.0);
    f.kits.shutdown().await;
}

/// A bold toggle that resolves the default text style is the editor's (`format.bold` without
/// `on`): an agent writes the run's `bold` with `drawing.text`, and the step is refused naming it.
#[tokio::test(flavor = "multi_thread")]
async fn a_bold_toggle_is_the_editors_and_an_agent_writes_bold_text() {
    let f = Fixture::new();
    f.refused_to_agent("format.bold", json!({"ids": [f.id("Plain")]}), "drawing.text").await;
    f.refused_to_agent("format.bold", json!({"ids": [f.id("Plain")], "on": true}), "drawing.text").await;
    f.kits.shutdown().await;
}

/// Held fields the call does not read: a table style write reads the table's style, not its frame
/// or its cells.
#[tokio::test(flavor = "multi_thread")]
async fn table_style_allows_frame_and_cell_changes_but_holds_the_style() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.rewrite(|deck| {
            let grid = named(deck, "Grid");
            if related {
                if let kition_slide_model::ShapeKind::Table(table) = &mut grid.kind {
                    table.band_row = !table.band_row;
                }
            } else {
                grid.xfrm.as_mut().unwrap().y = 222.0;
                if let kition_slide_model::ShapeKind::Table(table) = &mut grid.kind {
                    table.rows[1].cells[1].text = TextBody::plain("Colleague cell");
                }
            }
        });
        f.write(&basis, "table.style", json!({"id": f.id("Grid"), "style": "grid"}), related).await;
        if !related {
            let mut deck = f.deck();
            let grid = named(&mut deck, "Grid");
            assert_eq!(grid.xfrm.unwrap().y, 222.0);
            let kition_slide_model::ShapeKind::Table(table) = &grid.kind else { panic!("not a table") };
            assert_eq!(table.style, "grid");
            assert_eq!(table.rows[1].cells[1].text.text(), "Colleague cell");
        }
        f.kits.shutdown().await;
    }
}

/// A layout placeholder read: without text being edited, field.insertSlideNumber turns on the slide
/// number on every slide, copying each layout's Slide Number placeholder.
#[tokio::test(flavor = "multi_thread")]
async fn slide_number_footer_holds_the_layout_placeholder_but_allows_a_slide_name() {
    for related in [true, false] {
        let f = Fixture::new();
        let basis = f.basis().await;
        f.rewrite(|deck| {
            if related {
                // The placeholder each slide's copy takes its name from.
                let layout = deck.slides[0].layout;
                let master = deck.masters.iter_mut().find(|master| master.layout(layout).is_some()).unwrap();
                let layout = Arc::make_mut(master).layouts.iter_mut().find(|item| item.id == layout).unwrap();
                let placeholder = layout.shapes.iter_mut().find(|shape| shape.ph_type() == Some(kition_slide_model::PhType::SlideNum)).unwrap();
                placeholder.name = "Colleague number".into();
            } else {
                rename_slide_2(deck);
            }
        });
        f.write(&basis, "slide.headerFooter", json!({"slideNumber": true}), related).await;
        if !related {
            let deck = f.deck();
            assert!(deck.header_footer.slide_number);
            assert_eq!(deck.slides[1].name, "Unrelated");
        }
        f.kits.shutdown().await;
    }
}

/// The slide's own field: the footer path adds a placeholder to each slide from the kinds it has.
#[tokio::test(flavor = "multi_thread")]
async fn slide_number_footer_holds_each_slides_shapes() {
    let f = Fixture::new();
    let basis = f.basis().await;
    f.rewrite(|deck| {
        let filler = deck.slides[0].shapes.iter().find(|shape| shape.name == "Filler").cloned().unwrap();
        let slide = Arc::make_mut(&mut deck.slides[1]);
        slide.shapes.push(Shape { id: kition_slide_model::ShapeId(900), identity: Default::default(), name: "Colleague".into(), ..filler });
    });
    f.write(&basis, "slide.headerFooter", json!({"slideNumber": true}), true).await;
    f.kits.shutdown().await;
}

/// A link to a slide by its id holds that slide (where it is), not its content: renaming the
/// linked slide applies. (A colleague's slide inserted before it cannot be told apart by a file
/// rewrite: the outside journal names slides by their place, so the slide now at that index keeps
/// the identity the link holds.)
#[tokio::test(flavor = "multi_thread")]
async fn slide_link_allows_the_linked_slides_name_to_change() {
    let f = Fixture::new();
    let plain = f.id("Plain");
    let target = f.deck().slides[1].id;
    let basis = f.basis().await;
    f.rewrite(rename_slide_2);
    f.write(&basis, "link.insert", json!({"ids": [plain], "slide": format!("slide:{}", target.0)}), false).await;
    let mut deck = f.deck();
    assert_eq!(deck.slides[1].name, "Unrelated");
    let link = named(&mut deck, "Plain").click.clone().unwrap();
    assert_eq!(link.action, kition_slide_model::text::slide_action(target));
    f.kits.shutdown().await;
}

/// Held fields the call does not read: linking a shape replaces its click action only.
#[tokio::test(flavor = "multi_thread")]
async fn shape_link_allows_a_fill_change_but_holds_the_click_action() {
    for related in [true, false] {
        let f = Fixture::new();
        let destination = f.deck().slides[1].id;
        let basis = f.basis().await;
        f.rewrite(|deck| {
            let plain = named(deck, "Plain");
            if related {
                plain.click = Some(kition_slide_model::text::Hyperlink {
                    action: kition_slide_model::text::Action::Url { url: "https://colleague.example".into() },
                    tooltip: String::new(),
                    highlight_click: false,
                });
            } else {
                plain.fill = Some(kition_slide_model::Fill::None);
            }
        });
        f.write(&basis, "link.insert", json!({"ids": [f.id("Plain")], "slide": format!("slide:{}", destination.0)}), related).await;
        if !related {
            let mut deck = f.deck();
            let plain = named(&mut deck, "Plain");
            assert_eq!(plain.fill, Some(kition_slide_model::Fill::None));
            assert!(matches!(plain.click.as_ref().unwrap().action, kition_slide_model::text::Action::Slide { .. }));
        }
        f.kits.shutdown().await;
    }
}
