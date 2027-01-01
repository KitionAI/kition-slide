//! # kition-slide-kit
//!
//! The Slide engine for Kition's in-page editor, on the Kition SDK. [`SlideDocument`]
//! implements [`KitDocument`] for slides in Kition Slide's native format (`.kslide`, and PowerPoint
//! `.pptx` through Kition Slide's own import and export) and [`KitTools`] for Kition Slide's pointer tools:
//! Select, Text Box, the shapes, freeforms, and ink, running in the engine as they do in the app.
//!
//! Document pixels are points, with the slides stacked top to bottom on one canvas (a margin
//! around them and a gap between), so the host scrolls through the slides. A click on another
//! slide makes it the current one; the tools act on the current slide. The canvas around the
//! slides is a light neutral pasteboard.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod acts;
mod agent;
pub use agent::serve_agents_only;
pub mod check;
pub mod collab;
pub use kdm_model;
pub use kition_slide_fonts::package::fonts_from_package;
mod damage;
pub mod described;
mod files;
pub mod gallery;
mod instance;
mod lent_fonts;
mod live;
mod package_fonts;
mod rests_deck;
mod rests_drawing;
mod rests_media;
mod rests_other;
mod rests_shapes;
mod rests_slides;
mod rests_tables;
mod rests_text;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, Weak};

use kition_kit::raster::{self, Frame};
use kition_kit::tools::{KitTools, PointerAction, ToolDamage, ToolInfo, ToolMods, ToolOverlay, ToolPointer, ToolRequest, ToolResponse};
use kition_kit::{CallContext, KitCommand, KitDocument, MAX_RENDER_SIDE};
use kition_slide_engine::cmd::{self, shape_affine, slide_xfrm_of, xfrm_of};
use kition_slide_engine::tools::{Mods, PointerEvent, PointerKind, Pointing, TOL_PX, ToolKind, handles};
use kition_slide_engine::{CallSlide, DocState, Session, Target, UiRequest};
use kition_slide_geom::{Point, Xfrm};
use kition_slide_model::SlideFile;
use kition_slide_render::{Image, RenderOpts};
use serde_json::{Value, json};

/// Canvas around the slides, in points.
pub const MARGIN: f64 = 40.0;
/// Space between two slides, in points.
pub const GAP: f64 = 40.0;
/// The size kition-headless gives the document it makes only to list the commands of, which is
/// never shown: no slide is so small.
const LISTED_SIZE: (u32, u32) = (64, 64);
/// Hit tolerance in screen pixels: the engine measures its handles' reach from it.
const HIT_PX: f64 = TOL_PX;
/// The grid spacing a person may set, in points (about 0.035 cm to 7 cm).
const MIN_GRID_PT: f64 = 1.0;
const MAX_GRID_PT: f64 = 200.0;
/// Memory the 1:1 slide images kept for zoomed-out views may take (about 90 slides of 960 × 540
/// points). Past it the least recently drawn images go, never one the frame being drawn uses, so a
/// long slide file scrolls without repainting every slide.
const CACHE_BYTES: usize = 192 << 20;

/// The canvas around and between the slides: a light neutral, opaque.
const PASTEBOARD: [u8; 4] = [238, 238, 242, 255];
/// The slide kit's brand colour (`ui.brand.light` in `kit.json`); the slides are always drawn light.
const ACCENT: [u8; 4] = [192, 85, 13, 255];
const HANDLE: [u8; 4] = [255, 255, 255, 255];
const ADJUST: [u8; 4] = [255, 210, 63, 255];
const TEXT_SELECTION: [u8; 4] = [192, 85, 13, 64];
const CARET: [u8; 4] = [20, 20, 20, 255];
/// The line under what an input method composes: dark, and not the caret's colour, which blinks.
const PREEDIT_UNDERLINE: [u8; 4] = [64, 64, 64, 255];
const GUIDE: [u8; 4] = [234, 67, 53, 255];
/// A locked object's handles: grey, and they take no press.
const LOCKED_HANDLE: [u8; 4] = [160, 160, 160, 255];
/// The thin frame around the group whose member is selected.
const GROUP_FRAME: [u8; 4] = [128, 128, 128, 255];

/// The tools on the rail: (id, label, shortcut, icon, group).
const TOOLS: &[(&str, &str, Option<&str>, &str, usize)] = &[
    ("select", "Select", Some("Escape"), "tool-selection", 0),
    ("textBox", "Text Box", Some("T"), "tool-type", 1),
    ("rect", "Rectangle", Some("R"), "tool-rect", 2),
    ("roundRect", "Rounded Rectangle", None, "tool-rounded-rect", 2),
    ("ellipse", "Oval", Some("O"), "tool-ellipse", 2),
    ("triangle", "Triangle", None, "tool-polygon", 2),
    ("rightArrow", "Arrow", None, "tool-arrow", 2),
    ("star5", "Star", None, "tool-star", 2),
    ("line", "Line", Some("L"), "tool-line", 3),
    ("straightConnector1", "Connector", None, "tool-connector", 3),
    ("freeform", "Freeform", None, "tool-pen", 4),
    ("scribble", "Scribble", None, "tool-pencil", 4),
    ("pen", "Pen", Some("P"), "tool-brush", 5),
    ("redPen", "Red Pen", None, "tool-brush", 5),
    ("bluePen", "Blue Pen", None, "tool-brush", 5),
    ("pencil", "Pencil", None, "tool-brush", 5),
    ("highlighter", "Highlighter", None, "tool-highlighter", 5),
    ("eraser", "Eraser", None, "tool-eraser", 5),
];

fn tool_kind(id: &str) -> Option<ToolKind> {
    Some(match id {
        "select" => ToolKind::Select,
        "textBox" => ToolKind::TextBox,
        "pen" => ToolKind::Ink { mode: "pen".into(), color: kition_slide_color::Rgba::BLACK, width: 2.0 },
        "redPen" => ToolKind::Ink { mode: "pen".into(), color: kition_slide_color::Rgba::rgb(216, 63, 63), width: 1.5 },
        "bluePen" => ToolKind::Ink { mode: "pen".into(), color: kition_slide_color::Rgba::rgb(46, 111, 216), width: 1.5 },
        "pencil" => ToolKind::Ink { mode: "pencil".into(), color: kition_slide_color::Rgba::rgb(90, 90, 90), width: 1.0 },
        "highlighter" => ToolKind::Ink { mode: "highlighter".into(), color: kition_slide_color::Rgba { r: 255, g: 230, b: 0, a: 255 }, width: 12.0 },
        "eraser" => ToolKind::Ink { mode: "eraser".into(), color: kition_slide_color::Rgba::BLACK, width: 2.0 },
        // Any preset shape draws, as do the freeform tools.
        other => return gallery::shape_tool(other),
    })
}

fn tool_id(kind: &ToolKind) -> String {
    match kind {
        ToolKind::Select => "select".into(),
        ToolKind::TextBox => "textBox".into(),
        ToolKind::Shape { preset } => preset.clone(),
        ToolKind::Ink { mode, color, width } if mode == "pen" => {
            if *color == kition_slide_color::Rgba::rgb(216, 63, 63) {
                "redPen".into()
            } else if *color == kition_slide_color::Rgba::rgb(46, 111, 216) {
                "bluePen".into()
            } else {
                "pen".into()
            }
        }
        ToolKind::Ink { mode, .. } => mode.clone(),
    }
}

/// Where a slide lies on the canvas, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SlideArea {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// One cached 1:1 slide image and what it was rendered from.
struct Cached {
    /// The slide, its masters, the slide count, and the shape whose text is edited on it.
    key: (usize, usize, usize, Option<u32>),
    image: Image,
    /// The frame that last drew it ([`SlideDocument::frame`]).
    used: u64,
}

/// The whole canvas drawn at one scale other than 1:1: a zoom times the device
/// pixel ratio is almost never exactly 1, and each repaint of the view at it drew the whole slide
/// again. Kept while the slide file drawn, the slide, the text being edited, the pasteboard, the
/// scale, the fonts and the day are the ones it was drawn with; a view, a scroll or the margin kit-editor
/// grows around the view is then copied from it. Premultiplied, on the canvas's pixel grid at that
/// scale (pixel (0, 0) at canvas point (0, 0)).
struct Scaled {
    doc: Arc<SlideFile>,
    slide: usize,
    editing: Option<u32>,
    pasteboard: [u8; 4],
    scale: u64,
    with: DrawnWith,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// The most pixels the whole canvas is kept at a scale ([`Scaled`]): about 30 MB.
const SCALED_PIXELS: u64 = 8 << 20;
/// A request at least this part of the whole canvas draws the whole canvas into [`Scaled`].
const SCALED_SHARE: f64 = 0.4;

/// Font files that came since the engine started: drawings kept from before may lack
/// glyphs they now have.
static FONTS_ADDED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What a kept drawing was made with beside the slides: the fonts there were ([`FONTS_ADDED`]) and
/// the day on the person's clock, which its date fields show.
type DrawnWith = (u64, i64);

fn drawn_with() -> DrawnWith {
    (FONTS_ADDED.load(std::sync::atomic::Ordering::Relaxed), kition_kit::clock::local_now().div_euclid(86_400_000))
}

/// What a slide's thumbnail was drawn from ([`SlideDocument::slide_stamps`]): the slide itself,
/// the masters (with their layouts and theme), its number, the slide size, the footer settings, the
/// fonts and the day.
/// The slide and masters are held, not only their addresses, so a freed slide's address taken by
/// another is never taken for it.
struct Drawn {
    slide: Arc<kition_slide_model::Slide>,
    masters: Vec<Arc<kition_slide_model::Master>>,
    number: u32,
    size: (u64, u64),
    footer: kition_slide_model::HeaderFooter,
    /// The fonts and the day then.
    with: DrawnWith,
    stamp: u32,
}

/// The slide panel's slides selected (indexes from 0, in deck order): the current one alone when
/// none were chosen.
fn selected_slides(st: &DocState) -> Vec<usize> {
    let mut at: Vec<usize> = st.selection.slides.iter().filter_map(|id| st.doc.slide_index(*id)).collect();
    at.sort_unstable();
    at.dedup();
    if at.is_empty() && st.selection.slide < st.doc.slides.len() {
        at.push(st.selection.slide);
    }
    at
}

/// Drops the least recently drawn images until the cache holds at most `budget` bytes, keeping
/// every image the current `frame` drew (a frame may need more than the budget).
fn evict(cache: &mut HashMap<usize, Cached>, frame: u64, budget: usize) {
    let mut total: usize = cache.values().map(|cached| cached.image.pixels.len()).sum();
    while total > budget {
        let Some((&index, _)) = cache.iter().filter(|(_, cached)| cached.used < frame).min_by_key(|(_, cached)| cached.used) else { break };
        if let Some(cached) = cache.remove(&index) {
            total -= cached.image.pixels.len();
        }
    }
}

/// One open slides document.
pub struct SlideDocument {
    session: Session,
    /// The last inspected deck and its session-local revision for comment threads and anchors.
    content_revision: RefCell<(Weak<SlideFile>, u64)>,
    /// The format of the document's own file ([`SlideDocument::format_of`] its name).
    own_format: &'static str,
    /// See [`SlideDocument::unheld_assets`].
    unheld: RefCell<Vec<(String, String)>>,
    /// Thread ids left out of the last file, for the save notice.
    unheld_threads: RefCell<Vec<String>>,
    /// An isolated command/model prefix may contain a creation not inserted into its owner yet.
    /// Such a copy is never saved or returned as a live document.
    premise_plan: bool,
    /// A live batch's available parts, refreshed between its command and model operations.
    batch_media: RefCell<Weak<Mutex<BatchMedia>>>,
    /// The slide the call under way named (its `target`, a step's `at.part` or `on`) or made. While it
    /// is the current one, a read of the current slide is of the slide the call means
    /// ([`agent::names_its_slide`]); after it is deleted, or its making undone, another is current.
    named_slide: Option<kition_slide_model::SlideId>,
    /// The slide a gesture started on; it stays the target until the gesture ends.
    gesture_slide: Option<usize>,
    /// Pointer position (canvas points) for the overlays' hover state.
    zoom: f64,
    cache: RefCell<HashMap<usize, Cached>>,
    /// What the cached slides were drawn with: a face added since changes them, and so does the next day.
    cache_with: std::cell::Cell<DrawnWith>,
    /// The canvas at the last scale other than 1:1 it was drawn whole at ([`Scaled`]).
    scaled: RefCell<Option<Scaled>>,
    /// The scale the canvas was last drawn at.
    drawn_at: Cell<f64>,
    /// Counts the frames drawn from the cache, so the least recently drawn images go first.
    frame: Cell<u64>,
    /// The tool the host was last told is active (see [`KitTools::state`]).
    reported: RefCell<String>,
    /// Requests the engine made through commands, for the next tool answer.
    requests: RefCell<Vec<ToolRequest>>,
    /// Only the current slide is on the canvas (an editor's normal view), not all the slides
    /// stacked (the default, which agents and overview editors use).
    single: bool,
    /// Around and between the slides (`setBackdrop`): the host's canvas color in an editor.
    pasteboard: [u8; 4],
    /// Where the pointer last was on the current slide (slide points), for its cursor.
    pointer_at: Option<Point>,
    /// What each slide's thumbnail shows now, by slide id ([`SlideDocument::slide_stamps`]).
    drawn: RefCell<HashMap<kition_slide_model::SlideId, Drawn>>,
    /// The slides whose text asked for its fonts ([`package_fonts`]).
    looked_through: RefCell<package_fonts::LookedThrough>,
    /// The last stamp given.
    stamps: Cell<u32>,
    /// What the canvas showed before the tool event being answered ([`damage`]).
    picture_before: Option<damage::Picture>,
    /// The revision before the tool event being answered.
    revision_before: u64,
    /// Where the current slide's shapes draw, as last read ([`damage`]).
    footprints: damage::Footprints,
    /// What the pointer gesture under way changed of the pixels so far (canvas points), and
    /// whether a step of it changed what is not known: drawn again from the whole slide when it
    /// ends ([`KitTools::take_damage`]).
    gesture_area: Option<[f64; 4]>,
    gesture_whole: bool,
    /// The next area drawn at a scale other than 1:1 comes from the whole canvas drawn afresh
    /// ([`Scaled`]): after a gesture, so the slide then shows exactly what a full redraw shows.
    whole_next: Cell<bool>,
    /// What the frames of the transition last drawn share ([`SlideDocument::render_transition`]).
    stills: RefCell<Option<(StillsOf, kition_slide_render::TransitionStills)>>,
}

/// Which transition the kept stills are of: the deck, the slide left and the one that comes with
/// the steps each has played (`None`: without its animations), the width, and whether they are in parts.
struct StillsOf {
    deck: Weak<SlideFile>,
    from: Option<usize>,
    left: Option<Vec<usize>>,
    to: usize,
    done: Option<Vec<usize>>,
    width: u32,
    parts: bool,
}

impl PartialEq for StillsOf {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.deck, &other.deck)
            && (self.from, &self.left, self.to, &self.done, self.width, self.parts)
                == (other.from, &other.left, other.to, &other.done, other.width, other.parts)
    }
}

#[derive(Default)]
struct BatchMedia {
    blobs: BTreeMap<String, u64>,
    missing: BTreeMap<kition_kit::kdm::ObjectId, Value>,
    /// The stored objects the deck has before the batch's model operations
    /// ([`kdm_model::stored_objects`]): one they take out of every container leaves the deck.
    existing: BTreeSet<kition_kit::kdm::ObjectId>,
}

/// The editor's state in [`KitDocument::inspect`], as JSON Pointers: the current slide, the
/// selection, what is selected, Slide Master view, text being edited, whether characters of it
/// are selected, the slides selected in the slide panel, and the session's content revision.
/// A headless host leaves these session values out of what an agent reads
/// (`kition_headless::KitInfo::volatile`).
pub const EDITOR_STATE: &[&str] =
    &["/slide", "/selection", "/selectedKinds", "/target", "/editingText", "/textSelected", "/selectedSlides", "/contentRevision"];

/// `file` commands that only produce bytes or files from the slide, leaving it as it is.
const FILE_OUTPUTS: &[&str] = &["file.saveBytes", "file.render", "file.export", "file.saveCopy", "file.print", "file.recovery.list", "file.inspect"];

/// Whether running a command changes the slide (the catalog's `mutates`): its edits (the
/// engine's undoable commands), undo and redo, and the `file` commands that replace, reload, close,
/// or save it. Entering text editing can materialize a missing stored text body.
fn changes_document(spec: &cmd::CommandSpec) -> bool {
    spec.undoable || matches!(spec.id, "edit.undo" | "edit.redo" | "text.edit") || (spec.id.starts_with("file.") && !FILE_OUTPUTS.contains(&spec.id))
}

/// The deck as `inspect` lists it, with what an agent writes in: each slide's objects, each
/// layout's placeholders, and the `formats` they name ([`cmd::inspect::deck_outline`]).
fn with_objects(read: &mut Value, deck: &kition_slide_model::SlideFile) {
    fn add(listed: Option<&mut Value>, more: Vec<Value>) {
        for (listed, more) in listed.and_then(Value::as_array_mut).into_iter().flatten().zip(more) {
            if let (Some(listed), Value::Object(mut more)) = (listed.as_object_mut(), more) {
                if let Some(Value::Array(layouts)) = more.remove("layouts") {
                    add(listed.get_mut("layouts"), layouts);
                }
                listed.extend(more);
            }
        }
    }
    let outline = cmd::inspect::deck_outline(deck, read.to_string().len());
    add(read.get_mut("slides"), outline.slides);
    add(read.get_mut("masters"), outline.masters);
    read["formats"] = Value::Object(outline.formats);
}

fn engine_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Why a command did not run, with the reason typed (`kition_kit::failure`) so a host answers
/// its error code without reading the wording: an unknown command, one that cannot run now (or
/// with no slide file open), and wrong parameters. The engine's other errors carry no reason of
/// their own and are passed on as they read.
fn command_failure(error: kition_slide_engine::EngineError) -> String {
    use kition_kit::failure::{CommandFailure, failure};
    use kition_slide_engine::EngineError;
    match error {
        EngineError::UnknownCommand(_) => failure(CommandFailure::NotFound, error),
        EngineError::Disabled(..) | EngineError::NoDocument => failure(CommandFailure::Disabled, error),
        EngineError::BadParams { .. } => failure(CommandFailure::InvalidParams, error),
        EngineError::PasswordRequired(_) | EngineError::WrongPassword(_) | EngineError::Other(_) | EngineError::Internal(..) => error.to_string(),
    }
}

/// Refuses a top-level parameter given in another kind of value than its schema declares (a string
/// for a number, `1` for a boolean, an object for a font's name), as kition-headless's gate does,
/// for every caller: the command handlers read such a value as left out and would take the
/// default instead. Only the kind is checked here (`number`, `integer`, `boolean`, `string`
/// nodes); the handlers check ranges and words themselves.
fn refuse_wrong_kind(command: &str, schema: &Value, params: &Value) -> Result<(), String> {
    let (Some(nodes), Some(given)) = (schema.as_object(), params.as_object()) else { return Ok(()) };
    let kinds: serde_json::Map<String, Value> = nodes
        .iter()
        .filter(|(key, _)| given.get(*key).is_some_and(|value| !value.is_null()))
        .filter_map(|(key, node)| {
            let kind = node.get("type").and_then(Value::as_str).filter(|kind| matches!(*kind, "number" | "integer" | "boolean" | "string"))?;
            let mut only = json!({ "type": kind });
            if let Some(description) = node.get("description") {
                only["description"] = description.clone();
            }
            Some((key.clone(), only))
        })
        .collect();
    let errors = kition_kit::schema::param_errors(&Value::Object(kinds), given);
    if errors.is_empty() {
        return Ok(());
    }
    let said: Vec<&str> = errors.iter().map(|error| error.message.as_str()).collect();
    Err(params_failure(format!("invalid parameters for `{command}`: {}", said.join("; "))))
}

/// A command's parameters refused for a reason the engine's schema cannot state.
fn params_failure(message: impl std::fmt::Display) -> String {
    kition_kit::failure::failure(kition_kit::failure::CommandFailure::InvalidParams, message)
}

