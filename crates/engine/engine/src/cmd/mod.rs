//! The command registry. Ids follow Kition's command naming standard (`namespace.action`, the
//! namespace being the object).

pub mod anchor;
pub mod animation;
pub mod arrange;
mod components;
pub mod design;
pub mod drawing;
pub mod edit;
pub mod file;
pub mod font;
pub mod format;
pub mod ink;
pub mod insert;
pub mod inspect;
pub mod media;
pub mod merge;
mod movie;
pub mod presence;
pub mod review;
pub mod shape;
pub mod slide;
pub mod table;
pub mod text;
pub mod transition;

use kdm_model::kition_kit::kdm::UndoScope;
use kition_slide_geom::Xfrm;
use kition_slide_model::ShapeId;
use serde::Serialize;
use serde_json::Value;

use crate::{EngineError, Result, Session};

pub type Run = fn(&mut Session, &Value) -> Result<Value>;
pub type Enabled = fn(&Session) -> std::result::Result<(), String>;

pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Where it lives: `["Home", "Font"]` (ribbon tab and group) or `["Arrange"]` (menu).
    pub menu: &'static [&'static str],
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: Enabled,
    pub run: Run,
    pub undoable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: Vec<&'static str>,
    pub shortcut: Option<&'static str>,
    pub params: &'static str,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
}

impl CommandSpec {
    pub fn info(&self, s: &Session) -> CommandInfo {
        let e = (self.enabled)(s);
        CommandInfo {
            id: self.id,
            label: self.label,
            menu: self.menu.to_vec(),
            shortcut: self.shortcut,
            params: self.params,
            enabled: e.is_ok(),
            disabled_reason: e.err(),
        }
    }
}

pub fn always(_: &Session) -> std::result::Result<(), String> {
    Ok(())
}
pub fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no slide open".into())
}
pub fn has_slide(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| !d.doc.slides.is_empty() || d.selection.target != crate::Target::Slides) { Ok(()) } else { Err("no slides".into()) }
}
pub const NOTHING_SELECTED: &str = "nothing selected";
pub const SELECT_TWO: &str = "select two or more objects";
pub const SELECT_TEXT_OR_SHAPE: &str = "select text or a shape";
pub fn has_selection(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| !d.selection.shapes.is_empty()) { Ok(()) } else { Err(NOTHING_SELECTED.into()) }
}
pub fn has_two(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| d.selection.shapes.len() >= 2) { Ok(()) } else { Err(SELECT_TWO.into()) }
}
pub fn has_text(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| d.selection.text.is_some()) { Ok(()) } else { Err("no text insertion point".into()) }
}
/// Text editing or shapes with text selected (formatting commands apply to either).
pub fn has_text_or_shapes(s: &Session) -> std::result::Result<(), String> {
    has_doc(s)?;
    if s.active().is_some_and(|d| d.selection.text.is_some() || !d.selection.shapes.is_empty()) { Ok(()) } else { Err(SELECT_TEXT_OR_SHAPE.into()) }
}
/// Whether the one the command runs for (the person, or an agent, E14a) has a step to undo.
pub fn can_undo(s: &Session) -> std::result::Result<(), String> {
    if s.active().is_some_and(|d| has_step(s, |agent| d.can_undo(agent))) { Ok(()) } else { Err("nothing to undo".into()) }
}
pub fn can_redo(s: &Session) -> std::result::Result<(), String> {
    if s.active().is_some_and(|d| has_step(s, |agent| d.history.redo.iter().any(|e| e.agent == agent))) {
        Ok(())
    } else {
        Err("nothing to redo".into())
    }
}
/// Whether the caller's scope has a step, the agents' or the person's. A host has no scope of its own:
/// one of either, which its `scope` names.
fn has_step(s: &Session, of: impl Fn(bool) -> bool) -> bool {
    match UndoScope::of(s.origin().kind) {
        Some(scope) => of(scope == UndoScope::Agent),
        None => of(true) || of(false),
    }
}

macro_rules! cmd {
    ($id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, undoable: true }
    };
    (query $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, undoable: false }
    };
    (noundo $id:literal, $label:literal, [$($m:literal),*], $sc:expr, $params:literal, $en:expr, $run:expr) => {
        $crate::cmd::CommandSpec { id: $id, label: $label, menu: &[$($m),*], shortcut: $sc, params: $params, enabled: $en, run: $run, undoable: false }
    };
}
pub(crate) use cmd;

