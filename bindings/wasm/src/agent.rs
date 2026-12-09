//! What an agent sees of the kit: one way to do each thing (owner, 2026-12-09). An agent names a
//! shape one way, by the id `slide_inspect`, `drawing.describe`, receipts and diagnostics list for
//! it (`shape:<identity>`), and every answer names shapes that way. The editor keeps its own
//! numbers (the selection, the panels, the ribbon): this module converts at the tool interface
//! (KHP A47) for calls made as an agent ([`kition_slide_engine::Origin`] of kind agent).

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use kition_slide_engine::{DocState, Session};
use kition_slide_model::ShapeId;
use serde_json::Value;

/// The parameter a call may not use any more: a shape's id names its slide.
pub(crate) const ON_SLIDE: &str = crate::ON_SLIDE;

static AGENTS_ONLY: AtomicBool = AtomicBool::new(false);

/// Declares that this process serves agents only (the headless `kition-slide` that `kition mcp`
/// runs): the catalogue then lists what an agent may call, in the form it may call it. Call it
/// before the first document is opened.
pub fn serve_agents_only() {
    AGENTS_ONLY.store(true, Ordering::Relaxed);
}

/// Whether this process serves agents only ([`serve_agents_only`]).
pub(crate) fn agents_only() -> bool {
    AGENTS_ONLY.load(Ordering::Relaxed)
}

/// A command as an agent is offered it, before its object declarations are read: without
/// `onSlide` (a shape's id names its slide).
pub(crate) fn without_on_slide(command: &mut kition_kit::KitCommand) {
    if let Some(schema) = command.schema.as_mut().and_then(Value::as_object_mut) {
        schema.remove(ON_SLIDE);
    }
    if let Some(params) = command.params.as_mut() {
        *params = params.replace(", onSlide?: int (the slide the ids are on, from 1)", "");
    }
}

/// What a parameter that takes shape ids says of each id.
const SHAPE_ID: &str = "a shape's id, `shape:` and 32 hex digits, as slide_inspect and drawing.describe list it";

/// A command as an agent is offered it, after its object declarations are read: each parameter
/// that takes shape ids takes them as strings, in the one form the kit lists them.
pub(crate) fn typed_ids(command: &mut kition_kit::KitCommand) {
    let params: Vec<&'static str> = command.object_types.iter().filter(|(_, types)| types.contains(&"Shape")).map(|(param, _)| *param).collect();
    let Some(schema) = command.schema.as_mut() else { return };
    for param in params {
        let mut keys = param.split('.');
        let Some(first) = keys.next() else { continue };
        let mut at = schema.get_mut(first);
        for key in keys {
            at = at.and_then(|value| value.get_mut("properties")).and_then(|value| value.get_mut(key));
        }
        if let Some(spec) = at {
            string_ids(spec);
        }
    }
}

/// `spec` (a parameter's schema, or a list's) takes ids as strings only.
fn string_ids(spec: &mut Value) {
    if let Some(items) = spec.get_mut("items") {
        string_ids(items);
        return;
    }
    let Some(object) = spec.as_object_mut() else { return };
    if object.remove("oneOf").is_some() || object.get("type").is_some_and(|kind| kind != "string") {
        object.insert("type".into(), Value::String("string".into()));
    }
    object.insert("description".into(), Value::String(SHAPE_ID.into()));
}

/// The parameters (dotted paths) of each command that take shape ids, from the catalogue's
/// object declarations (`KitCommand::object_types`).
fn shape_params(doc: &crate::SlideDocument, command: &str) -> &'static [&'static str] {
    static PARAMS: OnceLock<HashMap<String, Vec<&'static str>>> = OnceLock::new();
    let params = PARAMS.get_or_init(|| {
        kition_kit::KitDocument::commands(doc)
            .into_iter()
            .map(|command| {
                let shapes = command.object_types.iter().filter(|(_, types)| types.contains(&"Shape")).map(|(param, _)| *param).collect();
                (command.id, shapes)
            })
            .collect()
    });
    params.get(command).map(Vec::as_slice).unwrap_or_default()
}