impl SlideDocument {
    /// Every engine command, in the agent's face (`agent_face`: only the commands an agent may call,
    /// in its notation, with typed ids and without `onSlide`) or the person's.
    fn catalogue(&self, agent_face: bool) -> Vec<KitCommand> {
        let mut commands = cmd::command_specs()
            .iter()
            .map(|spec| {
                let mut command = KitCommand {
                    // KitCommon's commands have hand-written schemas (KHP A6a); the others' come
                    // from their notation (`with_kit_schema`).
                    schema: described::schema(spec.id),
                    id: spec.id.to_owned(),
                    title: spec.label.trim_end_matches('…').to_owned(),
                    menu: (!spec.menu.is_empty()).then(|| spec.menu.iter().map(|part| (*part).to_owned()).collect()),
                    shortcut: spec.shortcut.map(str::to_owned),
                    // Formatting commands also take named shapes (`ids`, selected first).
                    params: Some(on_slide_param(
                        spec.id,
                        &if let Some(notation) = agent::notation(spec.id).filter(|_| agent_face) {
                            notation.to_owned()
                        } else if kition_slide_engine::takes_named_selection(spec.id) && !spec.params.contains("ids") {
                            match spec.params.strip_prefix('{').map(str::trim_start) {
                                Some(rest) if rest.starts_with('}') => format!("{{ids?: [shape id]{rest}"),
                                Some(rest) => format!("{{ids?: [shape id], {rest}"),
                                None => spec.params.to_owned(),
                            }
                        } else {
                            spec.params.to_owned()
                        },
                    )),
                    mutates: changes_document(spec),
                    enabled: (spec.enabled)(&self.session).is_ok(),
                    description: described::describe(spec.id).into(),
                    output_schema: described::output(spec.id),
                    reads: acts::reads(spec.id),
                    ..Default::default()
                }
                .with_kit_schema();
                if agent_face {
                    agent::without_on_slide(&mut command);
                }
                if let Some(schema) = command.schema.as_mut() {
                    described::type_keys(&command.id, schema);
                }
                command.targets = acts::targets(&command.id, command.schema.as_ref());
                command.places = acts::places(&command.id);
                command.position_independent = acts::position_independent(&command.id);
                acts::mark_objects(&mut command);
                if agent_face {
                    agent::typed_ids(&mut command);
                }
                command
            })
            .collect::<Vec<_>>();
        kition_kit::files::declare(&mut commands, files::FILES);
        if agent_face {
            // A command neither offered to agents, shared nor declared the person's is not listed.
            commands.retain(|command| agent::allowed(&command.id) || agent::editor_only().iter().any(|(id, _)| *id == command.id));
            agent::offer(&mut commands);
        }
        commands
    }

    /// Guard references use the journal's canonical tool ids, including list-order anchors.
    /// The KDM state's UUID is still used internally to look up layout-owned shape/body objects.
    fn name_layout_premises(&self, under: &mut kition_kit::Under) {
        let Some(state) = self.session.active() else { return };
        let Some(session) = state.kdm() else { return };
        let names: HashMap<_, _> = state
            .doc
            .masters
            .iter()
            .flat_map(|master| &master.layouts)
            .filter_map(|layout| Some((session.model().ids().layouts.object(layout.id)?.as_str(), format!("layout:{}", layout.identity))))
            .collect();
        // A Shape type can have a tool-id definition while layout shapes have no key.
        // SDK rereads omit their private Shape edits. Hold the same consumed fields on the
        // named layout too, where the public journal records them, including stored identity.
        fn paths(
            ids: &kdm_model::Ids,
            owner: &kition_kit::kdm::ObjectId,
            shapes: &[kition_slide_model::Shape],
            base: &str,
            holder: &str,
            mapped: &mut HashMap<String, (String, String, String)>,
            depth: usize,
        ) {
            if depth > 64 {
                return;
            }
            for (at, shape) in shapes.iter().enumerate() {
                let path = format!("{base}.{at}");
                let Some(object) = ids.shape(owner, shape.id) else { continue };
                let identity = format!("{path}.identity");
                mapped.insert(object.to_string(), (holder.into(), path.clone(), identity.clone()));
                if let Some(body) = ids.body(&kdm_model::BodyOwner::Shape(object.clone())) {
                    mapped.insert(body.body.to_string(), (holder.into(), format!("{path}.text"), identity));
                }
                if !shape.children().is_empty() {
                    paths(ids, owner, shape.children(), &format!("{path}.children"), holder, mapped, depth + 1);
                }
            }
        }
        let mut mapped = HashMap::new();
        for master in &state.doc.masters {
            for layout in &master.layouts {
                if let Some(owner) = session.model().ids().layouts.object(layout.id) {
                    paths(session.model().ids(), owner, &layout.shapes, "shapes", &format!("layout:{}", layout.identity), &mut mapped, 0);
                }
            }
        }
        let mut extra: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        for premise in &under.premises {
            if let Some((holder, prefix, identity)) = premise.id.as_str().and_then(|id| mapped.get(id)) {
                let held = extra.entry(holder.clone()).or_default();
                held.insert(identity.clone());
                match &premise.fields {
                    Some(fields) => held.extend(fields.iter().map(|field| format!("{prefix}.{field}"))),
                    None => {
                        held.insert(prefix.clone());
                    }
                }
            }
        }
        let name = |value: &mut Value| {
            if let Some(id) = value.as_str().and_then(|id| names.get(id)) {
                *value = json!(id);
            }
        };
        for value in &mut under.objects {
            name(value);
        }
        for premise in &mut under.premises {
            name(&mut premise.id);
        }
        for window in &mut under.within {
            name(&mut window.parent);
        }
        for order in &mut under.orders {
            name(&mut order.parent);
            for object in &mut order.objects {
                name(object);
            }
        }
        for content in &mut under.content {
            name(&mut content.id);
        }
        for (id, fields) in extra {
            if let Some(premise) = under.premises.iter_mut().find(|premise| premise.id == id) {
                if let Some(held) = &mut premise.fields {
                    held.extend(fields);
                    held.sort();
                    held.dedup();
                }
            } else {
                under.premises.push(kition_kit::Premise::on(id).fields(fields).positions(Vec::<String>::new()));
            }
        }
    }

    /// Refuses a key the command's schema does not name instead of running without it, and names
    /// the parameter it resembles (platform rule E7a). The schemas are the ones the catalogue
    /// offers agents, read once, since a command's parameters do not change with the deck.
    fn refuse_unknown(&self, command: &str, params: &Value) -> Result<(), String> {
        static SCHEMAS: std::sync::OnceLock<std::collections::HashMap<String, Value>> = std::sync::OnceLock::new();
        let schemas = SCHEMAS.get_or_init(|| self.commands().into_iter().filter_map(|command| Some((command.id, command.schema?))).collect());
        match schemas.get(command) {
            Some(schema) => {
                agent::refuse_place(command, schema, params)?;
                kition_kit::schema::refuse_unknown(command, schema, params)?;
                refuse_wrong_kind(command, schema, params)
            }
            None => Ok(()),
        }
    }

    /// A document of `session`, which reaches no file by path when a host owns every file of
    /// this process ([`served_by_host`]): it reads the pictures and media a command names by
    /// path through the host ([`lent_file`]).
    fn from_session(mut session: Session) -> Self {
        session.set_host_files_only(served_by_host());
        session.set_host_reader(Some(lent_file));
        Self {
            session,
            content_revision: RefCell::default(),
            own_format: "kslide",
            unheld: RefCell::default(),
            unheld_threads: RefCell::default(),
            stills: RefCell::default(),
            premise_plan: false,
            batch_media: RefCell::new(Weak::new()),
            named_slide: None,
            gesture_slide: None,
            zoom: 1.0,
            cache: RefCell::new(HashMap::new()),
            cache_with: std::cell::Cell::new((0, 0)),
            scaled: RefCell::new(None),
            drawn_at: Cell::new(1.0),
            frame: Cell::new(0),
            reported: RefCell::new("select".into()),
            requests: RefCell::new(Vec::new()),
            single: false,
            pasteboard: PASTEBOARD,
            pointer_at: None,
            drawn: RefCell::new(HashMap::new()),
            looked_through: RefCell::default(),
            stamps: Cell::new(0),
            picture_before: None,
            revision_before: 0,
            gesture_area: None,
            gesture_whole: false,
            whole_next: Cell::new(false),
            footprints: damage::Footprints::default(),
        }
    }

    /// The document as the one of the file `name`: what its own save writes.
    fn of_file(mut self, name: &str) -> Self {
        self.own_format = Self::format_of(Some(name));
        self
    }

