//! The Kition Slide engine façade.
//!
//! Every user-visible action is a command with a stable id (`slide.new`, `shape.insert`,
//! `text.insert`, `format.bold`…) and JSON parameters. The web editor (through `kition-slide-kit`)
//! and the headless `kition-slide` executable both go through [`Session::execute`]. Pointer tools reduce to commands too, so every
//! gesture is undoable and replayable.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod autofit;
mod beside;
pub mod cmd;
pub mod connect;
pub mod context;
pub mod design;
pub mod disk;
pub mod embedded_fonts;
pub mod fit;
pub mod guard;
pub mod ime;
pub mod kdm_bridge;
pub mod keys;
pub mod motion;
pub mod opened;
pub mod reach;
pub mod recovery;
pub mod sample;
mod saved;
pub mod sounds;
mod stored;
pub mod tools;

use std::sync::Arc;

use kition_slide_model::{ParagraphExt, Shape, ShapeId, Slide, SlideFile, SlideId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use cmd::{CommandInfo, CommandSpec, command_specs, find_command};
pub use context::{CallSlide, EditorState, ToolId};
pub use kdm_model::MemoryBlobs;
use kdm_model::kition_kit::kdm::UndoScope;
pub use kdm_model::kition_kit::kdm::{Origin, Version};
pub use kdm_model::kition_kit::session::Damage;
pub use kition_slide_geom as geom;
pub use kition_slide_media as media;
pub use kition_slide_model as model;
pub use kition_slide_render as render;
pub use tools::{Mods, PointerEvent, PointerKind, ToolKind};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("unknown command `{0}`")]
    UnknownCommand(String),
    #[error("command `{0}` is not available right now: {1}")]
    Disabled(String, String),
    #[error("invalid parameters for `{cmd}`: {msg}")]
    BadParams { cmd: String, msg: String },
    #[error("no active slide")]
    NoDocument,
    #[error("{0}")]
    Other(String),
    /// The file opens only with a password, and none was given.
    #[error("{0} is password-protected. It opens only with its password.")]
    PasswordRequired(String),
    /// The password given does not open the file.
    #[error("the password does not open {0}")]
    WrongPassword(String),
    #[error("internal error in `{0}` (the slide was kept as it was): {1}")]
    Internal(String, String),
}