/// Whether `text` is a shape's id as the kit lists it: `shape:` and its 32 hex digits.
pub(crate) fn is_shape_id(text: &str) -> bool {
    text.strip_prefix("shape:").is_some_and(|rest| rest.len() == 32 && rest.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)))
}

/// What is wrong with `value` as a shape id given in `param`, said so an agent can write it again.
fn not_a_shape_id(command: &str, param: &str, value: &Value) -> String {
    let form = "a shape's id is the string `slide_inspect` (`part.shapes[].id`) and `drawing.describe` list for it, such as \"shape:01a25a7af87e73ccb36995f145b015e7\"; it names the slide too";
    match value {
        Value::Number(_) => format!("{command}: `{param}` holds the number {value}: {form}"),
        Value::String(text) if text.parse::<u64>().is_ok() => format!("{command}: `{param}` holds the number string {value}: {form}"),
        Value::String(text) if text.starts_with("shape:") && text.contains('/') => {
            format!("{command}: `{param}` holds {value}, a slide-and-number address: {form}")
        }
        _ => format!("{command}: `{param}` holds {value}: {form}"),
    }
}

/// The value at a dotted path (`anchor.ids`).
fn at<'a>(params: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(params, |value, key| value.get(key))
}

/// Refuses what an agent's call may not say any more: `onSlide`, and a shape named other than by
/// its id. Runs before the command, so a refused call changes nothing.
pub(crate) fn check_call(doc: &crate::SlideDocument, command: &str, params: &Value) -> Result<(), String> {
    if params.get(ON_SLIDE).is_some() {
        return Err(format!(
            "{command}: `{ON_SLIDE}` is not a parameter: a shape's id (`shape:…`) names its slide, and the run's `target` (`{{\"slide\": n}}`) names the slide a step without ids acts on"
        ));
    }
    for param in shape_params(doc, command) {
        let Some(value) = at(params, param) else { continue };
        let items = match value {
            Value::Array(items) => items.iter().collect(),
            Value::Null => Vec::new(),
            other => vec![other],
        };
        if let Some(bad) = items.into_iter().find(|item| !item.as_str().is_some_and(is_shape_id)) {
            return Err(not_a_shape_id(command, param, bad));
        }
    }
    Ok(())
}

/// Commands whose answer's `id` (or `ids`) is a shape they made or read on the slide they acted on.
const ANSWERS_SHAPES: &[&str] = &[
    "actionButton.insert",
    "artText.insert",
    "audio.insert",
    "chart.insert",
    "edit.select",
    "edit.selectAll",
    "image.insert",
    "media.gifPlay",
    "media.info",
    "shape.freeform",
    "shape.insert",
    "shape.merge",
    "smartGraphic.insert",
    "table.insert",
    "text.edit",
    "textBox.insert",
    "video.insert",
];

/// The shape `value` (a number, or a number in a string) names where `st` edits, as its id.
fn shown(st: &DocState, slide: Option<usize>, value: &Value) -> Option<Value> {
    let number = value.as_u64().or_else(|| value.as_str()?.parse().ok()).and_then(|n| u32::try_from(n).ok())?;
    let shape = match slide.and_then(|index| st.doc.slides.get(index)) {
        Some(slide) => slide.shape(ShapeId(number)),
        None => st.shape(ShapeId(number)),
    }?;
    Some(Value::String(kition_slide_engine::cmd::inspect::shape_tool_id(shape)))
}

fn show_in_place(st: &DocState, slide: Option<usize>, value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| show_in_place(st, slide, item)),
        other => {
            if let Some(id) = shown(st, slide, other) {
                *other = id;
            }
        }
    }
}

/// A shape as `slide.inspect` lists it, with its children: one `id`, the shape's id.
fn show_listed_shape(shape: &mut Value) {
    if let Some(object) = shape.as_object_mut() {
        if let Some(id) = object.remove("toolId") {
            object.insert("id".into(), id);
        }
        if let Some(children) = object.get_mut("children").and_then(Value::as_array_mut) {
            children.iter_mut().for_each(show_listed_shape);
        }
    }
}

/// Animations as the model writes them: the shape each animates and its trigger, as ids.
fn show_animations(st: &DocState, slide: Option<usize>, animations: &mut Value) {
    for animation in animations.as_array_mut().into_iter().flatten() {
        for key in ["shape", "trigger"] {
            if let Some(value) = animation.get_mut(key).filter(|value| !value.is_null()) {
                show_in_place(st, slide, value);
            }
        }
    }
}