    /// The format a file named `name` holds: `kslide` (the engine's id for its native format, which
    /// `.kslide` files hold) unless its extension says otherwise.
    fn format_of(name: Option<&str>) -> &'static str {
        let extension =
            name.and_then(|name| std::path::Path::new(name).extension()).map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        match extension.as_deref() {
            Some("pptx") => "pptx",
            Some("potx") => "potx",
            _ => "kslide",
        }
    }

    /// The slides as a file named `name`, in that name's format, for a copy beside the document's
    /// own file. Unlike that one ([`KitDocument::save`]) it is refused while it would lack
    /// pictures, sound or video whose bytes are not here.
    pub fn copy_as(&self, name: &str) -> Result<Vec<u8>, String> {
        if self.premise_plan {
            return Err("a premise planning copy cannot be saved".into());
        }
        let (state, format) = (self.state()?, Self::format_of(Some(name)));
        cmd::file::keeps_password(state, format).map_err(engine_error)?;
        let bytes = self.session.copy_bytes(format).map_err(engine_error)?;
        cmd::file::locked(state, format, bytes).map_err(engine_error)
    }

    /// Threads on deleted slides at the time the document's own file was written.
    pub fn unheld_threads(&self) -> Vec<String> {
        self.unheld_threads.borrow().clone()
    }

    /// Which copy of the slides' content the engine holds: another number after every change of
    /// them, whoever made it, and the same after what leaves them as they are (a selection).
    pub fn content_revision(&self) -> u64 {
        // The weak reference distinguishes successive copy-on-write decks even across undo.
        let deck = self.session.active().map(|st| Arc::downgrade(&st.doc)).unwrap_or_default();
        let mut content = self.content_revision.borrow_mut();
        if !content.0.ptr_eq(&deck) {
            *content = (deck, content.1 + 1);
        }
        content.1
    }

    /// Lets the person only comment (a commenter of a shared slide, the Kit UI protocol's
    /// `document.comments`): `me` is their principal id, the author of what they write. Commands
    /// that edit the slides, the engine tools' keys and typed text, and saving are refused; the
    /// pointer selects shapes and words and changes nothing else; the `comment.*` commands run,
    /// and the KDM state takes only comment changes. Empty `me`: no principal known.
    pub fn set_comment_only(&mut self, me: &str) {
        self.session.set_comment_only(Some(me.to_owned()));
    }

    /// Who the person is (the Kit UI protocol's `document.comments`: `me` their principal id,
    /// `name` their display name): the author of the comments they write, whatever a command
    /// names. Empty `me`: no one known.
    pub fn set_identity(&mut self, me: &str, name: &str) {
        self.session.set_identity(Some((me.to_owned(), name.to_owned())));
    }

    fn refuse_comment_only(&self, what: &str) -> Result<(), String> {
        if self.session.comment_only().is_some() {
            return Err(format!("the engine tools' {what} is not allowed: this person may only comment (read-only)"));
        }
        Ok(())
    }

    /// Paints the canvas around the slides in `#rrggbb`, so it matches the editor's own canvas.
    pub fn set_backdrop(&mut self, color: &str) -> Result<(), String> {
        let hex = color.trim().trim_start_matches('#');
        let channel = |at: usize| hex.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok());
        match (hex.len(), channel(0), channel(2), channel(4)) {
            (6, Some(r), Some(g), Some(b)) => {
                self.pasteboard = [r, g, b, 255];
                self.cache.borrow_mut().clear();
                Ok(())
            }
            _ => Err(format!("{color} is not a #rrggbb color")),
        }
    }

    /// Shows only the current slide (`true`, an editor's normal view) or all the slides stacked.
    pub fn set_single(&mut self, single: bool) {
        self.single = single;
    }

    /// The person's grid and guides settings, kept by the editor on this
    /// machine and never in the file: `{snapToGrid?, gridSpacing? (pt, 1 to 200), smartGuides?}`.
    /// What is not given stays as it was. Answers the settings now in force.
    pub fn set_snapping(&mut self, settings: &str) -> Result<serde_json::Value, String> {
        let given: serde_json::Value = serde_json::from_str(settings).map_err(|error| format!("snapping settings: {error}"))?;
        let prefs = &mut self.session.prefs;
        if let Some(on) = given.get("snapToGrid").and_then(serde_json::Value::as_bool) {
            prefs.snap_to_grid = on;
        }
        if let Some(step) = given.get("gridSpacing").and_then(serde_json::Value::as_f64) {
            if !(step.is_finite() && (MIN_GRID_PT..=MAX_GRID_PT).contains(&step)) {
                return Err(format!("gridSpacing {step} is not between {MIN_GRID_PT} and {MAX_GRID_PT} pt"));
            }
            prefs.grid_spacing = step;
        }
        if let Some(on) = given.get("smartGuides").and_then(serde_json::Value::as_bool) {
            prefs.smart_guides = on;
        }
        Ok(serde_json::json!({"snapToGrid": prefs.snap_to_grid, "gridSpacing": prefs.grid_spacing, "smartGuides": prefs.smart_guides}))
    }

    /// Lock drawing mode: with `on`, shape tool `id` stays chosen after
    /// each shape until Escape or another tool; off, it goes back to Select after one. Chooses the
    /// tool when it is not the one chosen. Only shape tools lock: answers whether it is locked.
    pub fn set_tool_lock(&mut self, id: &str, on: bool) -> Result<bool, String> {
        let kind = tool_kind(id).ok_or_else(|| format!("no tool {id}"))?;
        if !matches!(kind, ToolKind::Shape { .. }) {
            return Ok(false);
        }
        if self.tool() != id {
            self.session.set_tool(kind);
        }
        self.session.tool.sticky = on;
        Ok(on)
    }

    /// A theme preview rendered from a copy; it never edits the open slides.
    pub fn render_theme(&self, name: &str, index: usize, width: u32) -> Result<Vec<u8>, String> {
        let mut pres = self.pres().ok_or("no slides are open")?.clone();
        let theme = kition_slide_model::theme::builtin_themes().into_iter().find(|theme| theme.name == name).ok_or("unknown theme")?;
        if index >= pres.slides.len() {
            return Err("no such slide".into());
        }
        if let Some(master) = pres.masters.first_mut() {
            let master = std::sync::Arc::make_mut(master);
            master.color_map = kition_slide_model::theme::builtin_color_map(&theme.name);
            master.theme = theme;
        }
        let width = width.clamp(1, MAX_RENDER_SIDE);
        let scale = f64::from(width) / pres.slide_size.width.max(1.0);
        let height = ((pres.slide_size.height * scale).round() as u32).clamp(1, MAX_RENDER_SIDE);
        Ok(kition_slide_render::render_slide(&pres, index, &RenderOpts { scale, size: Some((width, height)), ..Default::default() }).to_straight())
    }

    /// Straight RGBA8, `width` pixels wide, of the slide `slide.new {layout}` would add after the
    /// current one, as the editor shows it: its placeholders with their prompts and outlines. Drawn
    /// from a copy; it never edits the open slides.
    pub fn render_new_slide(&self, layout: &str, width: u32) -> Result<Vec<u8>, String> {
        let state = self.state()?;
        let (pres, index) =
            cmd::slide::with_new_slide(&state.doc, layout, state.selection.slide).ok_or_else(|| format!("there is no layout {layout}"))?;
        let width = width.clamp(1, MAX_RENDER_SIDE);
        let scale = f64::from(width) / pres.slide_size.width.max(1.0);
        let height = ((pres.slide_size.height * scale).round() as u32).clamp(1, MAX_RENDER_SIDE);
        let opts = RenderOpts { scale, edit: true, size: Some((width, height)), ..RenderOpts::default() };
        Ok(kition_slide_render::render_slide(&pres, index, &opts).to_straight())
    }

    /// Media stored in the selected shape, for the embedded editor's own player.
    pub fn media_data(&self, id: u32) -> Result<Vec<u8>, String> {
        let state = self.state()?;
        let shape = state.shape(kition_slide_model::ShapeId(id)).ok_or("no such shape")?;
        let kition_slide_model::ShapeKind::Media(clip) = &shape.kind else { return Err("not a media shape".into()) };
        state.doc.media(clip.media).map(|item| item.data.to_vec()).ok_or_else(|| "media data is missing".into())
    }

    /// Straight RGBA8 of slide `index` at `width` pixels wide (its height keeps the slide's
    /// proportions), for thumbnails, the slide show and the notes page; drawn directly at that
    /// scale, so text stays sharp. As the slide shows: an empty placeholder's prompt and dashed
    /// outline are the editor's marks on the canvas, not part of the slide.
    pub fn render_slide(&self, index: usize, width: u32) -> Result<Vec<u8>, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        if index >= pres.slides.len() {
            return Err(format!("there is no slide {}", index + 1));
        }
        let (w, h) = self.slide_size();
        let width = width.clamp(1, MAX_RENDER_SIDE);
        let scale = f64::from(width) / w.max(1.0);
        let height = ((h * scale).round() as u32).clamp(1, MAX_RENDER_SIDE);
        let image =
            kition_slide_render::render_slide(pres, index, &RenderOpts { scale, edit: false, size: Some((width, height)), ..RenderOpts::default() });
        let mut out = self.pasteboard.repeat(width as usize * height as usize);
        over(&mut out, &image.pixels);
        straight(&mut out);
        Ok(out)
    }

    /// Decodes the pictures of slide `index` at the size the canvas was last drawn at (up to 1:1,
    /// where the canvas is a reduction of the slide's own drawing, that drawing is made and kept), so
    /// that going there does not wait for them: a large photo takes the engine a quarter of a
    /// second. Answers how many it decoded: none in a presentation without a large picture, whose
    /// slides are drawn at once anyway.
    pub fn prepare_slide(&self, index: usize) -> u32 {
        const LARGE: usize = 1 << 20;
        let Some(pres) = self.pres().filter(|pres| index < pres.slides.len()) else { return 0 };
        if !pres.media.iter().any(|item| item.data.len() > LARGE && item.content_type.starts_with("image/")) {
            return 0;
        }
        let before = kition_slide_render::decoded();
        let ((width, height), scale) = (self.slide_size(), self.drawn_at.get());
        if scale <= 1.0 {
            self.slide_image(index);
        } else if width * scale * height * scale <= SCALED_PIXELS as f64 {
            let side = |length: f64| (length * scale).round() as u32;
            let opts = RenderOpts { scale, edit: false, size: Some((side(width), side(height))), ..RenderOpts::default() };
            kition_slide_render::render_slide(pres, index, &opts);
        }
        kition_slide_render::decoded().wrapping_sub(before)
    }

    /// What a show goes through and how: `{slides, loop, kind, useTimings, withoutAnimation,
    /// withoutNarration, showMediaControls, customShow, customShows, range}`, with the slides'
    /// indices in the order they show ([`SlideFile::show_order`]) and the range `{first, last}` by
    /// numbers, from 1.
    pub fn show_plan(&self) -> Result<Value, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        let show = &pres.show;
        Ok(json!({
            "slides": pres.show_order(),
            "loop": show.loop_until_esc,
            "kind": show.show_type,
            "useTimings": show.use_timings,
            "withoutAnimation": show.without_animation,
            "withoutNarration": show.without_narration,
            "showMediaControls": show.show_media_controls,
            "customShow": show.custom_show.as_ref().filter(|name| pres.custom_shows.iter().any(|c| c.name == **name)),
            "customShows": pres.custom_shows.iter().map(|c| &c.name).collect::<Vec<_>>(),
            "range": show.range.map(|(first, last)| json!({ "first": first, "last": last })),
        }))
    }

    /// The bytes of the media `id`: the sound a transition or an animation plays, or a clip's.
    pub fn sound_data(&self, id: u32) -> Result<Vec<u8>, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        pres.media(kition_slide_model::MediaId(id)).map(|item| item.data.to_vec()).ok_or_else(|| "the sound is missing".into())
    }

    /// The animation steps of slide `index` as the slide show plays them
    /// (`kition_slide_render::Playback`): `{size: [width, height], steps: [{trigger, length}],
    /// triggers: [{id, frame: [x, y, width, height]}], cues: [{step, at, sound | play | pause | stop}],
    /// clips, transition: {kind, option, duration, parts, advanceOnClick, advanceAfter, sound}, gap}`, with
    /// `length`, `at`, `duration` and `gap` in milliseconds and the size and frames in slide points. Step 0
    /// plays as the slide comes up; then one step per click; then the steps a click on a trigger
    /// shape plays. A cue is a sound (its media id) or a clip (its shape's id) that a step starts,
    /// pauses or stops; `clips` are the slide's audio and video (`kition_slide_engine::motion::clips`).
    /// On a slide that goes on by itself each step on a click waits for `gap` after the step before it,
    /// as in a film of it (`kition_slide_render::Playback::gap_ms`); `null`: it waits for the click.
    /// With `only`, the steps are a preview of those animations (places in the slide's list): all of
    /// them in step 0. `transition` is the one the slide comes in with, `random` picked anew by
    /// `seed`; `parts` says that it moves the slides' contents over their backdrops
    /// ([`render_slide_part`](Self::render_slide_part)).
    pub fn slide_playback(&self, index: usize, seed: u32, only: Option<&[usize]>) -> Result<Value, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        if index >= pres.slides.len() {
            return Err(format!("there is no slide {}", index + 1));
        }
        let playback = played(pres, index, only);
        let steps: Vec<Value> =
            playback.steps().iter().map(|s| json!({ "trigger": s.trigger.map(|t| t.0), "length": s.length_ms, "loops": s.loops })).collect();
        let triggers: Vec<Value> = playback.triggers().iter().map(|(id, frame)| json!({ "id": id.0, "frame": frame })).collect();
        let cues: Vec<Value> = playback
            .cues()
            .iter()
            .map(|cue| {
                let (what, id) = match cue.kind {
                    kition_slide_render::CueKind::Sound(id) => ("sound", id.0),
                    kition_slide_render::CueKind::Play(id) => ("play", id.0),
                    kition_slide_render::CueKind::Pause(id) => ("pause", id.0),
                    kition_slide_render::CueKind::Stop(id) => ("stop", id.0),
                };
                json!({ "step": cue.step, "at": cue.at_ms, what: id })
            })
            .collect();
        let (width, height) = self.slide_size();
        let own = pres.slides[index].transition.clone().unwrap_or_default();
        let (kind, option) = kition_slide_render::picked_transition(&own.kind, &own.option, u64::from(seed));
        let transition = json!({
            "kind": kind,
            "option": option,
            "duration": own.duration_ms,
            "parts": kition_slide_render::transition_moves_parts(kind, option),
            "advanceOnClick": own.advance_on_click,
            "advanceAfter": own.advance_after_ms,
            "sound": own.sound.map(|id| id.0),
        });
        let clips = kition_slide_engine::motion::clips(pres, index);
        let gap = own.advance_after_ms.map(|after| playback.gap_ms(after));
        Ok(
            json!({ "size": [width, height], "steps": steps, "triggers": triggers, "cues": cues, "clips": clips, "transition": transition, "gap": gap }),
        )
    }

    /// Slide `index`'s transition, animations and what can trigger them, for the editor's tabs and
    /// animation pane ([`kition_slide_engine::motion::of`]). Each animation also has its `id`, which
    /// stays the same while its place in the list changes.
    pub fn slide_motion(&mut self, index: usize) -> Result<Value, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        let mut motion = kition_slide_engine::motion::of(pres, index).ok_or_else(|| format!("there is no slide {}", index + 1))?;
        let ids = self.session.animation_ids(index).map_err(engine_error)?;
        if let Some(animations) = motion["animations"].as_array_mut() {
            for (animation, id) in animations.iter_mut().zip(ids) {
                animation["id"] = json!(id);
            }
        }
        Ok(motion)
    }

    /// The ids of the slides on which something moves: a transition into them, or animations.
    pub fn moving_slides(&self) -> Vec<u32> {
        let slides = self.pres().map(|pres| pres.slides.as_slice()).unwrap_or_default();
        slides.iter().filter(|slide| kition_slide_engine::motion::moves(slide)).map(|slide| slide.id.0).collect()
    }

    /// Straight RGBA8 of slide `index` at `width` pixels wide as the slide show shows it with the
    /// steps `done` played and step `playing` (if any) `time` milliseconds in: [`render_slide`]
    /// with the shapes not yet in hidden and those playing part of the way through their effects.
    /// With `only`, the steps are [`slide_playback`](Self::slide_playback)'s preview of those
    /// animations; of none of them, the slide is as it stands.
    pub fn render_slide_played(
        &self,
        index: usize,
        width: u32,
        done: &[usize],
        playing: Option<(usize, f64)>,
        only: Option<&[usize]>,
    ) -> Result<Vec<u8>, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        if index >= pres.slides.len() {
            return Err(format!("there is no slide {}", index + 1));
        }
        let playback = played(pres, index, only);
        let moment = kition_slide_render::Moment { done, playing: playing.filter(|(_, t)| t.is_finite()) };
        // The editor's preview shows a clip at rest too; the show's player shows it while it plays.
        let states = match only {
            Some([_, ..]) => playback.states(&moment),
            _ => kition_slide_engine::motion::shown(&pres.slides[index], &playback, &moment),
        };
        let state = |id: kition_slide_model::ShapeId| states.get(&id).cloned().unwrap_or_default();
        Ok(self.on_backdrop(&kition_slide_render::render_slide(pres, index, &RenderOpts { state: Some(&state), ..self.show_opts(width) })))
    }

    /// Straight RGBA8 of half of slide `index` at `width` pixels wide with the steps `done` played
    /// (`None`: without its animations):
    /// its backdrop (the background with the master's and layout's graphics), or its `content` (its
    /// own shapes) on nothing. A transition that moves the contents draws both.
    pub fn render_slide_part(&self, index: usize, width: u32, done: Option<&[usize]>, content: bool) -> Result<Vec<u8>, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        if index >= pres.slides.len() {
            return Err(format!("there is no slide {}", index + 1));
        }
        let states = states_after(pres, index, done);
        let state = |id: kition_slide_model::ShapeId| states.get(&id).cloned().unwrap_or_default();
        let part = if content { kition_slide_render::SlidePart::Content } else { kition_slide_render::SlidePart::Backdrop };
        let image = kition_slide_render::render_slide_part(pres, index, part, &RenderOpts { state: Some(&state), ..self.show_opts(width) });
        Ok(image.to_straight())
    }

    /// Straight RGBA8 at `width` pixels wide of the frame `t` (0..1) of the way through transition
    /// `kind` with `option` from slide `from` (`None`: black) to slide `to`, each with its steps
    /// played (an empty list: its animations have not begun; `None`: without them). For Morph, whose shapes the engine
    /// moves, and where the machine's graphics cannot draw
    /// [`transition_mesh`](kition_slide_render::transition_mesh). The pictures the frames of one
    /// transition share are drawn once.
    pub fn render_transition(
        &self,
        (from, left): (Option<usize>, Option<&[usize]>),
        (to, done): (usize, Option<&[usize]>),
        width: u32,
        (kind, option): (&str, &str),
        t: f64,
    ) -> Result<Vec<u8>, String> {
        use kition_slide_render::{TransitionStills, render_morph, render_slide};
        let deck = &self.session.active().ok_or("no slides are open")?.doc;
        let pres: &SlideFile = deck;
        if let Some(missing) = [Some(to), from].into_iter().flatten().find(|i| *i >= pres.slides.len()) {
            return Err(format!("there is no slide {}", missing + 1));
        }
        let was = from.map(|from| states_after(pres, from, left)).unwrap_or_default();
        let was = |id: kition_slide_model::ShapeId| was.get(&id).cloned().unwrap_or_default();
        let will = states_after(pres, to, done);
        let will = |id: kition_slide_model::ShapeId| will.get(&id).cloned().unwrap_or_default();
        let opts = self.show_opts(width);
        let (going, coming) = (RenderOpts { state: Some(&was), ..opts.clone() }, RenderOpts { state: Some(&will), ..opts.clone() });
        if kind == "morph"
            && let Some(from) = from
            && t < 1.0
        {
            return Ok(self.on_backdrop(&render_morph(pres, (from, &was), (to, &will), t, &opts)));
        }
        let parts = kition_slide_render::transition_moves_parts(kind, option);
        let key =
            StillsOf { deck: Arc::downgrade(deck), from, left: left.map(<[usize]>::to_vec), to, done: done.map(<[usize]>::to_vec), width, parts };
        let mut kept = self.stills.borrow_mut();
        if kept.as_ref().is_none_or(|(of, _)| *of != key) {
            let old = from.map(|from| render_slide(pres, from, &going));
            *kept = Some((key, TransitionStills::new(pres, (from, old, &going), (to, render_slide(pres, to, &coming), &coming), kind, option)));
        }
        let Some((_, stills)) = kept.as_ref() else { return Err("the transition was not drawn".into()) };
        let frame = stills.frame(kind, option, t);
        if t >= 1.0 {
            *kept = None;
        }
        Ok(self.on_backdrop(&frame))
    }

    /// How the slide show draws a slide `width` pixels wide.
    fn show_opts(&self, width: u32) -> RenderOpts<'static> {
        let (w, h) = self.slide_size();
        let width = width.clamp(1, MAX_RENDER_SIDE);
        let scale = f64::from(width) / w.max(1.0);
        let height = ((h * scale).round() as u32).clamp(1, MAX_RENDER_SIDE);
        RenderOpts { scale, edit: false, size: Some((width, height)), ..RenderOpts::default() }
    }

    /// Straight RGBA8 of a picture over the canvas's color, which shows where a slide is see-through.
    fn on_backdrop(&self, image: &kition_slide_render::Image) -> Vec<u8> {
        let mut out = self.pasteboard.repeat(image.width as usize * image.height as usize);
        over(&mut out, &image.pixels);
        straight(&mut out);
        out
    }

    /// Each slide's id and a stamp of what its thumbnail shows, in deck order (`[id, stamp, id,
    /// stamp, …]`): the stamp changes when the slide's picture may have (the slide, its layout,
    /// master or theme, its number, the slide size, the footers, the fonts changed), and only then, so the
    /// slide panel draws again only the thumbnails that changed.
    pub fn slide_stamps(&self) -> Vec<u32> {
        let Some(pres) = self.pres() else {
            self.drawn.borrow_mut().clear();
            return Vec::new();
        };
        let size = (pres.slide_size.width.to_bits(), pres.slide_size.height.to_bits());
        let with = drawn_with();
        let mut drawn = self.drawn.borrow_mut();
        drawn.retain(|id, _| pres.slides.iter().any(|slide| slide.id == *id));
        let mut out = Vec::with_capacity(pres.slides.len() * 2);
        for (index, slide) in pres.slides.iter().enumerate() {
            let number = pres.slide_number(index);
            let same = drawn.get(&slide.id).is_some_and(|was| {
                Arc::ptr_eq(&was.slide, slide)
                    && was.number == number
                    && was.size == size
                    && was.with == with
                    && was.masters.len() == pres.masters.len()
                    && was.masters.iter().zip(&pres.masters).all(|(a, b)| Arc::ptr_eq(a, b))
                    && was.footer == pres.header_footer
            });
            if !same {
                let stamp = self.stamps.get().wrapping_add(1);
                self.stamps.set(stamp);
                drawn.insert(
                    slide.id,
                    Drawn { slide: Arc::clone(slide), masters: pres.masters.clone(), number, size, footer: pres.header_footer.clone(), with, stamp },
                );
            }
            out.push(slide.id.0);
            out.push(drawn.get(&slide.id).map_or(0, |was| was.stamp));
        }
        out
    }

    /// Straight RGBA8 of slide `index` drawn as a slide show shows it, at exactly `width` x
    /// `height` pixels (scaled from the slide's width), for measuring against reference renders:
    /// no placeholder prompts or outlines, no editor marks, hidden shapes hidden, and date fields
    /// showing `date` (`None`: the clock).
    pub fn render_slide_clean(
        &self,
        index: usize,
        width: u32,
        height: u32,
        date: Option<kition_slide_text::datetime::DateTime>,
    ) -> Result<Vec<u8>, String> {
        let pres = self.pres().ok_or("no slides are open")?;
        if index >= pres.slides.len() {
            return Err(format!("there is no slide {}", index + 1));
        }
        let (width, height) = (width.clamp(1, MAX_RENDER_SIDE), height.clamp(1, MAX_RENDER_SIDE));
        let scale = f64::from(width) / self.slide_size().0.max(1.0);
        let opts = RenderOpts { scale, edit: false, size: Some((width, height)), now: date, ..RenderOpts::default() };
        Ok(kition_slide_render::render_slide(pres, index, &opts).to_straight())
    }

    /// The slides on the canvas: the current one, or all of them.
    fn shown(&self) -> Vec<usize> {
        if self.single { vec![self.current_slide()] } else { (0..self.slide_count()).collect() }
    }

    fn state(&self) -> Result<&DocState, String> {
        self.session.doc().map_err(engine_error)
    }

    fn pres(&self) -> Option<&SlideFile> {
        self.session.active().map(|state| &*state.doc)
    }

    /// The slide file as the canvas draws it: with what an input method is composing typed in at
    /// the caret, else the document.
    fn drawn(&self) -> Option<&SlideFile> {
        match self.session.preedit() {
            Some(preedit) => Some(&*preedit.shown),
            None => self.pres(),
        }
    }

    /// Notes what the canvas shows before a tool event, for [`KitTools::take_damage`].
    fn before_event(&mut self) {
        self.picture_before = self.picture();
        self.revision_before = KitDocument::revision(self);
    }

    /// What the canvas shows now ([`damage::Picture`]).
    fn picture(&self) -> Option<damage::Picture> {
        let st = self.session.active()?;
        let doc = match self.session.preedit() {
            Some(preedit) => preedit.shown.clone(),
            None => st.doc.clone(),
        };
        let slide = self.current_slide();
        Some(damage::Picture { doc, slide, editing: self.editing_on(slide), target: st.selection.target, single: self.single, margin: MARGIN })
    }

    fn addressed_shapes(&self, command: &str, params: &Value) -> Vec<(u32, u32)> {
        let Some(deck) = self.pres() else { return Vec::new() };
        let mut local = params.clone();
        let implied = self.session.take_tool_ids(&mut local).ok().flatten();
        let index = |key: &str| params.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
        // comment.add names its shapes in `anchor.ids`, on the slide `anchor.page`.
        let anchor = (command == "comment.add").then(|| comment_anchor(deck, params));
        let implied = match &anchor {
            Some((_, ids)) => self.session.take_tool_ids(&mut json!({ "ids": ids })).ok().flatten(),
            None => implied,
        };
        let on = anchor
            .as_ref()
            .and_then(|(page, _)| *page)
            .or(implied)
            .or_else(|| index(ON_SLIDE).and_then(|n| n.checked_sub(1)))
            .unwrap_or_else(|| self.current_slide());
        let params = &match anchor {
            Some((_, ids)) => json!({ "ids": ids }),
            None => params.clone(),
        };
        let mut addresses = Vec::new();
        for key in ["id", "ids", "from", "to", "trigger"] {
            let shape = (!command.starts_with("slide.") && matches!(key, "id" | "ids"))
                || (matches!(command, "shape.connect" | "drawing.connect") && matches!(key, "from" | "to"))
                || (command == "drawing.reconnect" && key == "to")
                || (command == "animation.timing" && key == "trigger");
            if !shape {
                continue;
            }
            let Some(value) = params.get(key) else { continue };
            for value in value.as_array().map(Vec::as_slice).unwrap_or_else(|| std::slice::from_ref(value)) {
                if let Some(kition_slide_engine::ToolId::Shape(slide, number)) = value.as_str().and_then(kition_slide_engine::ToolId::parse) {
                    addresses.push((slide.0, number.0));
                } else if let Some(number) = value.as_u64().or_else(|| value.as_str()?.parse().ok()).and_then(|n| u32::try_from(n).ok())
                    && let Some(slide) = deck.slides.get(on)
                {
                    addresses.push((slide.id.0, number));
                }
            }
        }
        addresses
    }

    /// A body register reached through an unnamed layout/master shape is journalled on the
    /// body itself. Hold that exact register as well as its owning path. These are the same
    /// consumed fields; no paragraph content or unrelated placeholder is added.
    fn inherited_body_premises(&self, found: &mut kition_kit::Under) {
        let Some(session) = self.session.kdm() else { return };
        let ids = session.model().ids();
        let additions: Vec<_> = found
            .premises
            .iter()
            .filter_map(|premise| {
                let owner = kition_kit::kdm::ObjectId::from_string(premise.id.as_str()?.to_owned());
                let body = ids.body(&kdm_model::BodyOwner::Shape(owner))?;
                let fields: Vec<_> = premise
                    .fields
                    .as_ref()?
                    .iter()
                    .filter_map(|field| {
                        field.strip_prefix("text.props").filter(|rest| rest.is_empty() || rest.starts_with('.')).map(|rest| format!("props{rest}"))
                    })
                    .collect();
                (!fields.is_empty()).then(|| (json!(body.body.as_str()), fields))
            })
            .collect();
        for (id, fields) in additions {
            if let Some(existing) = found.premises.iter_mut().find(|premise| premise.id == id) {
                if let Some(held) = &mut existing.fields {
                    for field in fields {
                        if !held.contains(&field) {
                            held.push(field);
                        }
                    }
                }
            } else {
                found.premises.push(kition_kit::Premise::on(id).fields(fields).positions(Vec::<String>::new()));
            }
        }
    }

    fn slide_size(&self) -> (f64, f64) {
        self.pres().map_or((960.0, 540.0), |pres| (pres.slide_size.width, pres.slide_size.height))
    }

    /// Runs `command` (through `run`, which is the engine's `execute` or `execute_as`) as the call
    /// names it. `onSlide` (counted from 1, as diagnostics name slides) is the slide the command's
    /// `ids` are on: it is current for this command only and is taken off before the engine sees
    /// the parameters. A command given what it acts on (`ids`, `id`, `onSlide`) leaves the current
    /// slide and the selection as they were, whatever it selected on the way, so no call depends
    /// on or leaves behind where the editor was; only the commands whose work is moving the editor
    /// ([`acts::moves_the_editor`]: `edit.select`, `slide.go`, `text.edit`, …) keep their effect.
    /// An agent's call (`agent`) answers the shapes it names by their ids ([`agent::show`]).
    pub(crate) fn run_named(
        &mut self,
        command: &str,
        params: Value,
        agent: bool,
        mut run: impl FnMut(&mut Session, &Value) -> kition_slide_engine::Result<Value>,
    ) -> Result<Value, String> {
        // Reading is harmless: `drawing.describe` answers shapes of several slides in one call,
        // one call per slide inside it. The commands that change shapes act on one slide's.
        if command == "drawing.describe"
            && let Some(groups) = self.ids_by_slide(&params)
        {
            let mut parts = Vec::with_capacity(groups.len());
            let mut order = Vec::with_capacity(groups.len());
            for (places, ids) in groups {
                let mut one = params.clone();
                one["ids"] = Value::Array(ids);
                parts.push(self.run_named_one(command, one, agent, &mut run)?);
                order.push(places);
            }
            return Ok(kition_slide_engine::cmd::drawing::merge_described(parts, &order));
        }
        self.run_named_one(command, params, agent, &mut run)
    }

    /// The ids a call names (`ids`), grouped by the slide each names (a shape's tool id names its
    /// slide; a number or another id is of the slide being edited), each group with the ids'
    /// places in `ids`, in the order the slides are first named; `None` when they are on one slide
    /// or the call names its slide (`onSlide`), so the call runs as it is.
    fn ids_by_slide(&self, params: &Value) -> Option<Vec<(Vec<usize>, Vec<Value>)>> {
        if params.get(ON_SLIDE).is_some() || self.session.active().is_none() {
            return None;
        }
        let ids = params.get("ids")?.as_array().filter(|ids| ids.len() > 1)?;
        let mut groups: Vec<(Option<usize>, Vec<usize>, Vec<Value>)> = Vec::new();
        for (place, id) in ids.iter().enumerate() {
            // An id the call cannot take is refused by the call itself, with its reason.
            let slide = self.session.take_tool_ids(&mut serde_json::json!({ "ids": [id] })).ok()?;
            match groups.iter_mut().find(|(on, _, _)| *on == slide) {
                Some((_, places, named)) => {
                    places.push(place);
                    named.push(id.clone());
                }
                None => groups.push((slide, vec![place], vec![id.clone()])),
            }
        }
        (groups.len() > 1).then(|| groups.into_iter().map(|(_, places, named)| (places, named)).collect())
    }

    fn run_named_one(
        &mut self,
        command: &str,
        mut params: Value,
        agent: bool,
        run: &mut dyn FnMut(&mut Session, &Value) -> kition_slide_engine::Result<Value>,
    ) -> Result<Value, String> {
        let number = match params.as_object_mut().and_then(|object| object.remove(ON_SLIDE)) {
            None => None,
            Some(slide) => {
                let count = self.slide_count();
                Some(
                    slide
                        .as_u64()
                        .filter(|n| usize::try_from(*n).is_ok_and(|n| (1..=count).contains(&n)))
                        .ok_or_else(|| params_failure(format!("{command}: `{ON_SLIDE}` is a slide number from 1 to {count}, not {slide}")))?,
                )
            }
        };
        let explicit_slide = number.is_some();
        // Tool ids (`shape:<slideId>/<n>`, `slide:<id>`) become numbers; a shape's names its slide.
        let implied = if self.session.active().is_some() {
            self.session.take_tool_ids(&mut params).map_err(|e| params_failure(format!("{command}: {e}")))?
        } else {
            None
        };
        let number = match (number, implied) {
            (Some(number), Some(index)) if usize::try_from(number).ok() != index.checked_add(1) => {
                return Err(params_failure(format!(
                    "{command}: the shapes' tool ids are on slide {} (counted from 1), and `{ON_SLIDE}` names slide {number}: a tool id names its slide, so leave `{ON_SLIDE}` out",
                    index + 1
                )));
            }
            (None, Some(index)) => Some(u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1)),
            (number, _) => number,
        };
        let named = number.is_some() || ["ids", "id"].iter().any(|key| params.get(*key).is_some_and(|value| !value.is_null()));
        let kept = if named && !acts::moves_the_editor(command) { self.session.editor_state() } else { None };
        let current = self
            .session
            .active()
            .filter(|state| matches!(state.selection.target, Target::Slides))
            .and_then(|state| state.selection.slide.checked_add(1));
        if let Some(number) = number.filter(|number| explicit_slide || usize::try_from(*number).ok() != current) {
            self.session.set_call_context(Some(CallSlide::Number(number)), &[]).map_err(command_failure)?;
        }
        let result = run(&mut self.session, &params).map_err(command_failure);
        // Before the editor is put back: the numbers an answer holds are of the slide it acted on.
        let result = if agent { result.map(|answer| agent::show(&self.session, command, &params, answer)) } else { result };
        if let Some(kept) = kept {
            // Fails only when the command closed the slide file, which leaves nothing to put back.
            let _ = self.session.restore_editor_state(&kept);
        }
        self.refresh_batch_media()?;
        result
    }

    fn refresh_batch_media(&self) -> Result<(), String> {
        if let Some(media) = self.batch_media.borrow().upgrade() {
            *media.lock().map_err(|error| format!("batch media store unavailable: {error}"))? = self.current_batch_media();
        }
        Ok(())
    }

    fn current_batch_media(&self) -> BatchMedia {
        let mut media = BatchMedia { blobs: self.blob_sizes(), ..Default::default() };
        if let Some(session) = self.session.active().and_then(|state| state.kdm()) {
            let kdm_state = session.kdm_state();
            media.existing = kdm_model::stored_objects(kdm_state);
            for id in kdm_state.objects_of_type("Media") {
                if kdm_state.get(&id, "blob").is_ok_and(|asset| asset.is_null())
                    && let Ok(props) = kdm_state.get(&id, "props")
                    && props.get("link").and_then(Value::as_str).is_none_or(str::is_empty)
                {
                    media.missing.insert(id, props);
                }
            }
        }
        media
    }

    fn blob_sizes(&self) -> BTreeMap<String, u64> {
        let Some(state) = self.session.active() else { return BTreeMap::new() };
        match state.kdm() {
            Some(session) => session.blobs().0.iter().map(|(hash, bytes)| (hash.clone(), bytes.len() as u64)).collect(),
            None => state
                .doc
                .media
                .iter()
                .filter(|media| !media.data.is_empty())
                .map(|media| (kdm_model::asset::hash_of(&media.data), media.data.len() as u64))
                .collect(),
        }
    }

    fn slide_count(&self) -> usize {
        self.pres().map_or(0, |pres| pres.slides.len())
    }

    fn area(&self, index: usize) -> SlideArea {
        let (w, h) = self.slide_size();
        let row = if self.single { 0.0 } else { index as f64 };
        SlideArea { x: MARGIN, y: MARGIN + row * (h + GAP), w, h }
    }

    /// The slide nearest canvas height `y`.
    fn slide_at(&self, y: f64) -> usize {
        if self.single {
            return self.current_slide();
        }
        let (_, h) = self.slide_size();
        let index = ((y - MARGIN + GAP / 2.0) / (h + GAP)).floor().max(0.0) as usize;
        index.min(self.slide_count().saturating_sub(1))
    }

    /// The shape whose text is edited, when slide `index` is the one being edited: its empty
    /// paragraphs show their bullets.
    fn editing_on(&self, index: usize) -> Option<kition_slide_model::ShapeId> {
        let st = self.session.active()?;
        let t = st.selection.text.as_ref().filter(|t| !t.notes && t.cell.is_none())?;
        (st.selection.slide == index).then_some(t.shape)
    }

    fn current_slide(&self) -> usize {
        self.session.active().map_or(0, |state| state.selection.slide)
    }

    fn current_slide_id(&self) -> Option<kition_slide_model::SlideId> {
        self.pres().and_then(|deck| deck.slides.get(self.current_slide())).map(|slide| slide.id)
    }

    /// Whether the current slide is the one the call under way named or made.
    pub(crate) fn on_named_slide(&self) -> bool {
        self.named_slide.is_some() && self.named_slide == self.current_slide_id()
    }

    /// Premultiplied RGBA of the canvas area at (`x`, `y`) at `scale` pixels per point, from the
    /// whole canvas kept at that scale when it can be ([`Scaled`]), else drawn ([`Self::draw_area`]).
    fn compose(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Vec<u8> {
        self.kept_area(x, y, scale, width, height).unwrap_or_else(|| {
            // While a pointer gesture runs, its areas are drafts (pictures resampled bilinearly):
            // its end draws them again from the whole slide (`whole_next`).
            if self.session.tool.dragging() && scale != 1.0 {
                kition_slide_render::drafted(|| self.draw_area(x, y, scale, width, height))
            } else {
                self.draw_area(x, y, scale, width, height)
            }
        })
    }

    /// The area from [`Scaled`]: when the editor shows one slide of the slides, the area lies on
    /// the canvas's pixel grid at `scale`, and the whole canvas is kept at it or the area is a good
    /// part of it (the whole canvas is then drawn and kept). `None`: draw the area itself.
    fn kept_area(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Option<Vec<u8>> {
        let st = self.session.active()?;
        if !self.single || st.selection.target != Target::Slides || !(scale.is_finite() && scale > 0.0) {
            return None;
        }
        let (px, py) = (x * scale, y * scale);
        let (ix, iy) = (px.round(), py.round());
        if (px - ix).abs() > 1e-6 || (py - iy).abs() > 1e-6 {
            return None;
        }
        let whole_w = (f64::from(self.width()) * scale).ceil();
        let whole_h = (f64::from(self.height()) * scale).ceil();
        if !(whole_w >= 1.0 && whole_h >= 1.0)
            || whole_w * whole_h > SCALED_PIXELS as f64
            || whole_w > f64::from(MAX_RENDER_SIDE)
            || whole_h > f64::from(MAX_RENDER_SIDE)
        {
            return None;
        }
        let (whole_w, whole_h) = (whole_w as u32, whole_h as u32);
        let doc = match self.session.preedit() {
            Some(preedit) => preedit.shown.clone(),
            None => st.doc.clone(),
        };
        let slide = self.current_slide();
        let editing = self.editing_on(slide).map(|id| id.0);
        let with = drawn_with();
        let fits = |kept: &Scaled| {
            Arc::ptr_eq(&kept.doc, &doc)
                && kept.slide == slide
                && kept.editing == editing
                && kept.pasteboard == self.pasteboard
                && kept.scale == scale.to_bits()
                && kept.with == with
                && kept.width == whole_w
                && kept.height == whole_h
        };
        let afresh = self.whole_next.replace(false);
        if afresh || !self.scaled.borrow().as_ref().is_some_and(fits) {
            if !afresh && (f64::from(width) * f64::from(height)) < SCALED_SHARE * f64::from(whole_w) * f64::from(whole_h) {
                return None;
            }
            let pixels = self.draw_area(0.0, 0.0, scale, whole_w, whole_h);
            *self.scaled.borrow_mut() = Some(Scaled {
                doc,
                slide,
                editing,
                pasteboard: self.pasteboard,
                scale: scale.to_bits(),
                with,
                width: whole_w,
                height: whole_h,
                pixels,
            });
        }
        let kept = self.scaled.borrow();
        let kept = kept.as_ref()?;
        let mut out = self.pasteboard.repeat(width as usize * height as usize);
        let (ox, oy) = (ix as i64, iy as i64);
        let (kw, kh) = (i64::from(kept.width), i64::from(kept.height));
        let (x0, x1) = (ox.max(0), (ox + i64::from(width)).min(kw));
        if x0 < x1 {
            for row in oy.max(0)..(oy + i64::from(height)).min(kh) {
                let from = usize::try_from((row * kw + x0) * 4).ok()?;
                let to = usize::try_from(((row - oy) * i64::from(width) + (x0 - ox)) * 4).ok()?;
                let len = usize::try_from((x1 - x0) * 4).ok()?;
                if let (Some(source), Some(target)) = (kept.pixels.get(from..from + len), out.get_mut(to..to + len)) {
                    target.copy_from_slice(source);
                }
            }
        }
        Some(out)
    }

    /// Premultiplied RGBA of the canvas area at (`x`, `y`) at `scale` pixels per point: each slide
    /// it touches drawn into place on the pasteboard.
    fn draw_area(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Vec<u8> {
        let mut out = self.pasteboard.repeat(width as usize * height as usize);
        let Some(pres) = self.drawn() else { return out };
        let (x1, y1) = (x + f64::from(width) / scale, y + f64::from(height) / scale);
        for index in self.shown() {
            let area = self.area(index);
            if area.y > y1 || area.y + area.h < y || area.x > x1 || area.x + area.w < x {
                continue;
            }
            let opts = RenderOpts {
                scale,
                edit: true,
                editing: self.editing_on(index),
                offset: ((area.x - x) * scale, (area.y - y) * scale),
                size: Some((width, height)),
                ..RenderOpts::default()
            };
            let target = self.session.active().map(|st| st.selection.target).unwrap_or_default();
            let image = match target {
                Target::Slides => kition_slide_render::render_slide(pres, index, &opts),
                Target::Master { master } => kition_slide_render::render_layout(pres, master, None, &opts),
                Target::Layout { master, layout } => kition_slide_render::render_layout(pres, master, Some(layout), &opts),
            };
            over(&mut out, &image.pixels);
        }
        out
    }

    /// A slide at 1:1, from the cache when the slide, its layout and master, its number, the fonts and
    /// the day are unchanged.
    fn slide_image(&self, index: usize) -> Option<std::cell::Ref<'_, Image>> {
        let pres = self.drawn()?;
        let slide = pres.slides.get(index)?;
        let masters = pres.masters.iter().fold(0usize, |hash, master| hash.rotate_left(5) ^ (std::sync::Arc::as_ptr(master) as usize));
        let editing = self.editing_on(index);
        let with = drawn_with();
        if self.cache_with.replace(with) != with {
            self.cache.borrow_mut().clear();
        }
        let key = (std::sync::Arc::as_ptr(slide) as usize, masters, pres.slides.len(), editing.map(|id| id.0));
        let frame = self.frame.get();
        let fresh = self.cache.borrow_mut().get_mut(&index).filter(|cached| cached.key == key).map(|cached| cached.used = frame).is_some();
        if !fresh {
            let image = kition_slide_render::render_slide(pres, index, &RenderOpts { scale: 1.0, edit: true, editing, ..RenderOpts::default() });
            let mut cache = self.cache.borrow_mut();
            cache.insert(index, Cached { key, image, used: frame });
            evict(&mut cache, frame, CACHE_BYTES);
        }
        std::cell::Ref::filter_map(self.cache.borrow(), |cache| cache.get(&index).map(|cached| &cached.image)).ok()
    }

    /// Straight-alpha 1:1 pixels of the integer area (`x0`, `y0`) `w` × `h`, from the cached slides.
    fn full(&self, x0: i32, y0: i32, w: u32, h: u32) -> Vec<u8> {
        if self.session.active().is_some_and(|st| st.selection.target != Target::Slides) {
            let mut out = self.compose(f64::from(x0), f64::from(y0), 1.0, w, h);
            straight(&mut out);
            return out;
        }
        let mut out = self.pasteboard.repeat(w as usize * h as usize);
        self.frame.set(self.frame.get() + 1);
        for index in self.shown() {
            let area = self.area(index);
            let (sx, sy) = (area.x.round() as i32, area.y.round() as i32);
            // Only the slides the area shows are drawn (and kept): a slide's 1:1 image is at most
            // its size rounded up.
            let (aw, ah) = (area.w.ceil() as i32 + 1, area.h.ceil() as i32 + 1);
            if sx >= x0 + w as i32 || sy >= y0 + h as i32 || sx + aw <= x0 || sy + ah <= y0 {
                continue;
            }
            let Some(image) = self.slide_image(index) else { continue };
            let (iw, ih) = (image.width as i32, image.height as i32);
            let (ox0, oy0) = (sx.max(x0), sy.max(y0));
            let (ox1, oy1) = ((sx + iw).min(x0 + w as i32), (sy + ih).min(y0 + h as i32));
            if ox0 >= ox1 || oy0 >= oy1 {
                continue;
            }
            for row in oy0..oy1 {
                let from = (((row - sy) * iw + (ox0 - sx)) * 4) as usize;
                let to = (((row - y0) * w as i32 + (ox0 - x0)) * 4) as usize;
                let len = ((ox1 - ox0) * 4) as usize;
                if let (Some(source), Some(target)) = (image.pixels.get(from..from + len), out.get_mut(to..to + len)) {
                    over(target, source);
                }
            }
        }
        straight(&mut out);
        out
    }

    /// Takes the engine's requests to the host: dialogs and messages.
    fn take_requests(&mut self) {
        for request in self.session.ui_requests.drain(..) {
            let request = match request {
                UiRequest::Dialog { id, params } => ToolRequest::Dialog { name: id, params },
                UiRequest::Message { text } => ToolRequest::Status { text },
                _ => continue,
            };
            self.requests.borrow_mut().push(request);
        }
    }

    fn mods(mods: ToolMods) -> Mods {
        Mods { shift: mods.shift, alt: mods.alt, cmd: mods.command || mods.control }
    }

    /// A gesture's modifiers: only Cmd is Cmd (it anchors at the
    /// centre). The frame reports Ctrl as both `command` and `control`; Ctrl on its own changes no
    /// gesture (a Ctrl+press is the Mac's right-click).
    fn pointer_mods(mods: ToolMods) -> Mods {
        Mods { shift: mods.shift, alt: mods.alt, cmd: mods.command && !mods.control }
    }

    /// Canvas points of a point on the current slide.
    fn to_canvas(&self, p: Point) -> (f64, f64) {
        let area = self.area(self.current_slide());
        (area.x + p.x, area.y + p.y)
    }

    fn quad(&self, xfrm: &Xfrm, corners: [(f64, f64); 4]) -> String {
        let a = xfrm.affine();
        let mut d = String::new();
        for (index, (px, py)) in corners.iter().enumerate() {
            let (x, y) = self.to_canvas(a * Point::new(*px, *py));
            d.push_str(&format!("{}{x:.2},{y:.2} ", if index == 0 { "M" } else { "L" }));
        }
        d.push('Z');
        d
    }

    fn path_of(&self, points: &[Point]) -> String {
        let mut d = String::new();
        for (index, point) in points.iter().enumerate() {
            let (x, y) = self.to_canvas(*point);
            d.push_str(&format!("{}{x:.2},{y:.2} ", if index == 0 { "M" } else { "L" }));
        }
        d
    }

    /// The selection, text editing, and tool previews the editor draws over the slide: the
    /// selection frames and handles, the caret, selected text and composition, the guides, and the
    /// preview of the tool in use.
    fn overlays(&self, preedit: Option<&kition_slide_engine::ime::Preedit>) -> Vec<ToolOverlay> {
        let mut out = Vec::new();
        let Some(st) = self.session.active() else { return out };
        let editing = st.selection.text.clone();
        let anchor = |(x, y): (f64, f64), color: [u8; 4], size: f32| ToolOverlay::Anchor { x, y, color, filled: true, size };
        // A group whose member is selected keeps a thin frame around it.
        let mut framed: Vec<kition_slide_model::ShapeId> = vec![];
        for id in &st.selection.shapes {
            let Some(group) = cmd::groups_holding(st.shapes(), *id).last().and_then(|g| st.shape(*g)) else { continue };
            if framed.contains(&group.id) {
                continue;
            }
            framed.push(group.id);
            let x = slide_xfrm_of(&st.doc, &st.selection, group);
            out.push(ToolOverlay::Path {
                d: self.quad(&x, [(0.0, 0.0), (x.width, 0.0), (x.width, x.height), (0.0, x.height)]),
                color: GROUP_FRAME,
                width: 1.0,
                dashed: true,
            });
        }
        for id in &st.selection.shapes {
            let Some(sh) = st.shape(*id) else { continue };
            // On the slide: a group member's frame carried out of its group.
            let x = slide_xfrm_of(&st.doc, &st.selection, sh);
            let a = x.affine();
            let handle = if sh.locked { LOCKED_HANDLE } else { HANDLE };
            if sh.is_line() {
                for end in [Point::new(0.0, 0.0), Point::new(x.width, x.height)] {
                    out.push(anchor(self.to_canvas(a * end), handle, 9.0));
                }
                continue;
            }
            let editing_this = editing.as_ref().is_some_and(|e| e.shape == *id && !e.notes);
            out.push(ToolOverlay::Path {
                d: self.quad(&x, [(0.0, 0.0), (x.width, 0.0), (x.width, x.height), (0.0, x.height)]),
                color: ACCENT,
                width: 1.0,
                dashed: editing_this,
            });
            if st.selection.shapes.len() == 1 || !editing_this {
                // Where the engine's hit test finds them, at this zoom (one source for both).
                let (handles, rotate) = handles(&x, 1.0 / self.zoom);
                if sh.locked {
                    // A locked object's handles are grey and nothing else is offered.
                    for at in handles {
                        out.push(anchor(self.to_canvas(at), LOCKED_HANDLE, 9.0));
                    }
                    continue;
                }
                if !editing_this {
                    let (tx, ty) = self.to_canvas(handles[1]);
                    let (rx, ry) = self.to_canvas(rotate);
                    out.push(ToolOverlay::Line { ax: tx, ay: ty, bx: rx, by: ry, color: ACCENT, dashed: false });
                    out.push(ToolOverlay::Anchor { x: rx, y: ry, color: ACCENT, filled: false, size: 11.0 });
                }
                for handle in handles {
                    out.push(anchor(self.to_canvas(handle), HANDLE, 9.0));
                }
                let own = xfrm_of(&st.doc, &st.selection, sh);
                let space = shape_affine(st, sh);
                for adjust in &kition_slide_render::shape_geometry(sh, own.width, own.height).handles {
                    out.push(anchor(self.to_canvas(space * adjust.pos), ADJUST, 9.0));
                }
            }
        }
        // Cell ranges are editor overlays, never part of exported slide pixels.
        if let Some((id, a, b)) = st.selection.cells
            && let Some(sh) = st.shape(id)
            && let kition_slide_model::ShapeKind::Table(table) = &sh.kind
        {
            let m = xfrm_of(&st.doc, &st.selection, sh).affine();
            for (r, c, rect) in kition_slide_render::table_cell_rects(table, &kition_slide_engine::tools::table_rows(st, table)) {
                let Some(cell) = table.cell(r, c) else { continue };
                if r <= a.0.max(b.0)
                    && r.saturating_add(cell.row_span.max(1) as usize) > a.0.min(b.0)
                    && c <= a.1.max(b.1)
                    && c.saturating_add(cell.grid_span.max(1) as usize) > a.1.min(b.1)
                {
                    let quad = [(rect.x0, rect.y0), (rect.x1, rect.y0), (rect.x1, rect.y1), (rect.x0, rect.y1)].map(|(x, y)| {
                        let (x, y) = self.to_canvas(m * Point::new(x, y));
                        [x, y]
                    });
                    out.push(ToolOverlay::Highlight { quad, color: TEXT_SELECTION });
                }
            }
        }
        // The caret and the text selection; what an input method composes, underlined.
        if let Some(ts) = &editing
            && let Some((layout, m)) = self.text_space(st, ts)
        {
            let (s0, s1) = ts.ordered();
            for r in layout.selection_rects(kition_slide_text::Pos { para: s0.0, ch: s0.1 }, kition_slide_text::Pos { para: s1.0, ch: s1.1 }) {
                let quad = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|(px, py)| {
                    let (cx, cy) = self.to_canvas(m * Point::new(px, py));
                    [cx, cy]
                });
                out.push(ToolOverlay::Highlight { quad, color: TEXT_SELECTION });
            }
            if !ts.is_range()
                && let Some((cx, top, bottom)) = layout.caret(kition_slide_text::Pos { para: ts.caret.0, ch: ts.caret.1 })
            {
                let (ax, ay) = self.to_canvas(m * Point::new(cx, top));
                let (bx, by) = self.to_canvas(m * Point::new(cx, bottom));
                out.push(ToolOverlay::Line { ax, ay, bx, by, color: CARET, dashed: false });
            }
            if let Some(p) = preedit {
                let (a, b) = (kition_slide_text::Pos { para: p.start.0, ch: p.start.1 }, kition_slide_text::Pos { para: p.end.0, ch: p.end.1 });
                for r in layout.selection_rects(a, b) {
                    let (ax, ay) = self.to_canvas(m * Point::new(r.x0, r.y1));
                    let (bx, by) = self.to_canvas(m * Point::new(r.x1, r.y1));
                    out.push(ToolOverlay::Line { ax, ay, bx, by, color: PREEDIT_UNDERLINE, dashed: false });
                }
            }
        }
        let tool = &self.session.tool;
        for guide in &tool.guides {
            let (a, b) = if guide.vertical {
                (Point::new(guide.pos, guide.from), Point::new(guide.pos, guide.to))
            } else {
                (Point::new(guide.from, guide.pos), Point::new(guide.to, guide.pos))
            };
            let ((ax, ay), (bx, by)) = (self.to_canvas(a), self.to_canvas(b));
            out.push(ToolOverlay::Line { ax, ay, bx, by, color: GUIDE, dashed: true });
        }
        if let Some(m) = tool.marquee {
            let ((x0, y0), (x1, y1)) = (self.to_canvas(Point::new(m.x0, m.y0)), self.to_canvas(Point::new(m.x1, m.y1)));
            out.push(ToolOverlay::Marquee { x0, y0, x1, y1 });
        }
        if let Some(preview) = tool.preview {
            let line_like = matches!(&tool.kind, ToolKind::Shape { preset } if kition_slide_geom::preset::is_line_like(preset));
            if line_like {
                let a = preview.affine();
                let ((ax, ay), (bx, by)) = (self.to_canvas(a * Point::new(0.0, 0.0)), self.to_canvas(a * Point::new(preview.width, preview.height)));
                out.push(ToolOverlay::Line { ax, ay, bx, by, color: ACCENT, dashed: false });
            } else {
                let d = self.quad(&preview, [(0.0, 0.0), (preview.width, 0.0), (preview.width, preview.height), (0.0, preview.height)]);
                out.push(ToolOverlay::Path { d, color: ACCENT, width: 1.5, dashed: true });
            }
        }
        if tool.path_preview.len() > 1 {
            out.push(ToolOverlay::Path { d: self.path_of(&tool.path_preview), color: ACCENT, width: 1.5, dashed: false });
            if tool.path_closing
                && let Some(start) = tool.path_preview.first()
            {
                out.push(anchor(self.to_canvas(*start), ACCENT, 10.0));
            }
        }
        for site in &tool.sites {
            out.push(anchor(self.to_canvas(*site), HANDLE, 7.0));
        }
        if let Some(glue) = tool.glue {
            out.push(anchor(self.to_canvas(glue), ACCENT, 10.0));
        }
        if tool.ink_preview.len() > 1 {
            let points: Vec<Point> = tool.ink_preview.iter().map(|(x, y, _)| Point::new(*x, *y)).collect();
            let (color, width) = match &tool.kind {
                ToolKind::Ink { color, width, mode } => {
                    ([color.r, color.g, color.b, if mode == "highlighter" { 115 } else { 255 }], (*width * self.zoom).max(1.0) as f32)
                }
                _ => (ACCENT, 1.5),
            };
            out.push(ToolOverlay::Path { d: self.path_of(&points), color, width, dashed: false });
        }
        out
    }

    /// The layout of the text `ts` edits and the transform from its text space to the slide.
    fn text_space(&self, st: &DocState, ts: &kition_slide_engine::TextSel) -> Option<(kition_slide_text::TextLayout, kition_slide_geom::Affine)> {
        if ts.notes {
            return None;
        }
        let sh = st.shape(ts.shape)?;
        let layout = cmd::text::layout_for(st, ts)?;
        let x = xfrm_of(&st.doc, &st.selection, sh);
        let rect = ts
            .cell
            .and_then(|cell| cmd::table::cell_rect(st, ts.shape, cell))
            .unwrap_or_else(|| kition_slide_render::shape_geometry(sh, x.width, x.height).text_rect);
        let m = kition_slide_render::text_transform(shape_affine(st, sh), rect, layout.rotation);
        Some((layout, m))
    }

    /// Where the editor puts its text field, so an input method's candidate window opens there:
    /// the line of the caret of the text being edited, from its top to
    /// its bottom in canvas points `[x0, y0, x1, y1]`; while composing, the start of the
    /// composition (the candidate window lines up with it). `None` while no text on the slide is
    /// edited.
    pub fn text_caret(&mut self) -> Option<[f64; 4]> {
        let shown = self.session.show_preedit();
        let line = self.caret_line(shown.as_ref().map(|shown| shown.preedit.start));
        if let Some(shown) = shown {
            self.session.unshow_preedit(shown);
        }
        line
    }

    /// The caret line of the text being edited at `at` (else at its caret), in canvas points.
    fn caret_line(&self, at: Option<(usize, usize)>) -> Option<[f64; 4]> {
        let st = self.session.active()?;
        let ts = st.selection.text.as_ref()?;
        let (layout, m) = self.text_space(st, ts)?;
        let at = at.unwrap_or(ts.caret);
        let (cx, top, bottom) = layout.caret(kition_slide_text::Pos { para: at.0, ch: at.1 })?;
        let (ax, ay) = self.to_canvas(m * Point::new(cx, top));
        let (bx, by) = self.to_canvas(m * Point::new(cx, bottom));
        [ax, ay, bx, by].iter().all(|v| v.is_finite()).then_some([ax, ay, bx, by])
    }

    /// What an input method composes in the text being edited (`text`, its cursor `cursor`
    /// characters in): shown at the caret, underlined, without changing the slides; empty text ends
    /// it. Answers whether a composition shows.
    pub fn set_preedit(&mut self, text: &str, cursor: usize) -> Result<bool, String> {
        self.refuse_comment_only("text")?;
        self.session.set_preedit(text, cursor).map_err(engine_error)
    }

    /// A press at canvas height `y` on another slide makes it the current one, as clicking its
    /// thumbnail does; answers the slide pressed.
    fn press_slide(&mut self, y: f64) -> Result<usize, String> {
        let target = self.slide_at(y);
        if target != self.current_slide() {
            self.session
                .execute("slide.go", &json!({ "index": target }))
                .or_else(|_| {
                    self.session
                        .select(|_, selection| {
                            selection.slide = target;
                            selection.shapes.clear();
                            selection.text = None;
                        })
                        .map(|()| Value::Null)
                })
                .map_err(engine_error)?;
        }
        Ok(target)
    }

    /// A context menu: a right-click at canvas point (`x`, `y`)
    /// chooses what it is for in the engine ([`kition_slide_engine::Session::context_target`]: the
    /// object pressed becomes the selection, the text being edited keeps its caret); with no point
    /// (Shift+F10) the selection stays as it is. Answers that target and `at`, the canvas point the
    /// menu opens at: the point pressed, else the caret's foot while text is edited, else the
    /// middle of the selected objects, else of the slide. A person who may only comment, or a
    /// gesture under way, changes nothing.
    pub fn context_menu(&mut self, point: Option<(f64, f64)>, zoom: f64) -> Result<Value, String> {
        self.zoom = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
        let point = point.filter(|(x, y)| x.is_finite() && y.is_finite());
        if let Some((x, y)) = point
            && self.session.comment_only().is_none()
            && self.gesture_slide.is_none()
            && !self.session.tool.dragging()
        {
            let slide = self.press_slide(y)?;
            let area = self.area(slide);
            let ev = PointerEvent { kind: PointerKind::Context, x: x - area.x, y: y - area.y, mods: Mods::default(), tol: HIT_PX / self.zoom };
            self.pointer_at = Some(Point::new(ev.x, ev.y));
            self.session.pointer(ev).map_err(engine_error)?;
        }
        let mut target = self.session.context_target();
        let at = point.or_else(|| self.caret_line(None).map(|[x0, _, _, y1]| (x0, y1)).or_else(|| self.selection_middle()));
        let (x, y) = at.unwrap_or_else(|| {
            let area = self.area(self.current_slide());
            (area.x + area.w / 2.0, area.y + area.h / 2.0)
        });
        if let Some(object) = target.as_object_mut() {
            object.insert("at".to_owned(), json!([x, y]));
        }
        Ok(target)
    }

    /// The middle of the selected objects' bounds on the current slide, in canvas points.
    fn selection_middle(&self) -> Option<(f64, f64)> {
        let [x0, y0, x1, y1] = self.selection_bounds()?;
        Some(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
    }

    /// The floating toolbar the selection has, as JSON: `text`
    /// while characters of the text being edited on a slide are selected (not only a caret), with
    /// `box` the bounds of their highlight; else `objects` while two or more objects are selected,
    /// with `box` their bounds and `ids` the objects; both boxes in canvas points `[x0, y0, x1,
    /// y1]`. `None` otherwise: a single object has no bar beside it, and neither have a caret, the
    /// notes or a gesture under way.
    pub fn floating_bar(&self) -> Option<Value> {
        if self.session.tool.dragging() {
            return None;
        }
        let st = self.session.active()?;
        if let Some(ts) = st.selection.text.as_ref() {
            if !ts.is_range() {
                return None;
            }
            let (layout, m) = self.text_space(st, ts)?;
            let (s0, s1) = ts.ordered();
            let mut bounds: Option<[f64; 4]> = None;
            for r in layout.selection_rects(kition_slide_text::Pos { para: s0.0, ch: s0.1 }, kition_slide_text::Pos { para: s1.0, ch: s1.1 }) {
                for (px, py) in [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)] {
                    bounds = grow(bounds, self.to_canvas(m * Point::new(px, py)));
                }
            }
            return bounds.map(|b| json!({ "kind": "text", "box": b }));
        }
        if st.selection.shapes.len() < 2 {
            return None;
        }
        self.selection_bounds().map(|b| json!({ "kind": "objects", "box": b, "ids": st.selection.shapes }))
    }

    /// The bounds of the selected objects on the current slide, in canvas points `[x0, y0, x1, y1]`.
    fn selection_bounds(&self) -> Option<[f64; 4]> {
        let st = self.session.active()?;
        let mut bounds: Option<(f64, f64, f64, f64)> = None;
        for shape in st.selected_shapes() {
            let x = slide_xfrm_of(&st.doc, &st.selection, shape);
            let a = x.affine();
            for corner in [Point::new(0.0, 0.0), Point::new(x.width, 0.0), Point::new(0.0, x.height), Point::new(x.width, x.height)] {
                let q = a * corner;
                if !(q.x.is_finite() && q.y.is_finite()) {
                    continue;
                }
                bounds = Some(match bounds {
                    Some((x0, y0, x1, y1)) => (x0.min(q.x), y0.min(q.y), x1.max(q.x), y1.max(q.y)),
                    None => (q.x, q.y, q.x, q.y),
                });
            }
        }
        let (x0, y0, x1, y1) = bounds?;
        let (ax, ay) = self.to_canvas(Point::new(x0, y0));
        let (bx, by) = self.to_canvas(Point::new(x1, y1));
        Some([ax, ay, bx, by])
    }

    fn respond(&mut self) -> ToolResponse {
        self.take_requests();
        let mut requests: Vec<ToolRequest> = self.requests.borrow_mut().drain(..).collect();
        // The rail follows the tool: a shape tool returns to Select after one shape.
        let tool = self.tool();
        if *self.reported.borrow() != tool {
            requests.push(ToolRequest::SwitchTool { id: tool.clone() });
            *self.reported.borrow_mut() = tool;
        }
        // Drawn on the slide file as the canvas shows it while an input method composes.
        let shown = self.session.show_preedit();
        let overlays = self.overlays(shown.as_ref().map(|shown| &shown.preedit));
        if let Some(shown) = shown {
            self.session.unshow_preedit(shown);
        }
        let state = self.session.active();
        let editing = state.is_some_and(|st| st.selection.text.is_some());
        let selected = state.is_some_and(|st| !st.selection.shapes.is_empty());
        // Typing on the one selected shape that holds text goes into its text; with a
        // picture, a line, a table or a group selected the keys are the editor's (tool keys, Space
        // to pan).
        let one = state.is_some_and(|st| st.typing_target().is_some());
        ToolResponse {
            requests,
            overlays,
            cursor: cursor(self.session.pointing(self.pointer_at, HIT_PX / self.zoom)),
            // Editing keys come here while text is edited, shapes are selected (Delete, arrows,
            // Escape), a gesture or freeform is under way, or a Format Painter is loaded (Escape
            // puts it down).
            busy: editing || selected || self.session.tool.dragging() || self.session.painter.is_some() || self.session.anim_painter.is_some(),
            wants_text: editing || one,
        }
    }
}