impl From<kition_slide_model::ModelError> for EngineError {
    fn from(e: kition_slide_model::ModelError) -> Self {
        EngineError::Other(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, EngineError>;

/// Text being edited in place: a shape's body (or a table cell, or the slide's notes).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSel {
    pub shape: ShapeId,
    /// Selection anchor and caret: (paragraph, char).
    pub anchor: (usize, usize),
    pub caret: (usize, usize),
    /// Editing a table cell (row, col).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<(usize, usize)>,
    /// Editing the slide's speaker notes (shape is ignored).
    #[serde(default)]
    pub notes: bool,
}

impl TextSel {
    pub fn is_range(&self) -> bool {
        self.anchor != self.caret
    }
    pub fn ordered(&self) -> ((usize, usize), (usize, usize)) {
        if self.anchor <= self.caret { (self.anchor, self.caret) } else { (self.caret, self.anchor) }
    }
}

/// Which shape tree is being edited: slides (normal), or a master/layout (Slide Master view).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Target {
    #[default]
    Slides,
    Master {
        master: usize,
    },
    Layout {
        master: usize,
        layout: usize,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    /// Current slide index.
    pub slide: usize,
    /// Slides selected in the thumbnail pane / sorter (includes the current one when non-empty).
    pub slides: Vec<SlideId>,
    /// Selected shapes on the current slide (top-level or inside groups).
    pub shapes: Vec<ShapeId>,
    pub text: Option<TextSel>,
    /// Selected table cells: (table, (r0, c0), (r1, c1)).
    pub cells: Option<(ShapeId, (usize, usize), (usize, usize))>,
    pub target: Target,
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub label: String,
    pub doc: Arc<SlideFile>,
    pub selection: Selection,
    /// Names the edit ([`next_edit`]): the KDM state steps written for it are known by it.
    pub id: u64,
    /// The number of the step ([`DocState::undo_step`]), given when it is made: higher than those
    /// before it, and never given again. A redo makes the step anew. 0 while it waits to be redone.
    pub number: u64,
    /// How many of the document's KDM state undo steps are this step's ([`kdm_bridge`]): 0 while
    /// the document has no KDM state, or none that holds the step.
    pub steps: u32,
    /// The edit changed nothing the KDM state keeps, which so holds no step of it: taking the step
    /// leaves the document as it is.
    pub(crate) idle: bool,
    /// The step is an agent's (its undo scope, KitModel 1.1 M12a): the person's undo and redo
    /// leave it, the agent's take it (engine contract 2 E14a).
    pub agent: bool,
    /// The earlier steps that are one with this one, the oldest first: the others agreed to them all
    /// at once, and the KDM state then holds one step. An undo takes that; when this step alone is
    /// taken back ([`DocState::take_back_step`]) they are steps of their own again.
    pub(crate) within: Vec<HistoryEntry>,
}

impl HistoryEntry {
    /// Gives `f` the document of the step, and of those within it.
    pub(crate) fn each_doc(&mut self, f: &mut dyn FnMut(&mut Arc<SlideFile>)) {
        f(&mut self.doc);
        for step in &mut self.within {
            step.each_doc(f);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct History {
    pub undo: Vec<HistoryEntry>,
    pub redo: Vec<HistoryEntry>,
    pub limit: usize,
    /// How many steps [`History::push`] ever pushed (only grows): the KDM bridge finds the steps
    /// a command pushed by it, since at the limit a push leaves the stack's length unchanged.
    pub pushed: u64,
    /// The commands running now are an agent's ([`Session::set_origin`]): the steps they push are
    /// the agent's.
    pub agent: bool,
    /// The redo steps [`History::push`] took off since the bridge last looked: they are to be
    /// redone after all when what was pushed changed nothing.
    pub(crate) cleared: Vec<HistoryEntry>,
}

/// The number of a new edit ([`HistoryEntry::id`]); 0 is none.
pub(crate) fn next_edit() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Counts the KDM state steps each history step of one scope in `stack` holds, `steps` being the
/// edits of the KDM state's steps, the next to take first. A step belongs to its newest edit
/// that is in the history; one of no edit there to the history step under it. A history step with
/// none left is gone, and with it those under the last that has one: taking it would change nothing;
/// one whose step is a later one's now is kept in that ([`HistoryEntry::within`]).
/// One that never had any ([`HistoryEntry::idle`]) stays. Answers how many steps `gesture`, the edit
/// under way that is not in the history yet, has on top of them.
fn count_steps(stack: &mut Vec<HistoryEntry>, agent: bool, steps: &[Vec<u64>], gesture: Option<u64>) -> u32 {
    let mut mine: Vec<&mut HistoryEntry> = stack.iter_mut().rev().filter(|entry| entry.agent == agent).collect();
    for entry in &mut mine {
        entry.steps = 0;
    }
    let (mut under_way, mut loose, mut top) = (0u32, 0u32, None);
    // The edits of each step that is another's, the newest one's.
    let mut joined: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
    for edits in steps {
        let from = top.unwrap_or(0);
        let holder = edits.iter().find_map(|edit| mine.iter().skip(from).position(|entry| entry.id == *edit)).map(|at| at + from);
        if let Some(at) = holder
            && let Some(entry) = mine.get_mut(at)
        {
            entry.steps = entry.steps.saturating_add(std::mem::take(&mut loose)).saturating_add(1);
            joined.extend(edits.iter().filter(|edit| **edit != entry.id).map(|edit| (*edit, entry.id)));
            top = Some(at);
        } else if top.is_none() && gesture.is_some_and(|gesture| edits.contains(&gesture)) {
            under_way = under_way.saturating_add(std::mem::take(&mut loose)).saturating_add(1);
        } else {
            loose = loose.saturating_add(1);
        }
    }
    for entry in &mut mine {
        entry.idle &= entry.steps == 0;
    }
    let lost = mine.iter().any(|entry| entry.steps == 0 && !entry.idle);
    let within: Vec<HistoryEntry> =
        stack.iter().filter(|e| e.agent == agent && e.steps == 0 && !e.idle && joined.contains_key(&e.id)).cloned().collect();
    for entry in within {
        if let Some(holder) = stack.iter_mut().find(|held| joined.get(&entry.id) == Some(&held.id))
            && holder.within.iter().all(|held| held.id != entry.id)
        {
            holder.within.push(entry);
        }
    }
    let last = stack.iter().position(|entry| entry.agent == agent && entry.steps > 0).unwrap_or(stack.len());
    let mut at = 0;
    stack.retain(|entry| {
        at += 1;
        entry.agent != agent || entry.steps > 0 || (entry.idle && (!lost || at > last))
    });
    under_way
}

impl History {
    /// Pushes a new undo step of the scope running now (clearing that scope's redo steps, as the
    /// KDM state does; dropping the oldest past the limit).
    pub fn push(&mut self, mut entry: HistoryEntry) {
        entry.agent = self.agent;
        entry.number = next_edit();
        let agent = self.agent;
        self.undo.push(entry);
        let (cleared, kept) = std::mem::take(&mut self.redo).into_iter().partition(|e| e.agent == agent);
        self.redo = kept;
        self.cleared.extend(cleared);
        self.pushed = self.pushed.saturating_add(1);
        let excess = self.undo.len().saturating_sub(self.limit.max(1));
        self.undo.drain(..excess);
    }

    /// The undo stack's indexes of the steps pushed since [`History::pushed`] was `mark` that are
    /// still on it (the newest ones).
    pub(crate) fn pushed_since(&self, mark: u64) -> std::ops::Range<usize> {
        let new = usize::try_from(self.pushed.saturating_sub(mark)).unwrap_or(usize::MAX);
        let len = self.undo.len();
        len.saturating_sub(new)..len
    }

    /// Makes the history of one scope that of the KDM state, whose undo and redo steps hold changes
    /// of the edits `undo` and `redo` ([`kdm_model::SlideSession::edits_in`]), as [`count_steps`]
    /// says; answers the undo steps of `gesture`.
    pub(crate) fn follow_kdm(&mut self, agent: bool, (undo, redo): (&[Vec<u64>], &[Vec<u64>]), gesture: Option<u64>) -> u32 {
        count_steps(&mut self.redo, agent, redo, None);
        if redo.is_empty() {
            self.redo.retain(|entry| entry.agent != agent);
        }
        count_steps(&mut self.undo, agent, undo, gesture)
    }
}

/// A live pointer interaction: the document before it began (one undo step at the end).
#[derive(Clone, Debug)]
pub struct Interaction {
    /// Names the edit: the history step it ends as has it ([`HistoryEntry::id`]).
    pub id: u64,
    pub label: String,
    pub doc: Arc<SlideFile>,
    pub selection: Selection,
    /// Who began it (the person at the pointer): what it changed so far is written as theirs
    /// when another's edit comes in before it ends ([`kdm_bridge`]).
    pub origin: Origin,
    /// Another's edit came in since it began: `doc` lacks it, so taking the gesture back is not
    /// going back to `doc` ([`DocState::cancel_interaction`]).
    pub(crate) followed: bool,
}

impl Interaction {
    /// The undo step it is once it is over.
    pub(crate) fn into_step(self) -> HistoryEntry {
        let Self { id, label, doc, selection, .. } = self;
        HistoryEntry { label, doc, selection, id, number: 0, steps: 0, idle: false, agent: false, within: Vec::new() }
    }
}

#[derive(Debug)]
pub struct DocState {
    pub doc: Arc<SlideFile>,
    pub selection: Selection,
    pub history: History,
    pub path: Option<String>,
    pub revision: u64,
    /// What the presentation's file holds ([`saved`]).
    pub saved_doc: Arc<SlideFile>,
    saves: saved::Saves,
    pub interaction: Option<Interaction>,
    pub uid: u64,
    pub title: String,
    /// The document's KDM state and what it last saw ([`kdm_bridge`]).
    pub(crate) link: kdm_bridge::Link,
    /// The run of typing, deleting or nudging under way ([`keys`]): the person's next keystroke
    /// of the same kind joins its undo step. Session state, never written.
    pub(crate) run: Option<keys::EditRun>,
    /// Where the caret of each shape's text last was: typing on the selected shape
    /// goes on there. Session state, never written.
    pub(crate) carets: std::collections::HashMap<ShapeId, (usize, usize)>,
    /// What an input method is composing in the text being edited ([`ime`]). Session state, never
    /// written.
    pub(crate) preedit: Option<ime::Preedit>,
    /// The entries the `.kslide` file the slides were opened from had that this build does not
    /// know, written back with them.
    pub kslide_extra: saved::Entries,
    /// The password the file the slides were opened from opens with, which its saves are encrypted with
    /// ([`cmd::file::locked`]); `None` for a file anybody opens.
    pub password: Option<kition_office_core::encryption::Password>,
    /// The PowerPoint file the slides were opened from, for a save over it ([`opened`]).
    pub opened: opened::Opened,
}

static NEXT_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl DocState {
    pub fn new(mut doc: SlideFile, path: Option<String>, title: String) -> Self {
        doc.fill_comment_ids(&mut cmd::review::new_comment_id);
        embedded_fonts::register(&doc);
        let doc = Arc::new(doc);
        DocState {
            link: kdm_bridge::Link::new(&doc),
            saved_doc: doc.clone(),
            saves: saved::Saves::default(),
            doc,
            selection: Selection::default(),
            history: History { limit: 500, ..Default::default() },
            path,
            revision: 1,
            interaction: None,
            run: None,
            carets: std::collections::HashMap::new(),
            preedit: None,
            kslide_extra: saved::Entries::default(),
            password: None,
            opened: opened::Opened::default(),
            uid: NEXT_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            title,
        }
    }
    pub fn title(&self) -> String {
        self.path.as_deref().map(cmd::file::document_stem).unwrap_or(&self.title).to_owned()
    }
    pub fn current_slide(&self) -> Option<&Slide> {
        self.doc.slides.get(self.selection.slide).map(|s| s.as_ref())
    }
    /// Shapes of the edited tree (current slide, or the master/layout in Slide Master view).
    pub fn shapes(&self) -> &[Shape] {
        shapes_of(&self.doc, &self.selection)
    }
    /// Whether an input method is composing in the text being edited.
    pub fn composing(&self) -> bool {
        self.preedit.is_some()
    }

    pub fn shape(&self, id: ShapeId) -> Option<&Shape> {
        kition_slide_model::find_shape(self.shapes(), id)
    }
    pub fn selected_shapes(&self) -> Vec<&Shape> {
        self.selection.shapes.iter().filter_map(|id| self.shape(*id)).collect()
    }

    /// The selected shape whose text tells how the selection is formatted: the first that takes text,
    /// else the first.
    pub fn text_lead(&self) -> Option<&Shape> {
        let shapes = self.selected_shapes();
        shapes.iter().find(|sh| sh.takes_text()).or(shapes.first()).copied()
    }

    /// The one selected shape typing goes into while no text is edited: a shape that holds text
    /// (not a line, a picture, a table, a chart, a group or media).
    pub fn typing_target(&self) -> Option<ShapeId> {
        if self.selection.text.is_some() {
            return None;
        }
        let [id] = self.selection.shapes.as_slice() else { return None };
        self.shape(*id).filter(|sh| matches!(sh.kind, kition_slide_model::ShapeKind::Shape) && !sh.is_line()).map(|sh| sh.id)
    }

    /// Where the caret of shape `id`'s text last was, if it was edited and the place is still in
    /// its text.
    pub fn last_caret(&self, id: ShapeId) -> Option<(usize, usize)> {
        let (para, ch) = *self.carets.get(&id)?;
        let body = self.shape(id)?.text.as_ref()?;
        let len = body.paragraphs.get(para)?.char_len();
        Some((para, ch.min(len)))
    }
}

/// The edited shape tree: the current slide's, or the master's or layout's in Slide Master view.
pub fn shapes_of<'a>(doc: &'a SlideFile, sel: &Selection) -> &'a [Shape] {
    match sel.target {
        Target::Slides => doc.slides.get(sel.slide).map(|s| s.shapes.as_slice()).unwrap_or(&[]),
        Target::Master { master } => doc.masters.get(master).map(|m| m.shapes.as_slice()).unwrap_or(&[]),
        Target::Layout { master, layout } => doc.masters.get(master).and_then(|m| m.layouts.get(layout)).map(|l| l.shapes.as_slice()).unwrap_or(&[]),
    }
}

/// Mutable access to the edited shape tree of a slide.
pub fn shapes_mut<'a>(doc: &'a mut SlideFile, sel: &Selection) -> Option<&'a mut Vec<Shape>> {
    match sel.target {
        Target::Slides => doc.slides.get_mut(sel.slide).map(|s| &mut Arc::make_mut(s).shapes),
        Target::Master { master } => doc.masters.get_mut(master).map(|m| &mut Arc::make_mut(m).shapes),
        Target::Layout { master, layout } => {
            doc.masters.get_mut(master).and_then(|m| Arc::make_mut(m).layouts.get_mut(layout)).map(|l| &mut l.shapes)
        }
    }
}

/// Engine preferences (the UI keeps its own).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub snap_to_grid: bool,
    pub grid_spacing: f64,
    pub smart_guides: bool,
    /// Cmd+D / Paste offset, across and down (10 pt).
    pub duplicate_offset: f64,
    pub autocorrect: bool,
    pub smart_quotes: bool,
    pub undo_limit: usize,
    /// Minutes between AutoRecover saves of unsaved slides.
    pub recovery_minutes: f64,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            snap_to_grid: true,
            grid_spacing: 6.0,
            smart_guides: true,
            duplicate_offset: 10.0,
            autocorrect: true,
            smart_quotes: true,
            undo_limit: 500,
            recovery_minutes: 1.0,
        }
    }
}