pub fn command_specs() -> &'static [CommandSpec] {
    static SPECS: std::sync::OnceLock<Vec<CommandSpec>> = std::sync::OnceLock::new();
    SPECS.get_or_init(|| {
        let mut v = Vec::new();
        v.extend(file::specs());
        v.extend(edit::specs());
        v.extend(slide::specs());
        v.extend(insert::specs());
        v.extend(shape::specs());
        v.extend(drawing::specs());
        v.extend(ink::specs());
        v.extend(arrange::specs());
        v.extend(merge::specs());
        v.extend(text::specs());
        v.extend(format::specs());
        v.extend(design::specs());
        v.extend(font::specs());
        v.extend(transition::specs());
        v.extend(animation::specs());
        v.extend(table::specs());
        v.extend(review::specs());
        v.extend(inspect::specs());
        v.extend(media::specs());
        v.extend(presence::specs());
        v.extend(anchor::specs());
        v
    })
}

pub fn find_command(id: &str) -> Option<&'static CommandSpec> {
    command_specs().iter().find(|c| c.id == id)
}

// ---------- param helpers ----------

pub(crate) fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}
pub(crate) fn f64_param(p: &Value, key: &str) -> Option<f64> {
    p.get(key).and_then(Value::as_f64).filter(|v| v.is_finite())
}
pub(crate) fn f64_or(p: &Value, key: &str, default: f64) -> f64 {
    f64_param(p, key).unwrap_or(default)
}
pub(crate) fn bool_param(p: &Value, key: &str) -> Option<bool> {
    p.get(key).and_then(Value::as_bool)
}
pub(crate) fn bool_or(p: &Value, key: &str, default: bool) -> bool {
    bool_param(p, key).unwrap_or(default)
}
pub(crate) fn str_param<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}
/// The word parameter `key`, one of `choices` (`None` when it is not given); any other value is
/// refused with the choices.
pub(crate) fn word_param<'a>(p: &'a Value, key: &str, cmd: &str, choices: &[&str]) -> Result<Option<&'a str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(word)) if choices.contains(&word.as_str()) => Ok(Some(word.as_str())),
        Some(other) => Err(bad(cmd, format!("`{key}` is {other}: give one of {}", choices.join(", ")))),
    }
}
/// A whole number from 0 (`2`, or `2.0`), else `None`.
pub(crate) fn whole_of(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_f64().filter(|x| x.fract() == 0.0 && *x >= 0.0 && *x <= 9_007_199_254_740_991.0).map(|x| x as u64))
}
/// The whole number from 0 at `key` (a row, a column, a place counted from 0, a count): `None`
/// when it is left out; anything else (`"2"`, `1.5`, `-1`) is refused, naming the parameter, never
/// read as 0 or the default.
pub(crate) fn index_param(p: &Value, key: &str, cmd: &str) -> Result<Option<usize>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => whole_of(v)
            .and_then(|n| usize::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` is {v}: a whole number from 0, such as 2"))),
    }
}
/// Whole milliseconds from 0 to `max` at `key` (an animation's or a transition's `duration`,
/// `delay`): `None` when it is left out; a fraction (`1.5`: seconds are not taken), a string or a
/// value outside the range is refused, naming the parameter.
pub(crate) fn millis_param(p: &Value, key: &str, cmd: &str, max: u32) -> Result<Option<u32>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => whole_of(v)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n <= max)
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` is {v}: whole milliseconds from 0 to {max}, such as 1500 for 1.5 seconds"))),
    }
}
/// The string at `key`: `None` when it is left out; anything but a string is refused, naming the
/// parameter.
pub(crate) fn text_param<'a>(p: &'a Value, key: &str, cmd: &str, form: &str) -> Result<Option<&'a str>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.as_str())),
        Some(v) => Err(bad(cmd, format!("`{key}` is {v}: {form}"))),
    }
}
/// The string at `key`, which the command cannot do without: left out or in another form it is
/// refused, saying `form`; it is never read as an empty text.
pub(crate) fn needed_text<'a>(p: &'a Value, key: &str, cmd: &str, form: &str) -> Result<&'a str> {
    text_param(p, key, cmd, form)?.ok_or_else(|| bad(cmd, format!("missing `{key}`: {form}")))
}
/// A slide's id as a command takes it: `"slide:<n>"`, as slide_inspect lists it (or the number the
/// tool interface makes of that id before the command reads it).
pub fn slide_id_of(v: &Value) -> Option<kition_slide_model::SlideId> {
    let n = v.as_u64().or_else(|| v.as_str()?.strip_prefix("slide:")?.parse().ok())?;
    u32::try_from(n).ok().map(kition_slide_model::SlideId)
}