/// The CSS cursor for what the pointer would do: the engine decides
/// from its own hit test; this only names the shape. A resize handle's arrow follows the
/// object's rotation and flips, to the nearest of the four double arrows.
/// `bounds` grown to hold point (`x`, `y`) when it is a number.
fn grow(bounds: Option<[f64; 4]>, (x, y): (f64, f64)) -> Option<[f64; 4]> {
    if !(x.is_finite() && y.is_finite()) {
        return bounds;
    }
    Some(match bounds {
        Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
        None => [x, y, x, y],
    })
}

fn cursor(pointing: Pointing) -> String {
    match pointing {
        Pointing::Default => "default",
        Pointing::Move => "move",
        Pointing::Text => "text",
        Pointing::Resize { angle } => match ((angle + 22.5) / 45.0).floor() as i64 % 4 {
            0 => "ew-resize",
            1 => "nwse-resize",
            2 => "ns-resize",
            _ => "nesw-resize",
        },
        Pointing::Rotate => ROTATE_CURSOR,
        Pointing::Adjust => "pointer",
        Pointing::LineEnd => "crosshair",
        Pointing::Divider { vertical } => {
            if vertical {
                "ew-resize"
            } else {
                "ns-resize"
            }
        }
        Pointing::Draw => "crosshair",
        Pointing::TextTool => "text",
        Pointing::Copy => "copy",
    }
    .to_owned()
}