/// Things a command or tool asks the UI to do (open a dialog, show a pane, start the show…).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UiRequest {
    Dialog {
        id: String,
        params: Value,
    },
    Pane {
        id: String,
    },
    StartShow {
        from: usize,
    },
    Message {
        text: String,
    },
    PickFile {
        purpose: String,
    },
    /// Media playback for the UI host (`media.play` / `pause` / `stop` / `seek`): `action` is
    /// `play`, `pause`, `toggle`, `stop` or `seek`; `ms` the media time to start from / seek to.
    Media {
        action: String,
        shape: ShapeId,
        ms: Option<u64>,
    },
}

/// Playback state of a media shape as the UI host reports it (see [`Session::media_status`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStatus {
    /// `loading`, `playing`, `paused` or `ended`.
    pub state: String,
    /// Where playback is, in milliseconds from the start.
    #[serde(rename = "position")]
    pub position_ms: u64,
    /// Milliseconds.
    #[serde(rename = "duration")]
    pub duration_ms: u64,
    /// Why the media is silent / blank, when it can't be decoded.
    pub error: Option<String>,
}

/// Clipboard contents copied within the app.
#[derive(Clone, Debug, Default)]
pub struct Clipboard {
    pub shapes: Vec<Shape>,
    /// The animations of the copied shapes and of what is in them, and the slide they played on.
    pub animations: Vec<kition_slide_model::Animation>,
    pub played_on: Option<SlideId>,
    pub slides: Vec<Slide>,
    /// Media the copied shapes/slides, and the parts below, reference.
    pub media: Vec<kition_slide_model::MediaItem>,
    /// The parts the notes pages of the copied slides name.
    pub parts: Vec<kition_slide_model::KeptPart>,
    /// The document they were copied in (`DocState::uid`), whose media ids they name.
    pub uid: u64,
    /// They were cut from it: slides pasted there again take their comment threads back.
    pub cut: bool,
    pub text: Option<kition_slide_model::TextBody>,
    pub plain: String,
    /// How many times the shapes were pasted (each paste offsets further).
    pub pastes: u32,
}