/// The refusal of `key`, which names no slide of the deck.
fn names_no_slide(cmd: &str, key: &str, v: &Value) -> EngineError {
    bad(cmd, format!("`{key}` is {v}: it names no slide of this deck; a slide is named by its id, \"slide:<n>\", as slide_inspect lists it"))
}

/// A slide named by its place (`index`, counted from 0) is refused: a command takes the slide's id.
fn refuse_slide_index(p: &Value, cmd: &str, key: &str) -> Result<()> {
    match p.get("index") {
        Some(v) if !v.is_null() => Err(bad(
            cmd,
            format!(
                "`index` is not a parameter: name the slide by its id, `{key}` (\"slide:<n>\", as slide_inspect lists it); left out, the slide the run's `target` names"
            ),
        )),
        _ => Ok(()),
    }
}

/// The place in the deck (from 0) of the slide that `id` names, else of the current slide.
pub(crate) fn slide_param(s: &Session, p: &Value, cmd: &str) -> Result<usize> {
    refuse_slide_index(p, cmd, "id")?;
    let st = s.doc()?;
    match p.get("id").filter(|v| !v.is_null()) {
        Some(v) => slide_id_of(v).and_then(|id| st.doc.slide_index(id)).ok_or_else(|| names_no_slide(cmd, "id", v)),
        None if st.selection.slide < st.doc.slides.len() => Ok(st.selection.slide),
        None => Err(bad(cmd, "the deck has no slides")),
    }
}

/// The places in the deck (from 0, in deck order) of the slides that `ids` names, else of the
/// selected slides, else of the current slide. An empty list or an id of no slide is refused.
pub(crate) fn slides_param(s: &Session, p: &Value, cmd: &str) -> Result<Vec<usize>> {
    refuse_slide_index(p, cmd, "ids")?;
    let st = s.doc()?;
    let mut found = match p.get("ids").filter(|v| !v.is_null()) {
        Some(Value::Array(list)) if !list.is_empty() => list
            .iter()
            .map(|v| slide_id_of(v).and_then(|id| st.doc.slide_index(id)).ok_or_else(|| names_no_slide(cmd, "ids", v)))
            .collect::<Result<Vec<usize>>>()?,
        Some(v) => return Err(bad(cmd, format!("`ids` is {v}: a list of slide ids (\"slide:<n>\", as slide_inspect lists them)"))),
        None => {
            let selected: Vec<usize> = st.selection.slides.iter().filter_map(|id| st.doc.slide_index(*id)).collect();
            match selected.is_empty() {
                true if st.selection.slide < st.doc.slides.len() => vec![st.selection.slide],
                true => return Err(bad(cmd, "the deck has no slides")),
                false => selected,
            }
        }
    };
    found.sort_unstable();
    found.dedup();
    Ok(found)
}