/// The rotation handle's cursor: a circular arrow drawn here (CSS has none), centred on its hot
/// spot, with `grab` where an image cursor is not shown.
const ROTATE_CURSOR: &str = "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cg fill='none' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M18.5 12a6.5 6.5 0 1 1-2-4.7' stroke='white' stroke-width='4'/%3E%3Cpath d='M17 3.5v4.5h-4.5' stroke='white' stroke-width='4'/%3E%3Cpath d='M18.5 12a6.5 6.5 0 1 1-2-4.7' stroke='black' stroke-width='1.6'/%3E%3Cpath d='M17 3.5v4.5h-4.5' stroke='black' stroke-width='1.6'/%3E%3C/g%3E%3C/svg%3E\") 12 12, grab";

/// Slide `index`'s animations as a show plays them, or as a preview of `only` does.
fn played(pres: &SlideFile, index: usize, only: Option<&[usize]>) -> kition_slide_render::Playback {
    match only {
        Some(only) => kition_slide_render::Playback::preview(pres, index, only),
        None => kition_slide_render::Playback::new(pres, index),
    }
}

/// The states a show has slide `index`'s shapes in with the steps `done` of its animations played
/// (`None`: without them).
fn states_after(pres: &SlideFile, index: usize, done: Option<&[usize]>) -> HashMap<kition_slide_model::ShapeId, kition_slide_render::ShapeState> {
    let playback = if done.is_some() { kition_slide_render::Playback::new(pres, index) } else { kition_slide_render::Playback::default() };
    let moment = kition_slide_render::Moment { done: done.unwrap_or_default(), playing: None };
    kition_slide_engine::motion::shown(&pres.slides[index], &playback, &moment)
}

/// `out` = `src` over `out`, both premultiplied.
fn over(out: &mut [u8], src: &[u8]) {
    for (dst, src) in out.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
        let keep = 255 - u32::from(src[3]);
        if keep == 255 {
            continue;
        }
        for channel in 0..4 {
            dst[channel] = (u32::from(src[channel]) + (u32::from(dst[channel]) * keep + 127) / 255).min(255) as u8;
        }
    }
}