/// The person's last Duplicate: the shapes copied and their copies. Duplicating the
/// copies again (still selected as they were made) offsets the next copies as far from them as the
/// copies are from what they were copied from, wherever the person moved them meanwhile.
#[derive(Clone, Debug, Default)]
pub struct Duplicated {
    pub uid: u64,
    pub from: Vec<ShapeId>,
    pub copies: Vec<ShapeId>,
}

pub struct Session {
    docs: Vec<DocState>,
    active: Option<usize>,
    pub prefs: Prefs,
    pub clipboard: Clipboard,
    /// The person's last Duplicate, whose offset the next one repeats ([`Duplicated`]).
    pub duplicated: Option<Duplicated>,
    pub ui_requests: Vec<UiRequest>,
    pub tool: tools::ToolState,
    pub(crate) untitled: u32,
    /// Format Painter: copied shape/text formatting and whether it stays on (double-click).
    pub painter: Option<(cmd::format::Painted, bool)>,
    /// Animation Painter: copied shape animations and whether it stays on (double-click).
    pub anim_painter: Option<(Vec<kition_slide_model::anim::Animation>, bool)>,
    /// Set as Default Shape: the look new shapes get.
    pub default_look: Option<cmd::format::Painted>,
    /// Nesting of commands run by commands: only the outermost one is an undo step.
    depth: u32,
    /// Crash-recovery folder (the app sets it; saving or closing a slide removes its entry).
    pub recovery_dir: Option<std::path::PathBuf>,
    /// Media playback state, written by the UI host every frame (empty without a host).
    pub media_status: std::collections::HashMap<ShapeId, MediaStatus>,
    /// Animated GIF pictures paused with `media.gifPlay` (the others play).
    pub gif_paused: std::collections::HashSet<ShapeId>,
    /// Who the commands act for on the KDM states ([`kdm_bridge`]); `None`: the local person.
    origin: Option<Origin>,
    /// Set when the person may only comment (the Kit UI protocol's `document.comments` for a
    /// commenter): their principal id. Every command that edits the slide is refused but
    /// the `comment.*` ones (and undo and redo of their own steps), which write as that person,
    /// and the KDM state takes only comment changes. Set it with [`Session::set_comment_only`].
    pub(crate) comment_only: Option<String>,
    /// Who the person is (their principal id and display name, the host's `document.comments`):
    /// the author of the comments they write, whatever a command names (decision D5). An agent and a
    /// host's step are who their origin says.
    /// Set it with [`Session::set_identity`].
    pub(crate) identity: Option<(String, String)>,
    /// The person may not even comment (the comment role `view`, KitCommon CM-C12): every comment
    /// write is refused. Set it with [`Session::set_comment_view`].
    pub(crate) comment_view: bool,
    /// The person's display name as the editor gives it (`document.comments.name`,
    /// `setCommentName`): a comment read from a file, its author only a name, is theirs under it
    /// when [`Session::identity`] gives no name. Set it with [`Session::set_comment_name`].
    pub(crate) comment_name: Option<String>,
    /// A host owns every file (Kition's headless kit): no file is read or written by path
    /// ([`Session::set_host_files_only`]).
    host_files_only: bool,
    /// What reads a picture or media file named by path then ([`Session::set_host_reader`]).
    host_read: Option<disk::HostRead>,
    /// The files an export made that the host has not taken yet (engine contract E16):
    /// `file.export` without `path` of several pictures keeps them here ([`Session::take_output`]).
    pub outputs: kdm_model::kition_kit::outputs::Outputs,
    /// Whether the comments are shown (`view.comments`): a view of the session, never written.
    pub comments_shown: bool,
    /// How many times another writer's ordered batch removed the text being edited here
    /// ([`Session::import_changes`] in live editing): the editor tells the person each time.
    pub removed_edits: u64,
    /// A copy that only plans which objects an edit would change ([`Session::planning_copy`]):
    /// it never writes a KDM state.
    pub(crate) planning: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        guard::install_panic_hook();
        Session {
            docs: vec![],
            active: None,
            prefs: Prefs::default(),
            clipboard: Clipboard::default(),
            duplicated: None,
            ui_requests: vec![],
            tool: tools::ToolState::default(),
            untitled: 0,
            default_look: None,
            painter: None,
            anim_painter: None,
            depth: 0,
            recovery_dir: None,
            media_status: Default::default(),
            gif_paused: Default::default(),
            origin: None,
            comment_only: None,
            identity: None,
            comment_view: false,
            comment_name: None,
            host_files_only: false,
            host_read: None,
            outputs: Default::default(),
            comments_shown: false,
            removed_edits: 0,
            planning: false,
        }
    }
    /// A copy of the active document and the person's state around it (selection, gesture under
    /// way, typing run, clipboard, tool, painters), for running an edit only to see which objects
    /// it would change (the leases an edit needs in live editing): it shares the slides with this
    /// session until it changes them, has no history and never writes a KDM state.
    pub fn planning_copy(&self) -> Result<Session> {
        let st = self.doc()?;
        let mut copy = Session::new();
        copy.prefs = self.prefs.clone();
        copy.clipboard = self.clipboard.clone();
        copy.duplicated = self.duplicated.clone();
        copy.tool = self.tool.clone();
        copy.painter = self.painter.clone();
        copy.anim_painter = self.anim_painter.clone();
        copy.default_look = self.default_look.clone();
        copy.media_status = self.media_status.clone();
        copy.gif_paused = self.gif_paused.clone();
        copy.origin = self.origin.clone();
        copy.comment_only = self.comment_only.clone();
        copy.identity = self.identity.clone();
        copy.comment_view = self.comment_view;
        copy.comment_name = self.comment_name.clone();
        copy.host_files_only = true;
        copy.host_read = self.host_read;
        copy.comments_shown = self.comments_shown;
        copy.planning = true;
        copy.docs.push(DocState {
            doc: st.doc.clone(),
            selection: st.selection.clone(),
            history: History { limit: st.history.limit, ..History::default() },
            path: st.path.clone(),
            revision: st.revision,
            saved_doc: st.saved_doc.clone(),
            saves: st.saves.clone(),
            interaction: st.interaction.clone(),
            uid: st.uid,
            title: st.title.clone(),
            link: kdm_bridge::Link::new(&st.doc),
            run: st.run.clone(),
            carets: st.carets.clone(),
            preedit: st.preedit.clone(),
            kslide_extra: st.kslide_extra.clone(),
            password: st.password.clone(),
            opened: opened::Opened::default(),
        });
        copy.active = Some(0);
        Ok(copy)
    }

    /// A session with one new slide open.
    pub fn with_new() -> Self {
        let mut s = Self::new();
        let _ = s.execute("file.new", &Value::Null);
        s
    }
    pub fn documents(&self) -> &[DocState] {
        &self.docs
    }
    pub fn active_index(&self) -> Option<usize> {
        self.active
    }
    pub fn active(&self) -> Option<&DocState> {
        self.active.and_then(|i| self.docs.get(i))
    }
    pub fn active_mut(&mut self) -> Option<&mut DocState> {
        self.active.and_then(|i| self.docs.get_mut(i))
    }
    pub fn doc(&self) -> Result<&DocState> {
        self.active().ok_or(EngineError::NoDocument)
    }
    pub fn doc_mut(&mut self) -> Result<&mut DocState> {
        self.active_mut().ok_or(EngineError::NoDocument)
    }
    pub fn set_active(&mut self, i: usize) {
        if i < self.docs.len() {
            self.active = Some(i);
        }
    }
    pub fn add_document(&mut self, mut d: DocState) -> usize {
        d.link.comment_only = self.comment_only.is_some();
        self.docs.push(d);
        self.active = Some(self.docs.len() - 1);
        self.docs.len() - 1
    }
    pub fn close_document(&mut self, i: usize) {
        if i < self.docs.len() {
            let d = self.docs.remove(i);
            if let Some(dir) = &self.recovery_dir {
                recovery::discard(dir, d.uid);
            }
            self.active = if self.docs.is_empty() { None } else { Some(i.min(self.docs.len() - 1)) };
        }
    }
    /// The next chunk of output `id` an export made, at most `max` bytes (all that is left when
    /// `None`); the call that takes its last byte forgets it (engine contract E16).
    pub fn take_output(&mut self, id: &str, max: Option<usize>) -> std::result::Result<Vec<u8>, String> {
        self.outputs.take(id, max)
    }
    pub fn next_untitled(&mut self) -> String {
        self.untitled += 1;
        format!("SlideFile{}", self.untitled)
    }

    /// Run command `id`. A panic inside it becomes [`EngineError::Internal`] and leaves the
    /// slide as it was.
    /// Afterwards (at the top level) what it changed is written to the document's KDM state.
    pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value> {
        let before = (self.depth == 0).then(|| self.edit_mark()).flatten();
        let r = self.guarded(id, |s| s.execute_unguarded(id, params));
        self.sync_all_kdm();
        if let Some(before) = before
            && let Some(refused) = self.refuse_unheld_edit(id, before)
        {
            return Err(refused);
        }
        if self.depth == 0 {
            self.drop_left_box();
        }
        // A new drawing object's KitDrawing id is its KDM state object, made by the write above.
        if id == "drawing.insert"
            && self.depth == 0
            && let (Ok(v), Some(st)) = (&r, self.active())
        {
            return Ok(cmd::drawing::insert_result(st, v.clone()));
        }
        r
    }

    fn execute_unguarded(&mut self, id: &str, params: &Value) -> Result<Value> {
        let spec = find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.into()))?;
        if self.comment_only.is_some() && self.depth == 0 && !cmd::review::comment_only_allows(spec, params) {
            return Err(EngineError::Other(format!("`{id}` is not allowed: this person may only comment (read-only)")));
        }
        // The comment role `view` (KitCommon CM-C12): not even a comment is written.
        if self.comment_view && self.depth == 0 && id.starts_with("comment.") && spec.undoable {
            return Err(EngineError::Other(format!("read-only: `{id}` changes comments, and this presentation is open to view only")));
        }
        // Formatting acts on the selection; named shapes (`ids`/`id`) are selected for the command
        // only, so an agent formats a shape's text in one step, and the selection is as it was
        // afterwards, whether the command ran or failed.
        if self.depth == 0 && takes_named_selection(id) && (params.get("ids").is_some() || params.get("id").is_some()) {
            let kept = self.active().map(|d| d.selection.clone());
            let r = self.select_named(id, params).and_then(|()| self.run_spec(spec, id, params));
            if let (Some(kept), Some(st)) = (kept, self.active_mut()) {
                st.selection = kept;
                clamp_selection(st);
            }
            return r;
        }
        self.run_spec(spec, id, params)
    }

    /// Selects the shapes a formatting command names (`ids` or `id`) on the slide being edited.
    fn select_named(&mut self, id: &str, params: &Value) -> Result<()> {
        let ids = params.get("ids").cloned().unwrap_or_else(|| Value::Array(vec![params["id"].clone()]));
        // The ids as other shape commands take them (numbers, number strings, the KitDrawing
        // ids drawing.insert answers; cmd::targets_for): edit.select reads numbers only, so
        // "24" and a KitDrawing id selected nothing and were said to be on another slide.
        let elsewhere = |s: &Self| {
            let slide = s.active().map_or(0, |d| d.selection.slide) + 1;
            EngineError::Other(format!(
                "`{id}`: none of the shapes {ids} is on the slide being edited (slide {slide}, counted from 1); go to their slide first: name it with `onSlide` (from 1), or with the run step's `at.part`"
            ))
        };
        let numbers: Vec<u32> = match cmd::targets_for(self, params, id) {
            Ok(found) => found.into_iter().map(|s| s.0).collect(),
            Err(_) => return Err(elsewhere(self)),
        };
        self.execute_unguarded("edit.select", &serde_json::json!({ "ids": numbers }))?;
        if self.active().is_some_and(|d| d.selection.shapes.is_empty()) {
            return Err(elsewhere(self));
        }
        Ok(())
    }

    fn run_spec(&mut self, spec: &'static CommandSpec, id: &str, params: &Value) -> Result<Value> {
        if let Err(e) = (spec.enabled)(self) {
            let named = (e == cmd::NOTHING_SELECTED || e == cmd::SELECT_TWO || e == cmd::SELECT_TEXT_OR_SHAPE)
                && (params.get("ids").is_some() || params.get("id").is_some() || cmd::animation::names_animations(id, params));
            if !named {
                return Err(EngineError::Disabled(id.into(), with_remedy(e)));
            }
        }
        let outer = self.depth == 0;
        // A gesture changes the slides through [`Session::edit`]: a command while one is under way is
        // no part of it. Where it is of another undo scope (an agent's command while the person drags,
        // or a host's, which is nobody's to undo), the gesture so far is written as its own first, and
        // stays its own; the edit is a step of its own scope. One of the gesture's scope becomes a
        // step under it ([`DocState::step_under_gesture`]).
        let origin = self.origin();
        let gesture = self.active().filter(|_| outer && spec.undoable).and_then(|d| d.interaction.as_ref());
        let beside = gesture.is_some_and(|i| UndoScope::of(i.origin.kind) != UndoScope::of(origin.kind));
        let under = gesture.is_some() && !beside && !self.planning;
        if beside
            && let Some(st) = self.active_mut()
            && let Some(origin) = st.interaction.as_ref().map(|i| i.origin.clone())
        {
            st.sync_kdm(&origin, true);
            st.follow_gesture();
        }
        let before = self.active().map(|d| (d.uid, d.doc.clone(), d.selection.clone()));
        self.depth += 1;
        let r = (spec.run)(self, params);
        self.depth -= 1;
        let r = r?;
        if let Some(st) = self.active_mut() {
            clamp_selection(st);
        }
        // A command that changed the document or the selection ends a run of typing or nudges
        // (`keys::EditRun`), unless it is the run's own next keystroke; one that only reads leaves
        // it.
        if outer
            && let (Some((uid, old, sel)), Some(st)) = (&before, self.active_mut())
            && st.uid == *uid
            && !st.link.join
            && (!Arc::ptr_eq(old, &st.doc) || *sel != st.selection)
        {
            st.run = None;
        }
        if let (Some((uid, old, sel)), Some(st)) = (before, self.active_mut())
            && st.uid == uid
            && !Arc::ptr_eq(&old, &st.doc)
            && (st.interaction.is_none() || beside || under)
            && spec.undoable
            && outer
            && !st.link.join
        {
            let step = HistoryEntry {
                label: spec.label.to_string(),
                doc: old.clone(),
                selection: sel,
                id: next_edit(),
                number: 0,
                steps: 0,
                idle: false,
                agent: false,
                within: Vec::new(),
            };
            if under && st.interaction.is_some() {
                st.step_under_gesture(&old, step, &origin);
            } else {
                push_undo(st, step);
            }
        }
        Ok(r)
    }

    pub fn commands(&self) -> Vec<CommandInfo> {
        command_specs().iter().map(|c| c.info(self)).collect()
    }

    /// Mutate the active slide (copy-on-write) and bump the revision.
    pub fn edit<T>(&mut self, f: impl FnOnce(&mut SlideFile, &mut Selection) -> Result<T>) -> Result<T> {
        let comment_only = self.comment_only.is_some();
        let st = self.doc_mut()?;
        let mut doc = (*st.doc).clone();
        let mut sel = st.selection.clone();
        let r = f(&mut doc, &mut sel)?;
        // A person who may only comment changes comment threads and nothing else, whatever asks
        // (a command, the pointer, a key): they select shapes and text as anyone does, and what
        // they would change otherwise is refused before it shows.
        if comment_only && !only_comments_changed(&st.doc, &doc) {
            return Err(EngineError::Other("this person may only comment (read-only): the slides stay as they are".into()));
        }
        // The comment threads on what the edit changed follow it.
        cmd::review::follow_edit(&st.doc, &mut doc);
        // A font the edit embedded draws the text laid out below.
        embedded_fonts::register(&doc);
        cmd::arrange::refit_groups(&st.doc, &mut doc, &sel);
        connect::reroute(&mut doc, &sel, &st.doc);
        // What the file stores (`stored`) before the layout reads it. A slide the refit changed
        // that this command did not (one inheriting from a changed layout) is settled after it,
        // and refit again when that changed what the refit read.
        stored::settle(&mut doc, Some(&st.doc));
        autofit::invalidate(&mut doc, &st.doc);
        if stored::settle(&mut doc, Some(&st.doc)) {
            autofit::invalidate(&mut doc, &st.doc);
            stored::settle(&mut doc, Some(&st.doc));
        }
        st.doc = Arc::new(doc);
        st.selection = sel;
        st.revision += 1;
        Ok(r)
    }

    /// Change only the selection (no undo step).
    pub fn select(&mut self, f: impl FnOnce(&SlideFile, &mut Selection)) -> Result<()> {
        let st = self.doc_mut()?;
        let doc = st.doc.clone();
        f(&doc, &mut st.selection);
        clamp_selection(st);
        st.revision += 1;
        Ok(())
    }
}