/// A position a command puts something at, counted from 1 (`at`, `to`): `None` when it is left
/// out; 0, or anything but a whole number, is refused.
pub(crate) fn position_param(p: &Value, key: &str, cmd: &str) -> Result<Option<usize>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|n| *n >= 1)
            .and_then(|n| usize::try_from(n - 1).ok())
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` is {v}: a position, counted from 1"))),
    }
}

/// A shape id as the schemas declare it: a number, or a string of one (`13` or `"13"`).
fn as_id(v: &Value) -> Option<ShapeId> {
    let n = v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))?;
    u32::try_from(n).ok().map(ShapeId)
}
/// The shape `key` names by its number (`13` or `"13"`; a tool id is made a number before the
/// command reads it): `None` when it is left out; anything else is refused, naming the parameter,
/// never taken for the selection.
pub(crate) fn id_param(p: &Value, key: &str, cmd: &str) -> Result<Option<ShapeId>> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => as_id(v)
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` is {v}: a shape's id, its `toolId` as slide_inspect and drawing.describe list it"))),
    }
}
pub(crate) fn ids_param(p: &Value, key: &str) -> Option<Vec<ShapeId>> {
    p.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(as_id).collect())
}
/// `id`, else the first selected shape. An `id` that is given but is not a shape id is an error:
/// falling back to the selection then would edit a shape nobody named.
pub(crate) fn id_or_selected(s: &mut Session, p: &Value, cmd: &str, none: &str) -> Result<ShapeId> {
    match p.get("id").filter(|v| !v.is_null()) {
        Some(v) => match as_id(v) {
            Some(id) => Ok(id),
            None => Err(names_no_shape(s.doc()?, cmd, v)),
        },
        None => s.doc()?.selection.shapes.first().copied().ok_or_else(|| bad(cmd, none)),
    }
}
/// The `frame` parameter, `{x, y, width, height, rotation?, flipH?, flipV?}` in points and degrees
/// (the frame `drawing.describe` and `slide.inspect` read): `None` when it is not given; a frame
/// that is given but is not one is an error, never ignored.
pub(crate) fn frame_param(p: &Value, cmd: &str) -> Result<Option<Xfrm>> {
    let Some(v) = p.get("frame").filter(|v| !v.is_null()) else { return Ok(None) };
    let wrong = || bad(cmd, format!("`frame` is {v}: a frame is {{x, y, width, height, rotation?, flipH?, flipV?}} in points"));
    let o = v.as_object().ok_or_else(wrong)?;
    if o.keys().any(|k| !matches!(k.as_str(), "x" | "y" | "width" | "height" | "rotation" | "flipH" | "flipV")) {
        return Err(wrong());
    }
    let num = |k: &str| o.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let (Some(x), Some(y), Some(width), Some(height)) = (num("x"), num("y"), num("width"), num("height")) else { return Err(wrong()) };
    if width < 0.0 || height < 0.0 {
        return Err(wrong());
    }
    let mut f = Xfrm::new(x, y, width, height);
    if let Some(r) = o.get("rotation") {
        f.rotation = r.as_f64().filter(|v| v.is_finite()).ok_or_else(wrong)?;
    }
    for (k, flip) in [("flipH", &mut f.flip_h), ("flipV", &mut f.flip_v)] {
        if let Some(b) = o.get(k) {
            *flip = b.as_bool().ok_or_else(wrong)?;
        }
    }
    Ok(Some(f))
}
pub(crate) fn with_param(p: &Value, key: &str, v: Value) -> Value {
    let mut m = p.as_object().cloned().unwrap_or_default();
    m.insert(key.to_string(), v);
    Value::Object(m)
}

/// Targets: `ids` / `id` params, else the selection.
pub(crate) fn targets(s: &Session, p: &Value) -> Result<Vec<ShapeId>> {
    targets_for(s, p, "ids")
}

/// [`targets`] for command `cmd`. An id is a shape number (`24` or `"24"`) or the `KitDrawing` id
/// `drawing.insert` answers; one that names no shape here is an error, never the selection, so a
/// mistyped or foreign id cannot edit whatever happens to be selected.
pub(crate) fn targets_for(s: &Session, p: &Value, cmd: &str) -> Result<Vec<ShapeId>> {
    let given: Vec<&Value> = match (p.get("ids"), p.get("id")) {
        (Some(Value::Array(a)), _) if !a.is_empty() => a.iter().collect(),
        (_, Some(v)) if !v.is_null() => vec![v],
        _ => return Ok(s.doc()?.selection.shapes.clone()),
    };
    let st = s.doc()?;
    given
        .into_iter()
        .map(|v| {
            let text = match v {
                Value::String(t) => t.clone(),
                Value::Number(n) => n.to_string(),
                _ => return Err(bad(cmd, "an id is a shape's `toolId`, a string, as slide_inspect lists it")),
            };
            drawing::local_id(st, &text).ok_or_else(|| {
                bad(cmd, format!("no shape `{text}` on {}, where this edits (inspect that slide for its shapes' ids)", editing_place(st)))
            })
        })
        .collect()
}