/// `answer` as an agent reads it: every shape it names by its id, and a listed object's id
/// once (`id`, no `toolId`). `slide` is the slide the command acted on (from 0), where the
/// numbers it answers are.
pub(crate) fn show(session: &Session, command: &str, answer: Value) -> Value {
    let Some(st) = session.active() else { return answer };
    let mut answer = answer;
    let current = matches!(st.selection.target, kition_slide_engine::Target::Slides).then_some(st.selection.slide);
    match command {
        "slide.inspect" => {
            let slide = answer.get("index").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
            // The slide too is named by one id, the one receipts, conflicts and the object model
            // name it by (`slide:<id>`).
            if let Some(object) = answer.as_object_mut()
                && let Some(id) = object.remove("toolId")
            {
                object.insert("id".into(), id);
            }
            if let Some(shapes) = answer.get_mut("shapes").and_then(Value::as_array_mut) {
                shapes.iter_mut().for_each(show_listed_shape);
            }
            if let Some(animations) = answer.get_mut("animations") {
                show_animations(st, slide, animations);
            }
            show_design(st, slide, &mut answer);
        }
        "animation.get" => {
            let slide = current;
            show_animations(st, slide, &mut answer);
        }
        "shape.inspect" => {
            if let Some(shape) = answer.get_mut("shape") {
                show_listed_shape(shape);
            }
        }
        "presence.locate" => {
            for item in answer.as_array_mut().into_iter().flatten() {
                if let Some(id) = item.get_mut("id") {
                    show_in_place(st, current, id);
                }
            }
        }
        _ if ANSWERS_SHAPES.contains(&command) => {
            for key in ["id", "ids", "selected"] {
                if let Some(value) = answer.get_mut(key) {
                    show_in_place(st, current, value);
                }
            }
        }
        _ => {}
    }
    show_design(st, current, &mut answer);
    answer
}

/// The design notes an answer carries (`design[].shapes`), naming shapes by id.
fn show_design(st: &DocState, slide: Option<usize>, answer: &mut Value) {
    for note in answer.get_mut("design").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Some(shapes) = note.get_mut("shapes") {
            show_in_place(st, slide, shapes);
        }
    }
}