/// Premultiplied to straight alpha, in place.
fn straight(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a != 0 && a != 255 {
            for channel in px.iter_mut().take(3) {
                *channel = ((u32::from(*channel) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Whether a host owns every file of this process (KHP A29, section 10.6; `kition_kit::host::hosting`,
/// which kition-headless sets before it opens or creates anything). Then the machine's font
/// folders are never read either ([`kition_slide_fonts::no_system_fonts`]): what the deck is drawn
/// with and what the kit answers depend on the kit's own fonts, never on this machine's. Asked
/// before a document is read, as reading one lays its text out.
fn served_by_host() -> bool {
    let files_only = kition_kit::host::hosting().files_only;
    if files_only {
        kition_slide_fonts::no_system_fonts();
    }
    files_only
}

/// Hosted media commands and `font.embed` read through [`lent_file`]. Hosted export returns bytes for the host
/// to write. The engine rejects an explicit export path in a hosted session.
pub const SANDBOXED: &[&str] =
    &["image.insert", "image.change", "audio.insert", "video.insert", "font.embed", "animation.sound", "transition.sound", "file.export"];

/// The largest picture or media file a command reads through the host, in bytes (1 GiB).
const MAX_LENT: u64 = 1 << 30;

/// What a path outside the workspace answers, whatever its form (an absolute path, a drive, a
/// `file:` URL, a `..` climb past the workspace) and whether or not a file is there.
const NOT_LENT: &str = "this file is not available to the kit: a path outside the workspace is not available; give a path in the workspace";

/// Whether `path` is written as a place on the machine rather than in the workspace: from the
/// root of a file system (`/`, `\`), on a drive (`C:`), or as a URL (`file:`).
fn names_the_machine(path: &str) -> bool {
    let path = path.trim_start();
    let drive = path.as_bytes().get(1) == Some(&b':') && path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
    path.starts_with('/') || path.starts_with('\\') || drive || path.get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
}

/// The host's refusal of a file outside the workspace, as [`NOT_LENT`]; any other answer as it is.
fn lent_error(error: String) -> String {
    if error.contains("not available to the kit") || error.contains("outside the workspace") { NOT_LENT.to_owned() } else { error }
}

/// A picture or media file a command names by path, as the host lends it (`kition_kit::host`): a
/// file in the workspace, named from the deck's folder. An agent names it by its workspace path,
/// which the harness writes in that form (KHP A29). A path that names the machine is refused with
/// one sentence ([`NOT_LENT`]) before the host is asked, so the answer never tells whether a file
/// is there.
fn lent_file(path: &str) -> Result<Vec<u8>, String> {
    if names_the_machine(path) {
        return Err(NOT_LENT.to_owned());
    }
    let size = kition_kit::host::size(path).map_err(lent_error)?;
    if size > MAX_LENT {
        return Err(format!("{path} is larger than {} MiB, the most a picture or media file may be", MAX_LENT >> 20));
    }
    kition_kit::host::read(path).map_err(lent_error)
}

impl KitDocument for SlideDocument {
    fn batch_settler(&self) -> Option<kition_kit::BatchSettler> {
        let state = self.state().ok()?;
        let floor = state.doc.next_id;
        let media = Arc::new(Mutex::new(self.current_batch_media()));
        self.batch_media.replace(Arc::downgrade(&media));
        let planning = self.premise_plan;
        Some(Box::new(move |tx| {
            let media = media.lock().map_err(|error| format!("batch media store unavailable: {error}"))?;
            let settle = if planning { kdm_model::settle_premise_batch } else { kdm_model::settle_batch };
            settle(tx, floor, &media.blobs, &media.missing, &media.existing).map_err(|error| error.to_string())
        }))
    }

    fn fork_for_premises(&self) -> Result<Self, String> {
        self.premise_fork()
    }
    /// Opens slides (`.kslide`) or a `.pptx` file.
    fn open(name: &str, bytes: &[u8]) -> Result<Self, String> {
        Self::open_with_password(name, bytes, None).map_err(|error| error.to_string())
    }

    /// The presentation keeps the password its file opened with: its saves open only with it.
    fn open_with_password(name: &str, bytes: &[u8], password: Option<&str>) -> Result<Self, kition_kit::OpenError> {
        use kition_kit::OpenError::{PasswordIncorrect, PasswordRequired, Unreadable};
        served_by_host();
        // Kition Slide's own file: the document its content holds, same id, same objects (S2).
        if kdm_model::kslide::is_kslide(bytes) {
            let mut session = Session::new();
            session.open_kslide(name, bytes, None).map_err(|error| Unreadable(engine_error(error)))?;
            return Ok(Self::from_session(session).of_file(name));
        }
        let state = cmd::file::read_locked_document(name, None, bytes, password).map_err(|error| match error {
            kition_slide_engine::EngineError::PasswordRequired(_) => PasswordRequired,
            kition_slide_engine::EngineError::WrongPassword(_) => PasswordIncorrect,
            unreadable => Unreadable(engine_error(unreadable)),
        })?;
        let mut session = Session::new();
        session.add_document(state);
        Ok(Self::from_session(session).of_file(name))
    }

    fn file_encrypted(_name: &str, bytes: &[u8]) -> bool {
        kition_office_core::encryption::is_encrypted(bytes)
    }

    fn encrypted(&self) -> bool {
        self.session.active().is_some_and(|state| state.password.is_some())
    }

    /// A `.kslide` under a new internal id; any other file as it is (`KitTemplates 1.0` TI1).
    fn fork_file(bytes: &[u8], format: &str) -> Result<Vec<u8>, String> {
        instance::fork_file(bytes, format)
    }

    /// A new presentation from a given one (`KitTemplates 1.0` TF2): see [`instance`].
    fn instantiate_format(
        bytes: &[u8],
        format: &str,
        params: &kition_kit::template::InstantiateFormatParams,
    ) -> Result<kition_kit::template::InstantiatedFormat, kition_kit::template::TemplateError> {
        instance::instantiate_format(bytes, format, params)
    }

    /// New slides with a title slide, each `width` × `height` points; 16:9 (960 × 540) when the host
    /// names no size (0 × 0), and for the document it makes only to list the commands of
    /// ([`LISTED_SIZE`]).
    fn create(name: &str, width: u32, height: u32) -> Result<Self, String> {
        served_by_host();
        let mut session = Session::with_new();
        let state = session.doc_mut().map_err(engine_error)?;
        if ![(0, 0), LISTED_SIZE].contains(&(width, height)) {
            cmd::design::new_size(Arc::make_mut(&mut state.doc), f64::from(width), f64::from(height)).map_err(engine_error)?;
        }
        state.title = cmd::file::document_stem(name).to_owned();
        // The new deck as its file will store it: what a format writes of a blank
        // deck (a master's colour map, saved fit results, view properties) is there before the
        // first save, so the first save changes nothing an agent was told.
        let format = kition_slide_engine::cmd::file::format_for_path(name);
        if format == "kslide" {
            // Kition Slide's own file holds the KDM state's content: the new slides open as that
            // KDM state, so the first save writes what the first read gave (S2).
            let bytes = kition_slide_engine::cmd::file::save_bytes(&state.doc, format).map_err(engine_error)?;
            let mut session = Session::new();
            session.open_kslide(name, &bytes, None).map_err(engine_error)?;
            return Ok(Self::from_session(session).of_file(name));
        }
        if format == "pptx" {
            let bytes = kition_slide_engine::cmd::file::save_bytes(&state.doc, format).map_err(engine_error)?;
            state.doc = kition_slide_engine::cmd::file::open_slide_file(name, &bytes).map_err(engine_error)?.into();
        }
        state.saved_doc = state.doc.clone();
        Ok(Self::from_session(session).of_file(name))
    }

    fn width(&self) -> u32 {
        (self.slide_size().0 + 2.0 * MARGIN).round() as u32
    }

    fn height(&self) -> u32 {
        let (_, h) = self.slide_size();
        let slides = if self.single { 1.0 } else { self.slide_count().max(1) as f64 };
        (2.0 * MARGIN + slides * h + (slides - 1.0) * GAP).round() as u32
    }

    /// The deck, not the canvas: `width` and `height` add the margins and stack every slide.
    fn summary(&self) -> String {
        let (w, h) = self.slide_size();
        let slides = self.slide_count();
        format!("{slides} slide{}, {} × {} pt", if slides == 1 { "" } else { "s" }, w.round(), h.round())
    }

    fn revision(&self) -> u64 {
        self.session.active().map_or(0, |state| state.revision)
    }

    /// Never for a person who may only comment: their comments travel through the KDM state, and
    /// the file is not theirs to save.
    fn dirty(&self) -> bool {
        self.session.comment_only().is_none() && self.session.active().is_some_and(DocState::is_dirty)
    }

    /// Vectors: drawn at the zoom at 1:1 and above, so text and shapes stay sharp; below, the
    /// exact reduction of 1:1.
    fn render(&self, x: f64, y: f64, scale: f64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let (width, height) = (width.clamp(1, MAX_RENDER_SIDE), height.clamp(1, MAX_RENDER_SIDE));
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        self.drawn_at.set(scale);
        if scale < 1.0 {
            let (x0, y0) = (x.floor() as i32, y.floor() as i32);
            let span_x = ((f64::from(width) / scale).ceil() as i32).max(1);
            let span_y = ((f64::from(height) / scale).ceil() as i32).max(1);
            return self.render_area(x0, y0, x0.saturating_add(span_x), y0.saturating_add(span_y), width, height);
        }
        if scale == 1.0 && x.fract() == 0.0 && y.fract() == 0.0 {
            return Ok(self.full(x as i32, y as i32, width, height));
        }
        let mut out = self.compose(x, y, scale, width, height);
        straight(&mut out);
        Ok(out)
    }

    fn render_area(&self, x0: i32, y0: i32, x1: i32, y1: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let w = u32::try_from(x1.saturating_sub(x0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE);
        let h = u32::try_from(y1.saturating_sub(y0).max(1)).unwrap_or(1).min(MAX_RENDER_SIDE);
        let full = self.full(x0, y0, w, h);
        Ok(raster::render_area(Frame { rgba: &full, width: w, height: h }, 0, 0, w as i32, h as i32, width, height))
    }

    fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        if agent::agents_only() {
            agent::check_table(command, &params)?;
        }
        self.refuse_unknown(command, &params)?;
        // A process that serves agents only answers as an agent reads it, also the reads Kition's
        // tools make themselves (the part `slide_inspect {target: {id}}` lists).
        let result = self.run_named(command, params, agent::agents_only(), |session, params| session.execute(command, params));
        self.take_requests();
        result
    }

    fn undo_step(&self) -> Option<u64> {
        Some(self.session.undo_step())
    }

    /// The step's selection goes with it, as with an undo's.
    fn take_back_step(&mut self, step: u64) -> Result<bool, String> {
        self.session.take_back_step(step).map_err(engine_error)
    }

    /// The font families the presentation's text is drawn with (engine contract E9b): what its
    /// host is asked to lend.
    fn font_families(&self) -> Vec<kition_kit::fonts::FontUse> {
        self.pres().map(lent_fonts::families).unwrap_or_default()
    }

    /// The font files the host lent, ahead of the faces Kition Slide ships under the same names
    /// (engine contract E9b).
    fn add_fonts(files: Vec<kition_kit::fonts::FontFile>) -> usize {
        let added = kition_slide_fonts::FontDb::global().add_lent_fonts(files.into_iter().map(|file| (file.bytes, file.indices)).collect());
        if added > 0 {
            FONTS_ADDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            package_fonts::faces_changed();
        }
        added
    }

    /// The fonts a command needs while it runs: those its host can lend, and those of the kit's own
    /// files that have not come (engine contract E9b, E9c).
    fn command_fonts(&self, command: &str, params: &Value) -> Vec<kition_kit::fonts::FontUse> {
        package_fonts::of_command(self, command, params)
    }

    /// The files the kit brings that the deck's text needs and that have not come (engine contract
    /// E9c); none in a process that does not take them ([`fonts_from_package`]).
    fn package_resources(&self) -> Vec<String> {
        if let Some(pres) = self.pres() {
            self.looked_through.borrow_mut().update(pres);
        }
        kition_kit::resources::paths(kition_kit::resources::FONTS, kition_slide_fonts::package::wanted())
    }

    /// A file the kit brings, or nothing when it could not be read (engine contract E9c).
    fn add_package_resource(path: &str, bytes: Vec<u8>) -> bool {
        kition_kit::resources::file_of(kition_kit::resources::FONTS, path).is_some_and(|file| {
            let added = kition_slide_fonts::package::add(file, bytes);
            FONTS_ADDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if added == 0 {
                package_fonts::faces_changed();
            }
            added > 0
        })
    }

    /// The characters of the deck whose fonts did not come yet: looking its text through finds them.
    fn interim_text(&self) -> Vec<kition_kit::fonts::InterimText> {
        if self.package_resources().is_empty() {
            return Vec::new();
        }
        let texts = kition_slide_fonts::package::interim_text().into_iter();
        texts
            .map(|text| kition_kit::fonts::InterimText {
                path: format!("{}/{}", kition_kit::resources::FONTS, text.file),
                family: text.family.to_owned(),
                weight: text.weight,
                italic: text.italic,
                characters: text.characters,
            })
            .collect()
    }

    fn add_interim_glyphs(path: &str, weight: u16, glyphs: &[i32]) -> bool {
        let added = kition_kit::resources::file_of(kition_kit::resources::FONTS, path)
            .is_some_and(|file| kition_slide_fonts::package::add_interim_glyphs(file, weight, glyphs));
        if added {
            FONTS_ADDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        added
    }

    /// Where the shapes draw is read again: their text may have been measured without its font.
    fn resources_came(&mut self) {
        self.footprints = damage::Footprints::default();
    }

    /// The families the host can lend: a command that sets one does not say it is missing.
    fn set_font_families(families: &[kition_kit::fonts::FontFamilyEntry]) {
        kition_slide_fonts::FontDb::global()
            .set_lendable(families.iter().map(|entry| (entry.font_family.clone(), entry.local_names.clone())).collect());
    }

    /// A host owns every file (engine contract E22, KHP A29): the engine writes no file by path
    /// and opens no deck by path (`kition_slide_engine::Session::set_host_files_only`), reads the
    /// pictures and media a command names by path only through the host ([`lent_file`]), keeps no
    /// AutoRecover copies, and reads no font folder of the machine.
    fn hosted(&mut self, hosting: &kition_kit::host::Hosting) {
        if hosting.files_only {
            kition_slide_fonts::no_system_fonts();
        }
        self.session.set_host_files_only(hosting.files_only);
        self.session.set_host_reader(Some(lent_file));
    }

    /// The current slide, the selection (shapes, slides, text being edited, table cells), Slide
    /// Master view, and the tool, as an opaque snapshot ([`kition_slide_engine::EditorState`]).
    fn editor_state(&self) -> Value {
        let mut state = self.session.editor_state().and_then(|state| serde_json::to_value(state).ok()).unwrap_or(Value::Null);
        // Only within a call: a state kept to put back after one (the person's) says nothing of it.
        if let (Some(named), Some(state)) = (self.named_slide, state.as_object_mut()) {
            state.insert(NAMED_SLIDE.to_owned(), json!(named.0));
        }
        state
    }

    /// Puts back what [`KitDocument::editor_state`] answered; no edit.
    fn restore_editor_state(&mut self, saved: &Value) -> Result<(), String> {
        let mut saved = saved.clone();
        let named = saved.as_object_mut().and_then(|state| state.remove(NAMED_SLIDE)).and_then(|id| u32::try_from(id.as_u64()?).ok());
        if !saved.is_null() {
            let state: kition_slide_engine::EditorState =
                serde_json::from_value(saved).map_err(|error| format!("this is not the editor state this kit answered: {error}"))?;
            self.session.restore_editor_state(&state).map_err(engine_error)?;
        }
        self.named_slide = named.map(kition_slide_model::SlideId);
        Ok(())
    }

    /// Takes the file as read again (`fresh`) into this session, keeping its undo history and
    /// editor state ([`kition_slide_engine::Session::reread_file`]).
    fn reconcile_reread(&mut self, fresh: &Self) -> Result<bool, String> {
        let Some(state) = fresh.session.active() else { return Ok(false) };
        self.session.reread_file(state, &state.selection).map_err(engine_error)
    }

    /// Sets the slide a call acts in (`part`: `{slide: n}` counted from 1, or `{slideId}` as
    /// slide_inspect lists it), then the shapes it acts on there as the selection (`on`, shape ids
    /// as slide_inspect lists them; they need the slide). Slides have no time. A slide or shape the
    /// deck lacks is refused, saying where valid ones come from, and nothing changes. No edit.
    fn set_context(&mut self, context: &CallContext) -> Result<(), String> {
        if context.time.is_some() {
            return Err("slides have no timeline: setting the current time (`at.time`) is not available in this kit".into());
        }
        let slide = context.part.as_ref().map(call_slide).transpose()?;
        self.session.set_call_context(slide, &context.on).map_err(engine_error)?;
        // The shapes of `on` name their slide. A step that names none acts where the one before it did.
        if slide.is_some() || !context.on.is_empty() {
            self.named_slide = self.current_slide_id();
        }
        Ok(())
    }

    fn derived(&self, ids: &[Value], names: &[String]) -> Result<Vec<kition_kit::DerivedValues>, String> {
        rests_slides::derived(self, ids, names)
    }

    /// What a command names by a slide's place (kition-sdk `KitDocument::under`): the
    /// slide at its `index` (or a move's `from`), by the tool id slide_inspect lists, and the window
    /// of the deck's `slides` list the place covers; for where a slide goes (a move's `to`, a new
    /// slide's `at`), the empty window there. Local shape numbers are mapped on that slide.
    /// `None` without an open deck. A slide the deck lacks is refused, as the command would.
    fn under(&self, command: &str, params: &Value) -> Result<Option<kition_kit::Under>, String> {
        let places = acts::places(command);
        let Some(deck) = self.pres() else { return Ok(None) };
        let count = deck.slides.len();
        let index = |name: &str| params.get(name).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
        let window =
            |from: usize, to: usize| kition_kit::Within { parent: json!("slide-file"), field: "slides".to_owned(), from, to, ..Default::default() };
        let mut found = kition_kit::Under::default();
        let addresses = self.addressed_shapes(command, params);
        if !addresses.is_empty() {
            found.covers = Some(kition_kit::Covers { fields: vec!["address".to_owned()] });
            for (slide, number) in &addresses {
                if let Some(shape) = deck.slides.iter().find(|s| s.id.0 == *slide).and_then(|s| s.shape(kition_slide_model::ShapeId(*number))) {
                    let id = cmd::inspect::shape_tool_id(shape);
                    found.objects.push(json!(id));
                    found.premises.push(kition_kit::Premise::on(id).positions(["address"]));
                }
            }
        }
        // Shape numbers are local to a slide, whereas the guard's ids are composite.
        // State that mapping even for a deleted shape: its old id is in the journal.
        let comment_slide = (command == "comment.add").then(|| comment_anchor(deck, params).0).flatten();
        let mut local = params.clone();
        let implied = self.session.take_tool_ids(&mut local).map_err(command_failure)?;
        let on = comment_slide.or(implied).or_else(|| index(ON_SLIDE).and_then(|n| n.checked_sub(1))).unwrap_or_else(|| self.current_slide());
        for key in ["id", "ids", "from", "to", "trigger"] {
            let is_slide = acts::takes_slides(command) && matches!(key, "id" | "ids");
            let is_shape = (!acts::takes_slides(command) && matches!(key, "id" | "ids"))
                || (matches!(command, "shape.connect" | "drawing.connect") && matches!(key, "from" | "to"))
                || (command == "drawing.reconnect" && key == "to")
                || (command == "animation.timing" && key == "trigger");
            if !is_slide && !is_shape {
                continue;
            }
            let Some(value) = params.get(key) else { continue };
            let values = value.as_array().map(Vec::as_slice).unwrap_or_else(|| std::slice::from_ref(value));
            for value in values {
                if is_shape {
                    continue;
                }
                let number = if is_slide {
                    cmd::slide_id_of(value).map(|id| u64::from(id.0))
                } else {
                    value.as_u64().or_else(|| value.as_str().and_then(|text| text.parse::<u64>().ok()))
                };
                let Some(number) = number else { continue };
                let id = if is_slide {
                    format!("slide:{number}")
                } else if let Some(slide) = deck.slides.get(on) {
                    match u32::try_from(number).ok().and_then(|id| slide.shape(kition_slide_model::ShapeId(id))) {
                        Some(shape) => cmd::inspect::shape_tool_id(shape),
                        None => continue,
                    }
                } else {
                    continue;
                };
                let mut premise = kition_kit::Premise::on(id);
                if acts::position_independent(command) {
                    premise = premise.positions(Vec::<String>::new());
                }
                found.premises.push(premise);
            }
        }
        let slide_at = |at: usize, found: &mut kition_kit::Under| -> Result<(), String> {
            let slide =
                deck.slides.get(at).ok_or_else(|| params_failure(format!("{command}: there is no slide {at} (the deck has {count}, from 0)")))?;
            found.objects.push(json!(kition_slide_engine::cmd::inspect::slide_tool_id(slide.id)));
            found.within.push(window(at, at + 1));
            Ok(())
        };
        let numbered = params.get(ON_SLIDE).is_some_and(|value| !value.is_null());
        if numbered {
            slide_at(on, &mut found)?;
        }
        if comment_slide.is_some() || numbered {
            // The slide locates a shape. Its other shapes and own content are not read.
            if let Some(slide) = deck.slides.get(on) {
                found.premises.push(kition_kit::Premise::on(format!("slide:{}", slide.id.0)).fields(Vec::<String>::new()));
            }
        }
        // Animations belong to the slide, not the shape whose id selects them. Without their
        // places, hold the list too: a colleague may have added another animation to that shape.
        if animation_places(params).is_empty()
            && matches!(
                command,
                "animation.set"
                    | "animation.remove"
                    | "animation.timing"
                    | "animation.options"
                    | "animation.sound"
                    | "animation.painter"
                    | "animation.painterApply"
            )
            && let Some(slide) = deck.slides.get(on)
        {
            found.premises.push(kition_kit::Premise::on(format!("slide:{}", slide.id.0)).fields(["animations"]));
        }
        rests_slides::add(self, command, params, &mut found)?;
        rests_shapes::add(self, command, params, &mut found)?;
        rests_other::add(self, command, params, &mut found)?;
        rests_text::add(self, command, params, &mut found)?;
        rests_drawing::add(self, command, params, &mut found)?;
        rests_tables::add(self, command, params, &mut found)?;
        // The deck-level commands' premises are restated whole last (rests_deck).
        if places.is_empty() {
            rests_deck::settle(self, command, params, &mut found)?;
            rests_media::add(self, command, params, &mut found)?;
            self.inherited_body_premises(&mut found);
            self.name_layout_premises(&mut found);
            return Ok(Some(found));
        }
        match command {
            "master.renameLayout" | "master.deleteLayout" | "show.customShow" | "drawing.erase" => {}
            "section.add" => {
                let at = match params.get("slide").filter(|value| !value.is_null()) {
                    Some(value) => cmd::slide_id_of(value)
                        .and_then(|id| deck.slide_index(id))
                        .ok_or_else(|| params_failure(format!("{command}: `slide` is {value}: it names no slide of this deck")))?,
                    None => self.current_slide().min(count.saturating_sub(1)),
                };
                // A section starts at the boundary before this slide. A source-item window
                // also held its right neighbour and falsely refused deletion after the boundary.
                if deck.slides.get(at).is_none() {
                    return Err(params_failure(format!("{command}: no slide at {at}")));
                }
                found.within.push(window(at, at));
                if let Some(slide) = deck.slides.get(at) {
                    found.objects.push(json!(format!("slide:{}", slide.id.0)));
                    found.premises.push(kition_kit::Premise::on(format!("slide:{}", slide.id.0)).fields(Vec::<String>::new()));
                }
            }
            "section.move" | "section.rename" | "section.remove" => {
                // The section list; `rests_deck` restates the premises by section (its tool id
                // `section:<identity>`) when the call names one.
                found.premises.push(kition_kit::Premise::on("slide-file").fields(["sections"]));
            }
            "arrange.reorder" => {
                if let (Some(slide), Some(to)) = (deck.slides.get(on), index("index")) {
                    let number = local.get("id").and_then(Value::as_u64);
                    if let Some(from) = slide.shapes.iter().position(|shape| Some(u64::from(shape.id.0)) == number) {
                        let to = to.min(slide.shapes.len().saturating_sub(1));
                        let at = if to >= from { to.saturating_add(1) } else { to };
                        found.within.push(kition_kit::Within {
                            parent: json!(format!("slide:{}", slide.id.0)),
                            field: "shapes".into(),
                            from: at,
                            to: at,
                            ..Default::default()
                        });
                    }
                }
            }
            "table.insertRowAbove" | "table.insertRowBelow" | "table.insertColumnLeft" | "table.insertColumnRight" => {
                if let Some(slide) = deck.slides.get(on) {
                    let selection = self.state().ok().map(|state| &state.selection);
                    let explicit = local.get("id").and_then(Value::as_u64).and_then(|id| u32::try_from(id).ok()).map(kition_slide_model::ShapeId);
                    let selected = selection.and_then(|sel| {
                        sel.text
                            .as_ref()
                            .filter(|t| t.cell.is_some())
                            .map(|t| t.shape)
                            .or(sel.cells.map(|c| c.0))
                            .or_else(|| sel.shapes.first().copied())
                    });
                    if let Some(shape) = explicit.or(selected).and_then(|id| kition_slide_model::find_shape(&slide.shapes, id)) {
                        let row = command.contains("Row");
                        let cell = selection.and_then(|sel| {
                            sel.text
                                .as_ref()
                                .filter(|t| explicit.is_none_or(|id| t.shape == id))
                                .and_then(|t| t.cell)
                                .or_else(|| sel.cells.filter(|c| explicit.is_none_or(|id| c.0 == id)).map(|c| c.1))
                        });
                        let at = index(if row { "row" } else { "column" })
                            .or(cell.map(|cell| if row { cell.0 } else { cell.1 }))
                            .unwrap_or(0)
                            .saturating_add(usize::from(command.ends_with("Below") || command.ends_with("Right")));
                        let state = self.state()?;
                        let model = state.kdm().ok_or_else(|| "table insertion window needs an initialized model".to_owned())?.model();
                        let owner = model
                            .ids()
                            .slides
                            .object(slide.id)
                            .and_then(|owner| model.ids().shape(owner, shape.id))
                            .and_then(|object| model.ids().table(object))
                            .ok_or_else(|| "table insertion window has no owning table".to_owned())?;
                        found.within.push(kition_kit::Within {
                            parent: json!(owner.table.as_str()),
                            field: if row { "rows" } else { "columns" }.into(),
                            from: at,
                            to: at,
                            ..Default::default()
                        });
                    }
                }
            }
            "animation.set" | "animation.timing" | "animation.options" | "animation.sound" | "animation.remove" | "animation.move" => {
                for (nth, at) in animation_places(params).into_iter().enumerate() {
                    let slide = deck.slides.get(on).ok_or_else(|| params_failure(format!("{command}: no slide")))?;
                    if slide.animations.get(at).is_none() {
                        return Err(params_failure(format!("{command}: no such animation")));
                    }
                    let id = format!("slide:{}", slide.id.0);
                    if nth == 0 {
                        found.objects.push(json!(id));
                    }
                    // A move reads no animation's content: only the two windows below (rests_deck).
                    let fields = if command == "animation.move" { Vec::new() } else { vec![format!("animations.{at}")] };
                    found.premises.push(kition_kit::Premise::on(id.as_str()).fields(fields));
                    found.within.push(kition_kit::Within {
                        parent: json!(id),
                        field: "animations".into(),
                        from: at,
                        to: at + 1,
                        ..Default::default()
                    });
                    if command == "animation.move"
                        && let Some(to) = index("to")
                    {
                        let to = to.min(slide.animations.len().saturating_sub(1));
                        let gap = if to >= at { to.saturating_add(1) } else { to };
                        found.within.push(kition_kit::Within {
                            parent: json!(id),
                            field: "animations".into(),
                            from: gap,
                            to: gap,
                            ..Default::default()
                        });
                    }
                }
            }
            // Slides named by id are those slides wherever they are (their premises above); where
            // they go is the gap before the `to`-th (from 1) of the slides that stay (after the last).
            "slide.move" => {
                if let Some(to) = index("to").and_then(|to| to.checked_sub(1)) {
                    let moving: Vec<u64> = match params.get("ids").and_then(Value::as_array) {
                        Some(ids) => ids.iter().filter_map(|id| cmd::slide_id_of(id).map(|id| u64::from(id.0))).collect(),
                        None => deck.slides.get(self.current_slide()).map(|slide| vec![u64::from(slide.id.0)]).unwrap_or_default(),
                    };
                    let at = deck
                        .slides
                        .iter()
                        .enumerate()
                        .filter(|(_, slide)| !moving.contains(&u64::from(slide.id.0)))
                        .nth(to)
                        .map_or(count, |(at, _)| at);
                    found.within.push(window(at, at));
                }
            }
            "slide.new" => {
                if let Some(at) = index("at").and_then(|at| at.checked_sub(1)) {
                    let at = at.min(count);
                    found.within.push(window(at, at));
                }
            }
            "slide.delete" if params.get("ids").and_then(Value::as_array).is_some_and(|ids| !ids.is_empty()) => {}
            _ => {
                if let Some(at) = index("index") {
                    slide_at(at, &mut found)?;
                }
            }
        }
        rests_deck::settle(self, command, params, &mut found)?;
        rests_media::add(self, command, params, &mut found)?;
        self.inherited_body_premises(&mut found);
        self.name_layout_premises(&mut found);
        Ok(Some(found))
    }

    fn blob_source(&self) -> Option<&dyn kition_kit::session::BlobSource> {
        self.session.kdm().map(|session| session.blobs() as &dyn kition_kit::session::BlobSource)
    }

    fn covered_at(
        &self,
        command: &str,
        params: &Value,
        objects: &[kition_kit::CoveredAsk],
        history: &dyn kition_kit::HistoricalBlobs,
    ) -> Result<Option<kition_kit::CoveredAt>, String> {
        rests_media::covered(self, command, params, objects, history)
    }

    fn covered(&self, command: &str, params: &Value, objects: &[kition_kit::CoveredAsk]) -> Result<Option<kition_kit::CoveredAt>, String> {
        let addresses = self.addressed_shapes(command, params);
        if addresses.is_empty() {
            return Ok(None);
        }
        let current = self.under(command, params)?.unwrap_or_default();
        let covered = objects
            .iter()
            .map(|object| {
                let address = object.before.get("address").cloned().or_else(|| {
                    let identity = object.id.as_str()?.strip_prefix("shape:")?;
                    self.pres()?.slides.iter().find_map(|slide| {
                        let mut address = None;
                        kition_slide_model::walk(&slide.shapes, &mut |shape, _| {
                            if shape.identity == identity {
                                address = Some(json!({"slide": slide.id.0, "number": shape.id.0}));
                            }
                        });
                        address
                    })
                });
                let was = if object.created {
                    Some(false)
                } else if object.id.as_str().is_some_and(|id| !id.starts_with("shape:")) && !object.before.contains_key("address") {
                    // Every stored slide shape has a shape: tool id and an address. Private
                    // Paragraph/TextBody history has neither, including after deletion.
                    Some(false)
                } else if object.unknown.iter().any(|field| field == "address" || field.starts_with("address.")) {
                    None
                } else {
                    address.map(|address| addresses.iter().any(|(slide, number)| address["slide"] == *slide && address["number"] == *number))
                };
                kition_kit::Covered { id: object.id.clone(), covered: was, ..Default::default() }
            })
            .collect::<Vec<_>>();
        // What the addresses named at `basis`: what they name now, less the objects asked about
        // that were elsewhere then, plus those that were there then.
        let mut then: Vec<Value> =
            current.objects.into_iter().filter(|id| !covered.iter().any(|asked| asked.id == *id && asked.covered == Some(false))).collect();
        for asked in &covered {
            if asked.covered == Some(true) && !then.contains(&asked.id) {
                then.push(asked.id.clone());
            }
        }
        Ok(Some(kition_kit::CoveredAt { under: then, covered }))
    }

    /// The slides (with where each lies on the canvas), the current slide, the selection, and
    /// the history.
    /// What is wrong with the slide (KHP A21): see [`check`].
    fn check(&self) -> Vec<kition_kit::diagnostics::Diagnostic> {
        self.state().map(|st| check::check(&st.doc)).unwrap_or_default()
    }

    fn inspect(&self) -> Result<Value, String> {
        let st = self.state()?;
        // Selection and caret moves advance the engine revision while sharing the same deck.
        let content_revision = self.content_revision();
        let (w, h) = self.slide_size();
        let shown = self.shown();
        let slides: Vec<Value> = (0..st.doc.slides.len())
            .map(|index| {
                let area = self.area(index);
                // In the single-slide view only the current slide is on the canvas.
                let area = shown.contains(&index).then(|| json!({ "x": area.x, "y": area.y, "width": area.w, "height": area.h }));
                json!({ "index": index, "id": st.doc.slides.get(index).map(|slide| cmd::inspect::slide_tool_id(slide.id)), "area": area })
            })
            .collect();
        let mut read = json!({
            "title": st.title(),
            "contentRevision": content_revision,
            "slideSize": { "width": w, "height": h },
            "slides": slides,
            "slide": st.selection.slide,
            "selection": st.selection.shapes.len(),
            "selectedKinds": st.selected_shapes().iter().map(|shape| shape.kind_name()).collect::<Vec<_>>(),
            "target": st.selection.target,
            "masters": st.doc.masters.iter().enumerate().map(|(index, master)| json!({
                "index": index,
                "name": master.name,
                "layouts": master.layouts.iter().enumerate().map(|(index, layout)| json!({ "index": index, "id": cmd::slide::layout_ref(&st.doc, layout.id), "name": layout.name })).collect::<Vec<_>>()
            })).collect::<Vec<_>>(),
            "editingText": st.selection.text.is_some(),
            // Characters are selected in the text being edited (not only a caret): what a copy takes.
            "textSelected": st.selection.text.as_ref().is_some_and(|text| text.is_range()),
            // The slides selected in the slide panel (indexes from 0, in deck order): the current
            // one alone unless several were chosen.
            "selectedSlides": selected_slides(st),
            // The person's own steps, not an agent's.
            "canUndo": self.can_undo(),
            "canRedo": self.can_redo(),
        });
        // A process that serves agents reads what is on the slides too ([`KitDocument::agent_inspect`]);
        // the editor, which asks after every step, draws from its own reads.
        if agent::agents_only() {
            with_objects(&mut read, &st.doc);
        }
        Ok(read)
    }

    /// [`KitDocument::inspect`] with what is on each slide, as an agent reads the deck (KHP A52).
    fn agent_inspect(&self) -> Result<Value, String> {
        let mut read = self.inspect()?;
        if !agent::agents_only() {
            with_objects(&mut read, &self.state()?.doc);
        }
        Ok(read)
    }

    fn commands(&self) -> Vec<KitCommand> {
        self.catalogue(agent::agents_only())
    }

    /// The commands in the agent's face whatever the process serves: the page's engine serves the
    /// person and the agent at once, and `ai/commands` lists what Kition's tools list from the
    /// headless kit (which leave out `agent.editorOnly`): only the commands an agent may call.
    fn agent_commands(&self) -> Vec<KitCommand> {
        let mut commands = self.catalogue(true);
        commands.retain(|command| agent::allowed(&command.id));
        commands
    }

    fn disabled_commands(&self) -> Vec<String> {
        cmd::command_specs().iter().filter(|spec| (spec.enabled)(&self.session).is_err()).map(|spec| spec.id.to_owned()).collect()
    }

    /// The slides as `.kslide` (the engine's native format), or as `.pptx` or `.potx` when `name`
    /// ends in that extension. In the format of the document's own file it is that file, never held
    /// back by media nobody can give any more ([`Session::own_file_bytes`]); in another it is a
    /// copy ([`SlideDocument::copy_as`]).
    fn save(&self, name: Option<&str>) -> Result<Vec<u8>, String> {
        if self.premise_plan {
            return Err("a premise planning copy cannot be saved".into());
        }
        let state = self.state()?;
        // A PowerPoint package carries the document's id (S7): the KDM state's, else the one the
        // file was opened with. Kition Slide's own file is the KDM state's content (S2).
        // One with a password is only written in a format that has a place for it.
        let format = if name.is_none() && state.password.is_some() { self.own_format } else { Self::format_of(name) };
        cmd::file::keeps_password(state, format).map_err(engine_error)?;
        if format != self.own_format {
            let copy = self.session.document_bytes_now(format).and_then(|bytes| cmd::file::locked(state, format, bytes)).map_err(engine_error)?;
            state.gave();
            return Ok(copy);
        }
        let written = self.session.own_file_bytes(format).and_then(|bytes| cmd::file::locked(state, format, bytes)).map_err(engine_error)?;
        state.gave();
        *self.unheld.borrow_mut() = self.session.unheld_assets(format);
        if format != "kslide" {
            *self.unheld_threads.borrow_mut() = state.doc.orphans.iter().map(cmd::review::thread_id).collect();
        }
        Ok(written)
    }

    fn mark_saved(&mut self) {
        if let Ok(state) = self.session.doc_mut() {
            state.mark_saved();
        }
    }

    fn save_dropped(&mut self) {
        if let Ok(state) = self.session.doc_mut() {
            state.save_dropped();
        }
    }

    /// The files `file.export` made without `path` (several pictures), as its `outputs` named
    /// them (engine contract E16).
    fn take_output(&mut self, id: &str, max: Option<usize>) -> Result<Vec<u8>, String> {
        self.session.take_output(id, max)
    }
}

impl KitTools for SlideDocument {
    fn tools(&self) -> Vec<ToolInfo> {
        TOOLS
            .iter()
            .map(|(id, label, shortcut, icon, group)| ToolInfo {
                id: (*id).to_owned(),
                label: (*label).to_owned(),
                shortcut: shortcut.map(str::to_owned),
                icon: (*icon).to_owned(),
                group: *group,
            })
            .collect()
    }

    fn tool(&self) -> String {
        tool_id(&self.session.tool.kind)
    }

    fn select_tool(&mut self, id: &str, zoom: f64) -> Result<ToolResponse, String> {
        self.before_event();
        self.zoom = zoom;
        *self.reported.borrow_mut() = id.to_owned();
        if self.tool() != id {
            self.session.set_tool(tool_kind(id).ok_or_else(|| format!("no tool {id}"))?);
        }
        Ok(self.respond())
    }

    fn pointer(&mut self, event: &ToolPointer) -> Result<ToolResponse, String> {
        self.before_event();
        // A person who may only comment presses and drags as anyone does: they select shapes and
        // words, and the engine changes nothing for them but comment threads (a drag that would
        // move, size or draw does nothing, and `Session::edit` refuses any other change).
        self.zoom = if event.zoom.is_finite() && event.zoom > 0.0 { event.zoom } else { 1.0 };
        let kind = match event.action {
            PointerAction::Move => PointerKind::Move,
            PointerAction::Down => PointerKind::Down,
            PointerAction::Drag => PointerKind::Drag,
            PointerAction::Up => PointerKind::Up,
            PointerAction::DoubleClick => PointerKind::DoubleClick,
        };
        let slide = match kind {
            PointerKind::Down | PointerKind::DoubleClick if self.gesture_slide.is_none() && !self.session.tool.drawing_freeform() => {
                let target = self.press_slide(event.y)?;
                self.gesture_slide = Some(target);
                target
            }
            _ => self.gesture_slide.unwrap_or_else(|| self.current_slide()),
        };
        if kind == PointerKind::Move && slide != self.current_slide() {
            self.pointer_at = None;
            return Ok(self.respond());
        }
        let area = self.area(slide);
        let ev = PointerEvent { kind, x: event.x - area.x, y: event.y - area.y, mods: Self::pointer_mods(event.mods), tol: HIT_PX / self.zoom };
        self.pointer_at = Some(Point::new(ev.x, ev.y));
        let result = self.session.pointer(ev);
        if matches!(kind, PointerKind::Up | PointerKind::DoubleClick) {
            self.gesture_slide = None;
        }
        result.map_err(engine_error)?;
        Ok(self.respond())
    }

    fn key(&mut self, key: &str, mods: ToolMods, zoom: f64) -> Result<ToolResponse, String> {
        self.before_event();
        self.refuse_comment_only("key")?;
        self.zoom = zoom;
        self.session.key(key, Self::mods(mods)).map_err(engine_error)?;
        Ok(self.respond())
    }

    fn text(&mut self, text: &str, zoom: f64) -> Result<ToolResponse, String> {
        self.before_event();
        self.refuse_comment_only("text")?;
        self.zoom = zoom;
        self.session.type_text(text).map_err(engine_error)?;
        Ok(self.respond())
    }

    fn state(&mut self, _x: f64, _y: f64, _mods: ToolMods, zoom: f64) -> ToolResponse {
        self.zoom = zoom;
        self.respond()
    }

    /// The area the event just answered changed: none
    /// when the slide's pixels stayed (a selection, a hover, a caret: overlays), else where the
    /// shapes that changed drew before and draw now ([`damage`]); everything when that is not
    /// known. No pixel at all is said with [`NO_PIXELS`], an area off the canvas: kit-editor takes
    /// an empty area for "repaint everything".
    ///
    /// A pointer gesture's steps repaint their own areas; when it ends, the area the whole gesture
    /// changed is drawn once more from the whole slide drawn afresh (`whole_next`), so the slide
    /// left on the canvas is exactly what a full redraw draws (an area drawn by itself may differ
    /// from the same area of the whole slide by a rounding in its edges).
    fn take_damage(&mut self) -> Option<ToolDamage> {
        let before = self.picture_before.take()?;
        let after = self.picture()?;
        let step = match damage::between(&before, &after, &mut self.footprints) {
            damage::Damage::Nothing => Some(None),
            damage::Damage::All => None,
            damage::Damage::Area([x0, y0, x1, y1]) => {
                let area = self.area(after.slide);
                let (width, height) = (f64::from(self.width()), f64::from(self.height()));
                let damage = [
                    (area.x + x0).floor().clamp(0.0, width),
                    (area.y + y0).floor().clamp(0.0, height),
                    (area.x + x1).ceil().clamp(0.0, width),
                    (area.y + y1).ceil().clamp(0.0, height),
                ];
                Some((damage[2] > damage[0] && damage[3] > damage[1]).then_some(damage))
            }
        };
        let joined = |a: Option<[f64; 4]>, b: Option<[f64; 4]>| match (a, b) {
            (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
            (a, None) => a,
            (None, b) => b,
        };
        let answer = |area: Option<Option<[f64; 4]>>| area.map(|area| area.map_or(NO_PIXELS, |[x0, y0, x1, y1]| ToolDamage { x0, y0, x1, y1 }));
        if self.session.tool.dragging() {
            match step {
                Some(area) => self.gesture_area = joined(self.gesture_area, area),
                None => self.gesture_whole = true,
            }
            return answer(step);
        }
        let (gesture, whole) = (self.gesture_area.take(), std::mem::take(&mut self.gesture_whole));
        if gesture.is_none() && !whole {
            return answer(step);
        }
        // The gesture ended: its area again, from the whole slide. The canvas takes an area only
        // with a new revision.
        self.whole_next.set(true);
        if KitDocument::revision(self) == self.revision_before
            && let Ok(st) = self.session.doc_mut()
        {
            st.revision += 1;
        }
        match step {
            Some(area) if !whole => answer(Some(joined(gesture, area))),
            _ => None,
        }
    }
}

/// The damage that repaints nothing: an area beside the canvas, left of and above its corner. It
/// covers every pixel an event changed when it changed none; kit-editor's canvas finds nothing of
/// it to draw.
pub const NO_PIXELS: ToolDamage = ToolDamage { x0: -2.0, y0: -2.0, x1: -1.0, y1: -1.0 };

kition_kit::export_kit_document!(SlideDocument as "SlideDocument");
kition_kit::export_comment_members!(__kition_kit_export::WebDocument as "SlideDocument");
kition_kit::export_kit_tools!(SlideDocument as "SlideDocument");

/// Adds a font file's faces (TTF, OTF, TTC) to this process. Returns the faces added.
pub fn add_font(bytes: &[u8]) -> usize {
    FONTS_ADDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    kition_slide_fonts::FontDb::global().add_font(bytes.to_vec())
}

/// Slide's own additions to the exported class, for its embedded editor.
#[cfg(target_arch = "wasm32")]
pub mod web {
    use kition_kit::wasm_bindgen::prelude::*;
    use serde_json::json;

    use crate::__kition_kit_export::WebDocument;

    fn error(message: String) -> JsError {
        JsError::new(&message)
    }

    /// Places in a slide's list of animations, or its steps, as JavaScript hands them.
    fn places(list: Vec<u32>) -> Vec<usize> {
        list.into_iter().map(|at| at as usize).collect()
    }

    /// An origin in the KDM's commit form, the JSON array `[kind, principal, label]`.
    fn origin_of(origin: &str) -> Result<kition_slide_engine::Origin, JsError> {
        kition_slide_engine::Origin::decode(origin).ok_or_else(|| error(format!("origin is not [kind, principal, label]: {origin}")))
    }

    #[wasm_bindgen(js_class = "SlideDocument", wasm_bindgen = kition_kit::wasm_bindgen)]
    impl WebDocument {
        #[wasm_bindgen(js_name = renderTheme)]
        pub fn render_theme(&self, name: &str, index: u32, width: u32) -> Result<Vec<u8>, JsError> {
            self.0.render_theme(name, index as usize, width).map_err(error)
        }

        /// The slide `slide.new` would add with `layout`: see `SlideDocument::render_new_slide`.
        #[wasm_bindgen(js_name = renderNewSlide)]
        pub fn render_new_slide(&self, layout: &str, width: u32) -> Result<Vec<u8>, JsError> {
            self.0.render_new_slide(layout, width).map_err(error)
        }

        #[wasm_bindgen(js_name = mediaData)]
        pub fn media_data(&self, id: u32) -> Result<Vec<u8>, JsError> {
            self.0.media_data(id).map_err(error)
        }

        /// Lets the person only comment, as `me` (their principal id): see
        /// `SlideDocument::set_comment_only`.
        #[wasm_bindgen(js_name = setCommentOnly)]
        pub fn set_comment_only(&mut self, me: &str) {
            self.0.set_comment_only(me);
        }

        /// Who the person is, `me` (their principal id) and `name`: see
        /// `SlideDocument::set_identity`.
        #[wasm_bindgen(js_name = setIdentity)]
        pub fn set_identity(&mut self, me: &str, name: &str) {
            self.0.set_identity(me, name);
        }

        /// Only the current slide on the canvas (`true`), or all the slides stacked.
        #[wasm_bindgen(js_name = setSingle)]
        pub fn set_single(&mut self, single: bool) {
            self.0.set_single(single);
        }

        /// The person's grid and guides settings, as JSON: see `SlideDocument::set_snapping`.
        /// Answers the settings in force, as JSON.
        #[wasm_bindgen(js_name = setSnapping)]
        pub fn set_snapping(&mut self, settings: &str) -> Result<String, JsError> {
            self.0.set_snapping(settings).map(|now| now.to_string()).map_err(error)
        }

        /// Lock drawing mode for shape tool `id`, or not: see `SlideDocument::set_tool_lock`.
        #[wasm_bindgen(js_name = setToolLock)]
        pub fn set_tool_lock(&mut self, id: &str, on: bool) -> Result<bool, JsError> {
            self.0.set_tool_lock(id, on).map_err(error)
        }

        /// The shape gallery's icons, `size` points square, as JSON: see `gallery::preset_icons`.
        #[wasm_bindgen(js_name = presetIcons)]
        pub fn preset_icons(&self, size: u32) -> String {
            crate::gallery::preset_icons(f64::from(size)).to_string()
        }

        /// What an input method composes in the text being edited, shown at the caret (empty text
        /// ends it); answers whether it shows.
        #[wasm_bindgen(js_name = setPreedit)]
        pub fn set_preedit(&mut self, text: &str, cursor: u32) -> Result<bool, JsError> {
            self.0.set_preedit(text, cursor as usize).map_err(error)
        }

        /// The caret line of the text being edited (the composition's start while composing),
        /// `[x0, y0, x1, y1]` in canvas points, or nothing: where the editor's text field goes.
        /// The leases an edit needs before it starts (`SlideDocument::collaboration_scopes`):
        /// `request` is `{command, params}`, `{pointer}`, `{key, mods}` or `{}`; answers a JSON array.
        #[wasm_bindgen(js_name = collaborationScopes)]
        pub fn collaboration_scopes(&self, request: &str) -> Result<String, JsError> {
            let request: serde_json::Value = serde_json::from_str(request).map_err(|e| error(e.to_string()))?;
            self.0.collaboration_scopes(&request).map(|scopes| json!(scopes).to_string()).map_err(error)
        }

        /// What the person shares, whether a composition is under way, and more of the engine's
        /// live-editing state, as JSON (`SlideDocument::collaboration_state`).
        #[wasm_bindgen(js_name = collaborationState)]
        pub fn collaboration_state(&self) -> String {
            self.0.collaboration_state().to_string()
        }

        /// Where each of `targets` (a JSON array of object ids, lease scopes, carets and text
        /// ranges) is on the slide shown, in slide points: a JSON array of rectangle lists.
        #[wasm_bindgen(js_name = collaborationPlaces)]
        pub fn collaboration_places(&self, targets: &str) -> Result<String, JsError> {
            let targets: Vec<serde_json::Value> = serde_json::from_str(targets).map_err(|e| error(e.to_string()))?;
            Ok(json!(targets.iter().map(|target| self.0.collaboration_places(target)).collect::<Vec<_>>()).to_string())
        }

        /// Where the text each of `anchors` (a JSON array of comment anchors, as `comment.list`
        /// lists them or `comment.anchor` answers them) is on, on the slide shown, in slide points:
        /// a JSON array of rectangle lists, one rectangle per line, from the slide's layout; an
        /// empty list for an anchor on no text there.
        #[wasm_bindgen(js_name = commentTextPlaces)]
        pub fn comment_text_places(&self, anchors: &str) -> Result<String, JsError> {
            let anchors: Vec<serde_json::Value> = serde_json::from_str(anchors).map_err(|e| error(e.to_string()))?;
            Ok(json!(anchors.iter().map(|anchor| self.0.comment_text_places(anchor)).collect::<Vec<_>>()).to_string())
        }

        #[wasm_bindgen(js_name = textCaret)]
        pub fn text_caret(&mut self) -> Option<Vec<f64>> {
            self.0.text_caret().map(|line| line.to_vec())
        }

        /// A context menu at canvas point (`x`, `y`), or for the selection as it is when either is
        /// not a number (Shift+F10): see `SlideDocument::context_menu`. Answers its JSON.
        #[wasm_bindgen(js_name = contextMenu)]
        pub fn context_menu(&mut self, x: f64, y: f64, zoom: f64) -> Result<String, JsError> {
            let point = (x.is_finite() && y.is_finite()).then_some((x, y));
            self.0.context_menu(point, zoom).map(|answer| answer.to_string()).map_err(error)
        }

        /// The floating toolbar the selection has, as JSON (`{kind, box}`), or `null`: see
        /// `SlideDocument::floating_bar`.
        #[wasm_bindgen(js_name = floatingBar)]
        pub fn floating_bar(&self) -> String {
            self.0.floating_bar().unwrap_or(serde_json::Value::Null).to_string()
        }

        /// The canvas around the slides in `#rrggbb` (the editor's canvas color).
        #[wasm_bindgen(js_name = setBackdrop)]
        pub fn set_backdrop(&mut self, color: &str) -> Result<(), JsError> {
            self.0.set_backdrop(color).map_err(error)
        }

        /// Each slide's id and a stamp of what its thumbnail shows (`[id, stamp, …]`): see
        /// `SlideDocument::slide_stamps`.
        #[wasm_bindgen(js_name = slideStamps)]
        pub fn slide_stamps(&self) -> Vec<u32> {
            self.0.slide_stamps()
        }

        /// RGBA8 of one slide at `width` pixels wide, for thumbnails.
        #[wasm_bindgen(js_name = renderSlide)]
        pub fn render_slide(&self, index: u32, width: u32) -> Result<Vec<u8>, JsError> {
            self.0.render_slide(index as usize, width).map_err(error)
        }

        /// Decodes the pictures of a slide ahead of going there; answers how many. See
        /// `SlideDocument::prepare_slide`.
        #[wasm_bindgen(js_name = prepareSlide)]
        pub fn prepare_slide(&self, index: u32) -> u32 {
            self.0.prepare_slide(index as usize)
        }

        /// The animation steps of one slide, or a preview of the animations `only`, as JSON
        /// (`SlideDocument::slide_playback`).
        #[wasm_bindgen(js_name = slidePlayback)]
        pub fn slide_playback(&self, index: u32, seed: u32, only: Option<Vec<u32>>) -> Result<String, JsError> {
            let only = only.map(places);
            self.0.slide_playback(index as usize, seed, only.as_deref()).map(|v| v.to_string()).map_err(error)
        }

        /// One slide's transition and animations, as JSON (`SlideDocument::slide_motion`).
        #[wasm_bindgen(js_name = slideMotion)]
        pub fn slide_motion(&mut self, index: u32) -> Result<String, JsError> {
            self.0.slide_motion(index as usize).map(|v| v.to_string()).map_err(error)
        }

        /// The ids of the slides on which something moves (`SlideDocument::moving_slides`).
        #[wasm_bindgen(js_name = movingSlides)]
        pub fn moving_slides(&self) -> Vec<u32> {
            self.0.moving_slides()
        }

        /// The triangles of the frame `t` (0..1) of the way through a transition, on a slide `aspect`
        /// wide per unit of height: `x, y, u, v, opacity, source` per corner, in drawing order
        /// (`kition_slide_render::transition_mesh`).
        #[wasm_bindgen(js_name = transitionMesh)]
        pub fn transition_mesh(&self, kind: &str, option: &str, t: f64, aspect: f64) -> Vec<f32> {
            kition_slide_render::transition_mesh(&kition_slide_render::transition_layers(kind, option, t, aspect))
        }

        /// RGBA8 of a slide's backdrop, or of its contents on nothing, with the steps `done` played
        /// (none given: without its animations): see `SlideDocument::render_slide_part`.
        #[wasm_bindgen(js_name = renderSlidePart)]
        pub fn render_slide_part(&self, index: u32, width: u32, done: Option<Vec<u32>>, content: bool) -> Result<Vec<u8>, JsError> {
            self.0.render_slide_part(index as usize, width, done.map(places).as_deref(), content).map_err(error)
        }

        /// RGBA8 of a transition's frame drawn by the engine, from slide `from` (-1: black) to slide
        /// `to`, with the steps `left` and `done` played (none given: without their animations): see
        /// `SlideDocument::render_transition`.
        #[wasm_bindgen(js_name = renderTransition)]
        pub fn render_transition(
            &self,
            from: i32,
            left: Option<Vec<u32>>,
            to: u32,
            done: Option<Vec<u32>>,
            width: u32,
            kind: &str,
            option: &str,
            t: f64,
        ) -> Result<Vec<u8>, JsError> {
            let (left, done) = (left.map(places), done.map(places));
            self.0
                .render_transition((usize::try_from(from).ok(), left.as_deref()), (to as usize, done.as_deref()), width, (kind, option), t)
                .map_err(error)
        }

        /// What a show of the presentation goes through and how, as JSON (`SlideDocument::show_plan`).
        #[wasm_bindgen(js_name = showPlan)]
        pub fn show_plan(&self) -> Result<String, JsError> {
            self.0.show_plan().map(|v| v.to_string()).map_err(error)
        }

        /// The bytes of a transition's or an animation's sound, or of a clip, by its media id.
        #[wasm_bindgen(js_name = soundData)]
        pub fn sound_data(&self, id: u32) -> Result<Vec<u8>, JsError> {
            self.0.sound_data(id).map_err(error)
        }

        /// RGBA8 of one slide at `width` pixels wide as the slide show shows it with the steps
        /// `done` played and step `playing` `time` ms in (`playing` -1: none playing), or as a preview of
        /// the animations `only` does.
        #[wasm_bindgen(js_name = renderSlidePlayed)]
        pub fn render_slide_played(
            &self,
            index: u32,
            width: u32,
            done: Vec<u32>,
            playing: i32,
            time: f64,
            only: Option<Vec<u32>>,
        ) -> Result<Vec<u8>, JsError> {
            let playing = usize::try_from(playing).ok().map(|p| (p, time));
            self.0.render_slide_played(index as usize, width, &places(done), playing, only.map(places).as_deref()).map_err(error)
        }

        /// Straight RGBA8 of one slide as the slide show draws it, at `width` x `height` pixels,
        /// with date fields showing `year`-`month`-`day` (`year` 0: today), for measurement.
        #[wasm_bindgen(js_name = renderSlideClean)]
        pub fn render_slide_clean(&self, index: u32, width: u32, height: u32, year: i32, month: u32, day: u32) -> Result<Vec<u8>, JsError> {
            let date = (year != 0).then(|| kition_slide_text::datetime::DateTime::new(year, month, day, 0, 0, 0));
            self.0.render_slide_clean(index as usize, width, height, date).map_err(error)
        }

        // The collaboration members (engine contract 2). Shapes mirror
        // `kition-sdk`'s `session::web` (`export_kit_session!` does not apply here; see
        // `crate::collab`).

        pub fn version(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.version().map_err(error)
        }

        #[wasm_bindgen(js_name = exportChanges)]
        pub fn export_changes(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.export_changes(since).map_err(error)
        }

        #[wasm_bindgen(js_name = importChanges)]
        pub fn import_changes(&mut self, bytes: &[u8]) -> Result<String, JsError> {
            self.0.import_changes(bytes).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        pub fn snapshot(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.snapshot().map_err(error)
        }

        pub fn undo(&mut self) -> Result<String, JsError> {
            self.0.undo().map(|(done, damage)| json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        pub fn redo(&mut self) -> Result<String, JsError> {
            self.0.redo().map(|(done, damage)| json!({ "done": done, "damage": damage }).to_string()).map_err(error)
        }

        #[wasm_bindgen(js_name = canUndo)]
        pub fn can_undo(&self) -> bool {
            self.0.can_undo()
        }

        #[wasm_bindgen(js_name = canRedo)]
        pub fn can_redo(&self) -> bool {
            self.0.can_redo()
        }

        /// `origin` is the KDM's commit form, the JSON array `[kind, principal, label]`. `published`:
        /// the step is in the form `slide_commands` lists, a host's that reached the page from the
        /// tools; left out, a host's call is the editor's own.
        #[wasm_bindgen(js_name = executeAs)]
        pub fn execute_as(&mut self, command: &str, params: &str, origin: &str, published: Option<bool>) -> Result<String, JsError> {
            let params = kition_kit::parse_params(params).map_err(error)?;
            let origin =
                kition_slide_engine::Origin::decode(origin).ok_or_else(|| error(format!("origin is not [kind, principal, label]: {origin}")))?;
            kition_kit::dispatch::in_page(origin.kind, published.unwrap_or(false), || self.0.execute_as(command, params, &origin))
                .map(|value| value.to_string())
                .map_err(error)
        }

        /// The slides as a file named `name`, in that name's format (`.kslide`, `.pptx`), for a
        /// copy the editor writes beside them (File › Save as Kition Presentation). The slides stay
        /// as they are.
        #[wasm_bindgen(js_name = bytesAs)]
        pub fn bytes_as(&self, name: &str) -> Result<Vec<u8>, JsError> {
            self.0.copy_as(name).map_err(error)
        }

        /// See `SlideDocument::content_revision`.
        #[wasm_bindgen(js_name = contentRevision)]
        pub fn content_revision(&self) -> f64 {
            self.0.content_revision() as f64
        }

        /// The blobs a change needs: none (an empty bundle); media are the host's assets.
        pub fn blobs(&mut self) -> Result<Vec<u8>, JsError> {
            self.0.blobs().map_err(error)
        }

        /// Takes a peer's blobs: only an empty bundle (changes carry none).
        #[wasm_bindgen(js_name = addBlobs)]
        pub fn add_blobs(&mut self, bytes: &[u8]) -> Result<(), JsError> {
            self.0.add_blobs(bytes).map_err(error)
        }

        /// The blobs newly needed since `since`: none, an empty bundle.
        #[wasm_bindgen(js_name = blobsSince)]
        pub fn blobs_since(&mut self, since: &[u8]) -> Result<Vec<u8>, JsError> {
            self.0.blobs_since(since).map_err(error)
        }

        /// Every asset the slide names, as JSON asset references `[{"asset", "mime"}]`: the editor keeps each in the
        /// host's store.
        pub fn assets(&self) -> String {
            self.0.assets().to_string()
        }

        /// See `SlideDocument::shown_assets`.
        #[wasm_bindgen(js_name = shownAssets)]
        pub fn shown_assets(&self) -> String {
            self.0.shown_assets().to_string()
        }

        /// The bytes of the asset `reference` names, when the slide holds them (else empty).
        #[wasm_bindgen(js_name = assetBytes)]
        pub fn asset_bytes(&self, reference: &str) -> Vec<u8> {
            self.0.asset_bytes(reference)
        }

        /// Those of [`WebDocument::assets`] the host's store needs: see
        /// `SlideDocument::assets_to_keep`.
        #[wasm_bindgen(js_name = assetsToKeep)]
        pub fn assets_to_keep(&self) -> String {
            self.0.assets_to_keep().to_string()
        }

        /// Hashes at most `most` bytes of the slide's media ahead of the first change; answers
        /// whether there is more. See `SlideDocument::hash_media`.
        #[wasm_bindgen(js_name = hashMedia)]
        pub fn hash_media(&self, most: usize) -> bool {
            self.0.hash_media(most)
        }

        /// The references of the assets the slide shows whose bytes the engine was not given, as
        /// JSON: the editor reads them from the host's store.
        #[wasm_bindgen(js_name = wantedAssets)]
        pub fn wanted_assets(&self) -> String {
            serde_json::to_string(&self.0.wanted_assets()).unwrap_or_else(|_| "[]".into())
        }

        /// Those of [`WebDocument::wanted_assets`] a file that holds its media would lack, as JSON.
        #[wasm_bindgen(js_name = lackingAssets)]
        pub fn lacking_assets(&self) -> String {
            serde_json::to_string(&self.0.lacking_assets()).unwrap_or_else(|_| "[]".into())
        }

        /// See `SlideDocument::unheld_assets`.
        #[wasm_bindgen(js_name = unheldAssets)]
        pub fn unheld_assets(&self) -> String {
            self.0.unheld_assets().to_string()
        }

        #[wasm_bindgen(js_name = unheldThreads)]
        pub fn unheld_threads(&self) -> String {
            serde_json::json!(self.0.unheld_threads()).to_string()
        }

        /// Gives the engine an asset's bytes read from the host's store; not an edit. Answers
        /// whether what the slide shows changed.
        #[wasm_bindgen(js_name = addAsset)]
        pub fn add_asset(&mut self, reference: &str, bytes: &[u8]) -> Result<bool, JsError> {
            self.0.add_asset(reference, bytes).map_err(error)
        }

        #[wasm_bindgen(js_name = kdmResets)]
        pub fn kdm_resets(&self) -> u32 {
            self.0.kdm_resets()
        }

        /// `model/describe` (the object model, `KitObjectModel 1.0`) as JSON text, through the
        /// change exchange `kition-slide` serves it with headless ([`crate::collab`]). A failure's
        /// message is the error's JSON (`{"code", "index", "message"}`).
        #[wasm_bindgen(js_name = modelDescribe)]
        pub fn model_describe(&mut self) -> Result<String, JsError> {
            kition_kit::session::model::Exchange::new()
                .describe(&mut self.0)
                .map(|answer| answer.to_string())
                .map_err(|failure| error(failure.to_json().to_string()))
        }

        /// `model/batch`: the request and the answer as JSON text, one undo step; a failure's
        /// message is the error's JSON (`{"code", "index", "message"}`).
        #[wasm_bindgen(js_name = modelBatch)]
        pub fn model_batch(&mut self, request: &str) -> Result<String, JsError> {
            let request: serde_json::Value = serde_json::from_str(request).map_err(|failure| {
                error(json!({ "code": "invalid-op", "index": null, "message": format!("the batch is not JSON: {failure}") }).to_string())
            })?;
            kition_kit::session::model::Exchange::new()
                .batch(&mut self.0, &request, false)
                .map(|answer| answer.to_string())
                .map_err(|failure| error(failure.to_json().to_string()))
        }

        /// A draft's changes taken in as one undo step, recorded with `origin` (`[kind, principal,
        /// label]`): `{"damage", "summary"}`. A refusal fails with the KDM's message.
        #[wasm_bindgen(js_name = mergeChanges)]
        pub fn merge_changes(&mut self, changes: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.merge_changes(changes, &origin).map(|answer| answer.to_string()).map_err(error)
        }

        /// What merging a draft's changes would change now, as `StateDiff` JSON; changes nothing.
        #[wasm_bindgen(js_name = compareChanges)]
        pub fn compare_changes(&self, changes: &[u8]) -> Result<String, JsError> {
            self.0.compare_changes(changes).map(|answer| answer.to_string()).map_err(error)
        }

        /// Writes the state a snapshot holds over the slide as one change of `origin`; answers
        /// the damage JSON.
        #[wasm_bindgen(js_name = restoreState)]
        pub fn restore_state(&mut self, snapshot: &[u8], origin: &str) -> Result<String, JsError> {
            let origin = origin_of(origin)?;
            self.0.restore_state(snapshot, &origin).map(|damage| serde_json::to_string(&damage).unwrap_or_else(|_| "null".to_owned())).map_err(error)
        }

        /// An agent's reply (JSON text) with its object ids named as the tool interface names them.
        #[wasm_bindgen(js_name = modelReply)]
        pub fn model_reply(&self, value: &str) -> Result<String, JsError> {
            self.0.model_reply(value).map_err(error)
        }

        /// What changed since the version `since` (a receipt): `{"changes": StateDiff}`, or
        /// `{"changes": null, "unavailable"}` when the KDM state's log does not hold it.
        #[wasm_bindgen(js_name = changesSince)]
        pub fn changes_since(&self, since: &[u8]) -> String {
            self.0.changes_since(since).to_string()
        }

        /// Opens a file with the KDM state a host stored for it (the Kit UI protocol's `kdm-state`
        /// capability); a KDM state that does not open is ignored and the file opens plainly.
        /// `fileUnchanged`: the file is as it was when the KDM state was stored, so the KDM state's
        /// comments (a commenter's among them) stay.
        #[wasm_bindgen(js_name = openWithKdmState)]
        pub fn open_with_kdm_state(
            name: &str,
            bytes: &[u8],
            snapshot: &[u8],
            blobs: &[u8],
            file_unchanged: Option<bool>,
        ) -> Result<WebDocument, JsError> {
            crate::SlideDocument::open_with_kdm_state_keeping(name, bytes, snapshot, blobs, file_unchanged == Some(true)).map(Self).map_err(error)
        }

        /// Whether the slide has made its KDM state yet (it makes one on the first shared
        /// edit).
        #[wasm_bindgen(getter, js_name = hasKdmState)]
        pub fn has_kdm_state(&self) -> bool {
            self.0.has_kdm_state()
        }

        /// The KDM state's own document id, for the Kit UI protocol's `kdmState/info` message.
        /// `undefined` before the slide has made a KDM state yet.
        #[wasm_bindgen(getter, js_name = docId)]
        pub fn doc_id(&self) -> Option<String> {
            self.0.doc_id()
        }
    }
}

/// The places in the slide's list of animations a command names: its `index`, or its `indices`.
fn animation_places(params: &Value) -> Vec<usize> {
    let place = |value: &Value| value.as_u64().and_then(|n| usize::try_from(n).ok());
    match params.get("index").filter(|value| !value.is_null()) {
        Some(one) => place(one).into_iter().collect(),
        None => params.get("indices").and_then(Value::as_array).into_iter().flatten().filter_map(place).collect(),
    }
}

#[cfg(test)]
mod table_tests;
/// A call's part as the slide it names: `{slide: n}` counted from 1, or `{slideId}`.
fn call_slide(part: &Value) -> Result<CallSlide, String> {
    let fields = part.as_object().filter(|fields| fields.len() == 1);
    match fields.and_then(|fields| fields.iter().next()) {
        Some((key, value)) if key == "slide" => {
            value.as_u64().map(CallSlide::Number).ok_or_else(|| format!("`part.slide` is {value}: a slide number, counted from 1"))
        }
        // A slide by its id as slide_inspect lists it (`agent.partIds`: `{id: "slide:<n>"}`).
        Some((key, value)) if key == "id" => cmd::slide_id_of(value)
            .filter(|_| value.is_string())
            .map(|id| CallSlide::Id(u64::from(id.0)))
            .ok_or_else(|| format!("`part.id` is {value}: a slide's id, \"slide:<n>\", as slide_inspect lists it")),
        Some((key, value)) if key == "slideId" => {
            value.as_u64().map(CallSlide::Id).ok_or_else(|| format!("`part.slideId` is {value}: a slide's id, as slide_inspect lists it"))
        }
        _ => Err(format!("`part` is {part}: this kit's parts are slides, named by their id, `{{id: \"slide:<n>\"}}` as slide_inspect lists it")),
    }
}

/// The parameter naming the slide a command's `ids` are on ([`SlideDocument::run_named`]).
pub(crate) const ON_SLIDE: &str = "onSlide";

/// The member of the editor state that keeps `SlideDocument::named_slide` between a call's steps.
const NAMED_SLIDE: &str = "namedSlide";

/// A comment's anchor as the guard reads it: where in the deck the slide is that `anchor.page` names
/// by its id, and the shape ids `anchor.ids` lists (`null` without them).
pub(crate) fn comment_anchor(deck: &SlideFile, params: &Value) -> (Option<usize>, Value) {
    let anchor = params.get("anchor").filter(|anchor| anchor.is_object());
    let page = anchor.and_then(|anchor| anchor.get("page")).and_then(cmd::slide_id_of).and_then(|id| deck.slide_index(id));
    let ids = anchor.and_then(|anchor| anchor.get("ids")).filter(|ids| !ids.is_null()).cloned().unwrap_or(Value::Null);
    (page, ids)
}

/// A command's parameter notation with `onSlide` added when it names shapes by `ids` or `id`
/// (slide, master, file, comment and view commands address slides, layouts, files and comment
/// threads, not shapes).
fn on_slide_param(command: &str, params: &str) -> String {
    let names_shapes = params.contains("ids") || ["{id", ", id"].iter().any(|start| params.contains(start));
    let other_kind = ["slide.", "master.", "file.", "comment.", "view."].iter().any(|group| command.starts_with(group));
    if !names_shapes || other_kind || params.contains(ON_SLIDE) {
        return params.to_owned();
    }
    // The parameters' own closing brace: a `→ {…}` result description may follow it.
    let mut depth = 0usize;
    let end = params.char_indices().find_map(|(at, c)| match c {
        '{' => {
            depth += 1;
            None
        }
        '}' if depth == 1 => Some(at),
        '}' => {
            depth = depth.saturating_sub(1);
            None
        }
        _ => None,
    });
    match end {
        Some(end) => format!("{}, {ON_SLIDE}?: int (the slide the ids are on, from 1){}", params[..end].trim_end(), &params[end..]),
        None => params.to_owned(),
    }
}

#[cfg(test)]
mod conformance;
#[cfg(test)]
mod tests;