/// Where commands edit, for messages: "slide 3 (id 258)", "layout \"Title Slide\" of master 1",
/// "master 1".
/// `id` names no shape: where this looked, and where the ids are listed.
pub(crate) fn names_no_shape(st: &crate::DocState, cmd: &str, id: &Value) -> crate::EngineError {
    bad(cmd, format!("`id` is {id}: it names no shape on {}; slide_inspect lists each shape's `toolId`", editing_place(st)))
}

pub(crate) fn editing_place(st: &crate::DocState) -> String {
    match st.selection.target {
        crate::Target::Slides => match st.doc.slides.get(st.selection.slide) {
            Some(slide) => format!("slide {} (id {})", st.selection.slide + 1, slide.id.0),
            None => "no slide".into(),
        },
        crate::Target::Master { master } => format!("master {}", master + 1),
        crate::Target::Layout { master, layout } => match st.doc.masters.get(master).and_then(|m| m.layouts.get(layout)) {
            Some(l) => format!("layout \"{}\" of master {}", l.name, master + 1),
            None => format!("a layout of master {}", master + 1),
        },
    }
}

/// The shape `id` names (a shape number or the id `drawing.insert` answers) where this edits, or
/// `None` when `id` is left out; an `id` that names no shape there is an error.
pub(crate) fn named_shape(s: &Session, p: &Value, cmd: &str) -> Result<Option<ShapeId>> {
    if p.get("id").is_none_or(Value::is_null) {
        return Ok(None);
    }
    Ok(targets_for(s, &serde_json::json!({ "id": p["id"] }), cmd)?.first().copied())
}

pub(crate) fn ok() -> Result<Value> {
    Ok(Value::Null)
}

/// A colour a command takes, the colour object as it is stored and read (`{"rgb": "#C00000"}`,
/// `{"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}]}`, with `alpha`); a string (`"#C00000"`,
/// `"accent1"`) is refused, naming the object it stands for. `what` names the parameter.
pub(crate) fn colour(cmd: &str, what: &str, v: &Value) -> Result<kition_slide_model::Color> {
    kition_office_core::model::colour_object(v).map_err(|e| bad(cmd, format!("`{what}` is {v}: {e}")))
}

/// The colour parameter `key` ([`colour`]); `None` when it is not given.
pub(crate) fn colour_arg(p: &Value, key: &str, cmd: &str) -> Result<Option<kition_slide_model::Color>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => colour(cmd, key, v).map(Some),
    }
}

/// A pattern fill as a command takes it: `{preset, fg, bg}`, the preset a plain word
/// (`percent50`, `darkDownwardDiagonal`), the colours colour objects; left out: `percent50` in
/// accent 1 on background 1.
pub(crate) fn pattern_param(pt: &Value, cmd: &str) -> Result<kition_slide_model::style::PatternFill> {
    use kition_office_core::drawingml::{PATTERN_PRESETS, pattern_preset_from_ooxml};
    use kition_slide_model::Color;
    let preset = match pt.get("preset") {
        None | Some(Value::Null) => "percent50".to_owned(),
        Some(Value::String(word)) if PATTERN_PRESETS.iter().any(|(w, _)| w == word) => word.clone(),
        Some(other) => {
            let instead = other.as_str().and_then(pattern_preset_from_ooxml).map(|w| format!(" (write `{w}`)")).unwrap_or_default();
            let words: Vec<&str> = PATTERN_PRESETS.iter().map(|(w, _)| *w).collect();
            return Err(bad(cmd, format!("`pattern.preset` is {other}{instead}: give one of {}", words.join(", "))));
        }
    };
    let side = |key: &str, default: kition_slide_color::SchemeSlot| -> Result<Color> {
        match pt.get(key) {
            None | Some(Value::Null) => Ok(Color::theme(default)),
            Some(v) => colour(cmd, &format!("pattern.{key}"), v),
        }
    };
    Ok(kition_slide_model::style::PatternFill {
        preset,
        fg: side("fg", kition_slide_color::SchemeSlot::Accent1)?,
        bg: side("bg", kition_slide_color::SchemeSlot::Background1)?,
    })
}