/// Whether `after` differs from `before` only in the slides' comment threads.
fn only_comments_changed(before: &SlideFile, after: &SlideFile) -> bool {
    if before.slides.len() != after.slides.len() {
        return false;
    }
    let mut probe = after.clone();
    probe.orphans.clone_from(&before.orphans);
    for (made, was) in probe.slides.iter_mut().zip(&before.slides) {
        if Arc::ptr_eq(made, was) {
            continue;
        }
        if made.id != was.id {
            return false;
        }
        let mut same = (**made).clone();
        same.comments = was.comments.clone();
        if same != **was {
            return false;
        }
        *made = was.clone();
    }
    probe == *before
}

/// Keep the selection pointing at things that exist.
pub(crate) fn clamp_selection(st: &mut DocState) {
    let n = st.doc.slides.len();
    if n == 0 {
        st.selection.slide = 0;
    } else if st.selection.slide >= n {
        st.selection.slide = n - 1;
    }
    let ids: Vec<ShapeId> = st.selection.shapes.iter().copied().filter(|id| st.shape(*id).is_some()).collect();
    st.selection.shapes = ids;
    if let Some(t) = &st.selection.text
        && !t.notes
        && st.shape(t.shape).is_none()
    {
        st.selection.text = None;
    }
    // The caret of the text being edited, for typing on its shape later.
    if let Some(t) = &st.selection.text
        && !t.notes
        && t.cell.is_none()
    {
        st.carets.insert(t.shape, t.caret);
    }
    let slides: Vec<SlideId> = st.selection.slides.iter().copied().filter(|id| st.doc.slide(*id).is_some()).collect();
    st.selection.slides = slides;
    match st.selection.target {
        Target::Master { master } if master >= st.doc.masters.len() => st.selection.target = Target::Slides,
        Target::Layout { master, layout } if st.doc.masters.get(master).is_none_or(|m| layout >= m.layouts.len()) => {
            st.selection.target = Target::Slides
        }
        _ => {}
    }
}

pub(crate) fn push_undo(st: &mut DocState, e: HistoryEntry) {
    st.history.push(e);
}

#[cfg(test)]
mod tests;

/// Formatting commands that act on the selection and accept named shapes instead (`ids`).
pub fn takes_named_selection(id: &str) -> bool {
    id.starts_with("format.") && !matches!(id, "format.painterApply" | "format.state" | "format.painter")
}

/// A disabled command's reason, with what the agent can do about it.
fn with_remedy(reason: String) -> String {
    let hint = match reason.as_str() {
        "no text insertion point" => {
            " (to format whole shapes, pass their `ids` to the format command, or select them with edit.select {ids}; text.edit {id} puts the insertion point in a text box)"
        }
        cmd::SELECT_TEXT_OR_SHAPE | cmd::NOTHING_SELECTED => " (pass the shapes' `ids` to the command, or select them first with edit.select {ids})",
        _ => "",
    };
    format!("{reason}{hint}")
}