/// The editor's commands an agent is not offered, each with the one an agent uses to do the same
/// (owner, 2026-12-09: one way per thing). The editor keeps them for its ribbon, menus, keys and
/// text caret; the agent's catalogue (`slide_commands`) does not list them, and a call as an
/// agent is refused naming the command to use.
pub(crate) const REPLACED: &[(&str, &str)] = &[
    // Drawing objects are made with drawing.insert.
    ("shape.insert", "drawing.insert {kind: \"shape\", geometry: {preset}, frame, fill, stroke, text}"),
    ("textBox.insert", "drawing.insert {kind: \"textBox\", frame, text}"),
    ("chart.insert", "drawing.insert {kind: \"chart\", frame, chart}"),
    ("artText.insert", "drawing.insert {kind: \"textBox\", frame, text: {warp, paragraphs}}"),
    ("shape.freeform", "drawing.insert {kind: \"shape\", geometry: {paths}, frame}"),
    // (Frames, moves, turns and flips of a shape stay with shape.* and arrange.*: drawing.transform
    // refuses a group member, which they move.)
    // Geometry is drawing.format.
    ("shape.change", "drawing.format {ids, geometry: {preset}}"),
    ("shape.adjust", "drawing.format {ids, geometry: {preset, adjust}}"),
    // Stacking order and groups.
    ("arrange.bringToFront", "drawing.arrange {ids, order: \"front\"}"),
    ("arrange.bringForward", "drawing.arrange {ids, order: \"forward\"}"),
    ("arrange.sendBackward", "drawing.arrange {ids, order: \"backward\"}"),
    ("arrange.sendToBack", "drawing.arrange {ids, order: \"back\"}"),
    ("arrange.group", "drawing.group {ids}"),
    ("arrange.ungroup", "drawing.ungroup {ids}"),
    ("arrange.regroup", "drawing.group {ids}"),
    // Text is written whole with drawing.text, as drawing.describe reads it. (The insertion point
    // commands, text.edit and the rest, stay: link.insert, field.* and edit.paste act at it.)
    ("text.set", "drawing.text {id, text}"),
    ("text.get", "drawing.describe {ids}"),
    // (chart.data and chart.type stay: drawing.chart reads the whole chart, so an edit of another
    // part of it, such as its title, would refuse it; they read only what they replace.)
    // Connectors and deleting.
    ("shape.connect", "drawing.connect {from, to}"),
    ("shape.delete", "drawing.delete {ids}"),
    ("edit.delete", "drawing.delete {ids} (slides: slide.delete {ids})"),
    // Reads.
    ("shape.inspect", "drawing.describe {ids}"),
    ("file.inspect", "the slide_inspect tool"),
    ("command.list", "the slide_commands tool"),
    // The selection and the current slide are the editor's: name objects by `ids`, slides by the run's `target`.
    ("edit.select", "the command's `ids`"),
    ("edit.selectAll", "drawing.describe (every object on the slide) and the command's `ids`"),
    ("edit.deselectAll", "the command's `ids`"),
    ("slide.selectSlides", "the command's `ids`"),
    ("slide.first", "the run's `target: {\"slide\": 1}`"),
    ("slide.last", "the run's `target: {\"slide\": n}`"),
    ("slide.next", "the run's `target: {\"slide\": n}`"),
    ("slide.previous", "the run's `target: {\"slide\": n}`"),
    // The editor's ink tools; an agent draws ink with drawing.ink.
    ("ink.pen", "drawing.ink {strokes}"),
    ("ink.pencil", "drawing.ink {strokes}"),
    ("ink.highlighter", "drawing.ink {strokes}"),
    ("ink.eraser", "drawing.erase"),
    ("ink.select", "drawing.ink {strokes}"),
    ("ink.state", "drawing.ink {strokes}"),
    // Copying animations is reading them and setting them.
    ("animation.painter", "animation.get, then animation.set {ids}"),
    ("animation.painterApply", "animation.get, then animation.set {ids}"),
];

/// The command an agent uses instead of `command`, when the editor keeps `command` for itself.
pub(crate) fn replaced(command: &str) -> Option<&'static str> {
    REPLACED.iter().find(|(id, _)| *id == command).map(|(_, instead)| *instead)
}

/// Parameters an agent's call may not give a command that keeps them for the editor: a whole-slide
/// `page` component (an agent builds a slide from `drawing.*` objects).
const REPLACED_PARAMS: &[(&str, &str, &str)] =
    &[("slide.new", "page", "build the slide from drawing.insert objects"), ("slide.layout", "page", "build the slide from drawing.insert objects")];

/// `command` refused to an agent, naming what it uses instead.
pub(crate) fn refuse_replaced(command: &str, params: &Value) -> Result<(), String> {
    if let Some(instead) = replaced(command) {
        return Err(format!("{command} is the editor's; an agent uses {instead}"));
    }
    for (id, param, instead) in REPLACED_PARAMS {
        if *id == command && params.get(*param).is_some() {
            return Err(format!("{command}: `{param}` is the editor's; an agent leaves it out and {instead}"));
        }
    }
    Ok(())
}

/// The commands an agent is offered: the catalogue without [`REPLACED`], without the parameters
/// kept for the editor, and with each kept command found by the ids it replaces (`keywords`), so
/// a call to an old id is answered with the one to use.
pub(crate) fn offer(commands: &mut Vec<kition_kit::KitCommand>) {
    commands.retain(|command| replaced(&command.id).is_none());
    for command in commands.iter_mut() {
        for (id, param, _) in REPLACED_PARAMS {
            if command.id == *id
                && let Some(schema) = command.schema.as_mut().and_then(Value::as_object_mut)
            {
                schema.remove(*param);
            }
        }
        for (old, instead) in REPLACED {
            if instead.split([' ', ',']).next() == Some(command.id.as_str()) && !command.keywords.iter().any(|keyword| keyword == old) {
                command.keywords.push((*old).to_owned());
            }
        }
    }
}