/// Look a shape up by id in the edited tree.
pub(crate) fn shape_of(s: &Session, id: ShapeId) -> Result<kition_slide_model::Shape> {
    s.doc()?.shape(id).cloned().ok_or_else(|| EngineError::Other(format!("no shape {id}")))
}

/// Effective box of a shape (placeholders inherit theirs). A table's box is at least as tall as its
/// rows are drawn (rows grow to fit their text), so handles and hit tests match what is shown.
pub fn xfrm_of(doc: &kition_slide_model::SlideFile, sel: &crate::Selection, shape: &kition_slide_model::Shape) -> Xfrm {
    let mut x = shape.xfrm.unwrap_or_else(|| ctx_xfrm(doc, sel, shape));
    if let kition_slide_model::ShapeKind::Table(t) = &shape.kind {
        let drawn: f64 = table_drawn_heights(doc, sel, t).iter().sum();
        if drawn.is_finite() && drawn > x.height {
            x.height = drawn;
        }
    }
    x
}

/// Shape `shape`'s box on the slide: a group member's box carried out of its groups' child spaces
/// (as slide.inspect lists it and its handles are drawn), any other shape's own box.
pub fn slide_xfrm_of(doc: &kition_slide_model::SlideFile, sel: &crate::Selection, shape: &kition_slide_model::Shape) -> Xfrm {
    let x = xfrm_of(doc, sel, shape);
    match current_shapes(doc, sel) {
        Some(shapes) => out_of_groups(shapes, shape.id, x),
        None => x,
    }
}

/// `x`, the box of the shape `id` of `shapes` in its group's child space, on the slide.
fn out_of_groups(shapes: &[kition_slide_model::Shape], id: kition_slide_model::ShapeId, x: Xfrm) -> Xfrm {
    group_chain(shapes, id, 0).unwrap_or_default().iter().rev().fold(x, |x, (group, child)| arrange::child_to_parent(group, child, &x))
}

/// Row heights of table `t` as drawn: a stored height is a minimum, rows grow to fit their text.
pub fn table_drawn_heights(doc: &kition_slide_model::SlideFile, sel: &crate::Selection, t: &kition_slide_model::Table) -> Vec<f64> {
    match text::ctx_for(doc, sel) {
        Some(ctx) => kition_slide_render::table_row_heights(&ctx, t, &kition_slide_text::NoFields),
        None => t.rows.iter().map(|r| r.height).collect(),
    }
}

fn ctx_xfrm(doc: &kition_slide_model::SlideFile, sel: &crate::Selection, shape: &kition_slide_model::Shape) -> Xfrm {
    use kition_slide_model::resolve::{self, Ctx};
    match sel.target {
        crate::Target::Slides => doc.slides.get(sel.slide).and_then(|s| Ctx::for_slide(doc, s)).map(|c| resolve::xfrm(&c, shape)),
        crate::Target::Master { master } => doc.masters.get(master).map(|m| resolve::xfrm(&Ctx::for_master(doc, m), shape)),
        crate::Target::Layout { master, layout } => {
            doc.masters.get(master).and_then(|m| m.layouts.get(layout).map(|l| resolve::xfrm(&Ctx::for_layout(doc, m, l), shape)))
        }
    }
    .unwrap_or_default()
}

/// Why an object's look is not changed: its file keeps it in a form Kition does not write.
pub(crate) const KEPT_LOOK: &str = "the object is kept as its file has it: it can be moved, resized, turned, named, described, linked, locked and hidden, but not given another look";

/// Puts the look the kept objects of `shape` had `before` back: it is their files' XML, which a
/// changed fill, outline, effect or text would not reach. Answers whether there was any to put back.
fn keep_looks(before: &kition_slide_model::Shape, shape: &mut kition_slide_model::Shape) -> bool {
    if before.is_kept() {
        let had = kition_slide_model::Shape {
            geom: before.geom.clone(),
            fill: before.fill.clone(),
            line: before.line.clone(),
            effects: before.effects.clone(),
            style: before.style.clone(),
            text: before.text.clone(),
            ..shape.clone()
        };
        let changed = had != *shape;
        *shape = had;
        return changed;
    }
    let mut changed = false;
    if let Some(children) = shape.children_mut() {
        for (before, child) in before.children().iter().zip(children) {
            changed |= keep_looks(before, child);
        }
    }
    changed
}

/// Whether `shape` is, or holds, an object kept as its file has it.
fn holds_kept(shape: &kition_slide_model::Shape) -> bool {
    shape.is_kept() || shape.children().iter().any(holds_kept)
}

/// Run `f` on each target shape (copy-on-write), materialising inherited boxes first. The look of
/// an object kept as its file has it stays; when nothing else was asked for, that is said.
pub(crate) fn edit_shapes(s: &mut Session, p: &Value, cmd: &str, f: impl Fn(&mut kition_slide_model::Shape) -> Result<()>) -> Result<Value> {
    let ids = targets_for(s, p, cmd)?;
    if ids.is_empty() {
        return Err(bad(cmd, "no shapes selected"));
    }
    s.edit(|doc, sel| {
        let boxes: Vec<(ShapeId, Xfrm)> = {
            let st_shapes: Vec<kition_slide_model::Shape> =
                ids.iter().filter_map(|id| current_shapes(doc, sel).and_then(|v| kition_slide_model::find_shape(v, *id)).cloned()).collect();
            st_shapes.iter().map(|sh| (sh.id, xfrm_of(doc, sel, sh))).collect()
        };
        // A group member's box is in its group's child space; the command sees it on the slide
        // (as slide.inspect lists it) and its result goes back into the group.
        let chains: Vec<(ShapeId, Vec<(Xfrm, Xfrm)>)> =
            ids.iter().map(|id| (*id, current_shapes(doc, sel).and_then(|v| group_chain(v, *id, 0)).unwrap_or_default())).collect();
        let shapes = crate::shapes_mut(doc, sel).ok_or_else(|| bad(cmd, "no slide"))?;
        let (mut n, mut kept) = (0, 0);
        for id in &ids {
            if let Some(sh) = kition_slide_model::find_shape_mut(shapes, *id) {
                if sh.xfrm.is_none() {
                    sh.xfrm = boxes.iter().find(|(i, _)| i == id).map(|(_, x)| *x);
                }
                let before = holds_kept(sh).then(|| sh.clone());
                let chain = chains.iter().find(|(i, _)| i == id).map(|(_, c)| c.as_slice()).unwrap_or_default();
                if chain.is_empty() {
                    f(sh)?;
                } else if let Some(x) = sh.xfrm {
                    let on_slide = chain.iter().rev().fold(x, |c, (g, ch)| arrange::child_to_parent(g, ch, &c));
                    sh.xfrm = Some(on_slide);
                    f(sh)?;
                    // Back into the group's space only when the command changed the box, so a
                    // box it left alone is kept exactly.
                    sh.xfrm = match sh.xfrm {
                        Some(now) if now == on_slide => Some(x),
                        other => other.map(|now| chain.iter().fold(now, |c, (g, ch)| arrange::parent_to_child(g, ch, &c))),
                    };
                }
                if let Some(before) = before {
                    let put_back = keep_looks(&before, sh);
                    // A picture's corrections are a picture's only.
                    if (put_back || cmd.starts_with("image.")) && before == *sh {
                        kept += 1;
                        continue;
                    }
                }
                n += 1;
            }
        }
        if n == 0 && kept > 0 {
            return Err(bad(cmd, KEPT_LOOK));
        }
        if n == 0 {
            return Err(bad(cmd, "no such shape"));
        }
        Ok(Value::from(n))
    })
}

/// A box on the slide as the box shape `id` stores: in its group's child space for a group member
/// (the inverse of [`slide_xfrm_of`]), the box itself for a shape on the slide.
pub(crate) fn stored_xfrm_of(doc: &kition_slide_model::SlideFile, sel: &crate::Selection, id: ShapeId, x: Xfrm) -> Xfrm {
    current_shapes(doc, sel).and_then(|v| group_chain(v, id, 0)).unwrap_or_default().iter().fold(x, |c, (g, ch)| arrange::parent_to_child(g, ch, &c))
}

/// The transform from shape `sh`'s own space (`0..w`, `0..h` of its box) to the slide, as it is
/// drawn and its text is laid out: inside its groups for a group member.
pub fn shape_affine(st: &crate::DocState, sh: &kition_slide_model::Shape) -> kition_slide_geom::Affine {
    let x = xfrm_of(&st.doc, &st.selection, sh);
    if st.shapes().iter().any(|s| s.id == sh.id) {
        return x.affine();
    }
    text::ctx_for(&st.doc, &st.selection)
        .and_then(|ctx| text::text_shape_transform(&ctx, st.shapes(), sh.id, kition_slide_geom::Affine::IDENTITY, 0))
        .unwrap_or_else(|| x.affine())
}

/// The groups holding shape `id` on the edited slide, outermost first: empty for a shape on the
/// slide itself (or one that is not there).
pub fn groups_holding(shapes: &[kition_slide_model::Shape], id: ShapeId) -> Vec<ShapeId> {
    fn walk(shapes: &[kition_slide_model::Shape], id: ShapeId, depth: usize, out: &mut Vec<ShapeId>) -> bool {
        if depth > 32 {
            return false;
        }
        for sh in shapes {
            if sh.id == id {
                return true;
            }
            if let kition_slide_model::ShapeKind::Group { children, .. } = &sh.kind {
                out.push(sh.id);
                if walk(children, id, depth + 1, out) {
                    return true;
                }
                out.pop();
            }
        }
        false
    }
    let mut out = vec![];
    if walk(shapes, id, 0, &mut out) { out } else { vec![] }
}

/// The groups holding shape `id`, outermost first, as (group box, group child space); empty for a
/// shape on the slide itself, `None` when `id` is not among `shapes`.
fn group_chain(shapes: &[kition_slide_model::Shape], id: ShapeId, depth: usize) -> Option<Vec<(Xfrm, Xfrm)>> {
    if depth > 32 {
        return None;
    }
    for sh in shapes {
        if sh.id == id {
            return Some(vec![]);
        }
        if let kition_slide_model::ShapeKind::Group { children, child } = &sh.kind
            && let Some(mut inner) = group_chain(children, id, depth + 1)
        {
            inner.insert(0, (sh.xfrm.unwrap_or(*child), *child));
            return Some(inner);
        }
    }
    None
}

/// `f` on `sh`, or on each shape of a group (and of the groups in it): formatting a selected
/// group formats its shapes; the group itself draws nothing of its own.
pub(crate) fn members(sh: &mut kition_slide_model::Shape, f: &dyn Fn(&mut kition_slide_model::Shape) -> Result<()>) -> Result<()> {
    fn rec(sh: &mut kition_slide_model::Shape, f: &dyn Fn(&mut kition_slide_model::Shape) -> Result<()>, depth: usize) -> Result<()> {
        match &mut sh.kind {
            kition_slide_model::ShapeKind::Group { children, .. } if depth < 32 => {
                for c in children.iter_mut() {
                    rec(c, f, depth + 1)?;
                }
                Ok(())
            }
            kition_slide_model::ShapeKind::Group { .. } => Ok(()),
            _ => f(sh),
        }
    }
    rec(sh, f, 0)
}

pub(crate) fn current_shapes<'a>(doc: &'a kition_slide_model::SlideFile, sel: &crate::Selection) -> Option<&'a Vec<kition_slide_model::Shape>> {
    match sel.target {
        crate::Target::Slides => doc.slides.get(sel.slide).map(|s| &s.shapes),
        crate::Target::Master { master } => doc.masters.get(master).map(|m| &m.shapes),
        crate::Target::Layout { master, layout } => doc.masters.get(master).and_then(|m| m.layouts.get(layout)).map(|l| &l.shapes),
    }
}

/// Base64 (standard alphabet) for binary payloads in JSON params and results.
pub fn base64_encode(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk.first().copied().unwrap_or(0), chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        for (i, shift) in [18, 12, 6, 0].iter().enumerate() {
            if i <= chunk.len() {
                out.push(A.get(((n >> shift) & 63) as usize).copied().unwrap_or(b'A') as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.split_once("base64,").map(|(_, b)| b).unwrap_or(s);
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
