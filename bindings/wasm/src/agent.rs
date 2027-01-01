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

/// The table and comment commands' parameters as an agent is offered them (one form each, owner
/// 2026-12-09). A table command takes the table by its `id`; a cell `{row, column}`, each counted
/// from 0, as `table.cells[row][column]` of `drawing.describe` reads it; several cells a list of
/// those; a row or a column by its number from 0. The editor's own forms (a cell as a pair, the
/// selected cells) are not an agent's.
pub(crate) fn notation(command: &str) -> Option<&'static str> {
    Some(match command {
        "table.cellFormat" => {
            "{id: the table's id, cells?: [{row, column}, …] (each counted from 0, as table.cells[row][column] of drawing.describe; left out: every cell), verticalAlign?: top|center|bottom, insets?: {left?: pt, right?: pt, top?: pt, bottom?: pt} (the text's distance from the cell's edges; left out: 7.2 left and right, 3.6 top and bottom)}"
        }
        "table.border" => {
            "{id: the table's id, edges: all|outside|inside|top|bottom|left|right|insideHorizontal|insideVertical|diagonalDown|diagonalUp, color?, width?: pt (0.25–24), none?: bool (removes the lines), from?: {row, column} (the range's first cell, each counted from 0 as table.cells[row][column] of drawing.describe; left out: the whole table), to?: {row, column} (the range's last cell, each counted from 0; left out: `from`)}"
        }
        "table.cellFill" => {
            "{id: the table's id, fill: {color} | {none: true} (as drawing.format takes a fill), cells?: [{row, column}, …] (each counted from 0, as table.cells[row][column] of drawing.describe; left out: every cell)}"
        }
        "table.insertRowAbove" => {
            "{id: the table's id, row: the row (counted from 0) the new rows go above and look as, cells?: [[string]] (the words of the new rows, a list for each with a text for each column; left out: one empty row)}"
        }
        "table.insertRowBelow" => {
            "{id: the table's id, row: the row (counted from 0) the new rows go below and look as, cells?: [[string]] (the words of the new rows, a list for each with a text for each column; left out: one empty row)}"
        }
        "table.insertColumnLeft" => "{id: the table's id, column: the column (counted from 0) the new column goes left of}",
        "table.insertColumnRight" => "{id: the table's id, column: the column (counted from 0) the new column goes right of}",
        "table.deleteRow" => "{id: the table's id, row: the row to delete (counted from 0)}",
        "table.deleteColumn" => "{id: the table's id, column: the column to delete (counted from 0)}",
        "table.merge" => {
            "{id: the table's id, from: {row, column} (the first corner of the block merged into one cell, each counted from 0 as table.cells[row][column] of drawing.describe), to: {row, column} (its opposite corner, each counted from 0)}"
        }
        "table.split" => {
            "{id: the table's id, cell: {row, column} (a merged cell, each counted from 0 as table.cells[row][column] of drawing.describe)}"
        }
        "table.style" => "{id: the table's id, style: medium2Accent1|light1Accent2|dark1Text1|grid|none…}",
        "table.options" => "{id: the table's id, headerRow?, totalRow?, bandedRows?, firstColumn?, lastColumn?, bandedColumns?: bool}",
        "table.distributeRows" => "{id: the table's id}",
        "table.distributeColumns" => "{id: the table's id}",
        "table.columnWidth" => "{id: the table's id, column: the column (counted from 0), width: pt}",
        "table.rowHeight" => "{id: the table's id, row: the row (counted from 0), height: pt}",
        // The comment commands without what only a person gives (KitCommon CM-C2a).
        "comment.add" => {
            "{anchor: {ids?: [shape id], page?: slide id, point?: {x, y}, range?: {start, end} (characters of the shape's text)}, body, mentions?: [{person, name, start, length}]} → {id: the thread's}"
        }
        "comment.reply" => "{id: the thread's, body, mentions?: [{person, name, start, length}]} → {id: the reply's}",
        "comment.edit" => {
            "{id: the comment's, body, mentions?: [{person, name, start, length}] (they replace the comment's; left out: it mentions no one)}"
        }
        "comment.move" => "{id: the thread's, anchor: {ids?: [shape id], page?: slide id, point?: {x, y}, range?: {start, end}}}",
        "comment.delete" => "{id: a comment's or a whole thread's}",
        _ => return None,
    })
}

/// Whether `value` is a cell as an agent names one: `{row, column}`, each a number from 0.
fn is_cell(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|cell| cell.len() == 2 && cell.get("row").is_some_and(Value::is_u64) && cell.get("column").is_some_and(Value::is_u64))
}

/// Refuses a table command an agent's call names other than the one way ([`notation`]): without
/// the table's `id`, or with a cell in another form than `{row, column}`.
pub(crate) fn check_table(command: &str, params: &Value) -> Result<(), String> {
    if !command.starts_with("table.") || notation(command).is_none() {
        return Ok(());
    }
    if params.get("id").is_none_or(Value::is_null) {
        return Err(format!("{command}: `id` names the table, its id as drawing.describe lists it (`shape:…`)"));
    }
    for key in ["cell", "from", "to"] {
        if let Some(given) = params.get(key).filter(|given| !is_cell(given)) {
            return Err(format!("{command}: `{key}` is {given}: a cell is {{\"row\": r, \"column\": c}}, each counted from 0"));
        }
    }
    // New rows' `cells` are their texts.
    let named = params.get("cells").filter(|_| !command.starts_with("table.insertRow"));
    if let Some(given) = named.filter(|given| !given.as_array().is_some_and(|cells| cells.iter().all(is_cell))) {
        return Err(format!("{command}: `cells` is {given}: a list of cells, each {{\"row\": r, \"column\": c}} counted from 0"));
    }
    Ok(())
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

/// The parameters (dotted paths) of each command that take ids of objects of type `kind` (`Shape`,
/// `Slide`), from the catalogue's object declarations (`KitCommand::object_types`).
fn typed_params(doc: &crate::SlideDocument, command: &str, kind: &str) -> Vec<&'static str> {
    static PARAMS: OnceLock<HashMap<String, Vec<(&'static str, &'static [&'static str])>>> = OnceLock::new();
    let params = PARAMS
        .get_or_init(|| kition_kit::KitDocument::commands(doc).into_iter().map(|command| (command.id, command.object_types.to_vec())).collect());
    params.get(command).into_iter().flatten().filter(|(_, types)| types.contains(&kind)).map(|(param, _)| *param).collect()
}

/// Whether `text` is a slide's id as the kit lists it: `slide:` and its number.
pub(crate) fn is_slide_id(text: &str) -> bool {
    text.strip_prefix("slide:").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|c| c.is_ascii_digit()))
}

/// What is wrong with `value` as a slide id given in `param`, said so an agent can write it again.
fn not_a_slide_id(command: &str, param: &str, value: &Value) -> String {
    format!(
        "{command}: `{param}` holds {value}: a slide is named by its id, the string slide_inspect lists for it, such as \"slide:257\" (left out, the slide the run's `target` names)"
    )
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
    check_table(command, params)?;
    if params.get(ON_SLIDE).is_some() {
        return Err(format!(
            "{command}: `{ON_SLIDE}` is not a parameter: a shape's id (`shape:…`) names its slide, and the run's `target` (`{{\"slide\": n}}`) names the slide a step without ids acts on"
        ));
    }
    let items = |param: &str| -> Vec<&Value> {
        match at(params, param) {
            Some(Value::Array(items)) => items.iter().collect(),
            None | Some(Value::Null) => Vec::new(),
            Some(other) => vec![other],
        }
    };
    for param in typed_params(doc, command, "Shape") {
        if let Some(bad) = items(param).into_iter().find(|item| !item.as_str().is_some_and(is_shape_id)) {
            return Err(not_a_shape_id(command, param, bad));
        }
    }
    for param in typed_params(doc, command, "Slide") {
        if let Some(bad) = items(param).into_iter().find(|item| !item.as_str().is_some_and(is_slide_id)) {
            return Err(not_a_slide_id(command, param, bad));
        }
    }
    Ok(())
}

/// Refuses a read of a slide's animations that names no slide of several, for a call in the form
/// the tools list. The answer does not say which slide it is of, and an empty one reads as "no
/// animations": it would be that of the slide that happens to be current.
pub(crate) fn names_its_slide(doc: &crate::SlideDocument, command: &str, params: &Value) -> Result<(), String> {
    let slides = doc.slide_count();
    if command != "animation.get" || slides < 2 || doc.on_named_slide() || params.get("id").is_some_and(|id| !id.is_null()) {
        return Ok(());
    }
    Err(format!(
        "{command}: this call has not named a slide, and the presentation has {slides}: give `id`, the string slide_inspect lists for the slide, such as \"slide:257\", or the run's `target`, {{\"id\": \"slide:257\"}}"
    ))
}

/// The commands that go to the slide they make.
pub(crate) const GOES_TO_ITS_SLIDE: &[&str] = &["slide.duplicate", "slide.new"];

/// A slide or section named by its place (`index` counted from 0, a move's `from`, a section's
/// `at`, a render's or animation read's `slide`) where the command takes it by id: refused, naming
/// the parameter and the id's form. Every caller, editor or agent, names slides one way.
pub(crate) fn refuse_place(command: &str, schema: &Value, params: &Value) -> Result<(), String> {
    let section = command.starts_with("section.") && command != "section.add";
    for key in ["index", "from", "at", "slide"] {
        if schema.get(key).is_some() || params.get(key).is_none_or(Value::is_null) {
            continue;
        }
        if !(section || crate::acts::takes_slides(command) || command == "section.add" || command == "file.render") {
            continue;
        }
        let takes = ["ids", "id", "slide", "slides"].into_iter().find(|name| schema.get(*name).is_some()).unwrap_or("target");
        let form = if section { "\"section:<identity>\"" } else { "\"slide:<n>\"" };
        let instead = if command == "file.render" {
            "`target` (`{slide: n}` from 1, or `{slideId}`)".to_owned()
        } else {
            format!("its id, `{takes}` ({form}, as slide_inspect lists it)")
        };
        let noun = if section { "section" } else { "slide" };
        return Err(format!("{command}: `{key}` is not a parameter: name the {noun} by {instead}; a {noun}'s place does not name it"));
    }
    Ok(())
}

/// Commands whose answer's `id` (or `ids`) is a shape they made or read on the slide they acted on.
const ANSWERS_SHAPES: &[&str] = &[
    "actionButton.insert",
    "artText.insert",
    "audio.insert",
    "chart.insert",
    "edit.duplicate",
    "edit.paste",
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
/// once (`id`, no `toolId`). `params` are the call's, with its ids as the engine took them.
pub(crate) fn show(session: &Session, command: &str, params: &Value, answer: Value) -> Value {
    let Some(st) = session.active() else { return answer };
    let mut answer = answer;
    let current = matches!(st.selection.target, kition_slide_engine::Target::Slides).then_some(st.selection.slide);
    match command {
        "slide.inspect" => {
            let slide = answer.get("index").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
            // The slide is named by its id only (`slide:<n>`, as receipts, conflicts and the
            // object model name it): its place is not how an agent names it.
            if let Some(object) = answer.as_object_mut() {
                object.remove("index");
            }
            // The looks an agent keeps or takes over, as the whole deck's outline names them.
            if let Some(slide) = slide {
                kition_slide_engine::cmd::inspect::name_looks(&st.doc, slide, &mut answer);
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
            let slide = match params.get("id").and_then(kition_slide_engine::cmd::slide_id_of) {
                Some(id) => st.doc.slide_index(id),
                None => current,
            };
            show_animations(st, slide, &mut answer);
        }
        // What is read without naming shapes is of the slide the call is on: named, so the objects
        // of one slide, or its having none, are not taken for another's.
        "drawing.describe" if params.get("ids").is_none() => {
            if let (Some(slide), Some(object)) = (current.and_then(|index| st.doc.slides.get(index)), answer.as_object_mut()) {
                object.insert("slide".into(), Value::String(format!("slide:{}", slide.id.0)));
            }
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
/// (owner, 2026-12-09: one way per thing): `agent.editorOnly` in `kit.json`, the one declaration.
/// The editor keeps them for its ribbon, menus, keys and text caret; Kition's tools neither list
/// them to an agent nor run them for one, refusing a call with the command to use.
pub(crate) fn editor_only() -> &'static [(String, String)] {
    static TABLE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let manifest: Value = serde_json::from_str(include_str!("../../../kit.json")).unwrap_or_default();
        manifest["agent"]["editorOnly"]
            .as_object()
            .map(|table| table.iter().map(|(id, instead)| (id.clone(), instead.as_str().unwrap_or_default().to_owned())).collect())
            .unwrap_or_default()
    })
}

/// The commands Kition's tools run for an agent themselves (the read, the preview, the export):
/// the SDK keeps them from an agent's steps by default (`kition_kit::schema::AGENT_CLOSED`), and
/// the kit lets the tools' own calls through.
pub(crate) const SHARED: &[&str] = &["file.inspect", "file.render", "file.export"];

/// The commands an agent runs (agent-interface standard, section 4: the kit's own check is an
/// allow-list). Every engine command is here, in [`SHARED`], or in `agent.editorOnly`, exactly
/// once; a command new to the engine is a person's until it is listed here.
pub(crate) const OFFERED: &[&str] = &[
    "actionButton.insert",
    "animation.add",
    "animation.clear",
    "animation.get",
    "animation.list",
    "animation.move",
    "animation.options",
    "animation.remove",
    "animation.set",
    "animation.sound",
    "animation.timing",
    "arrange.align",
    "arrange.distribute",
    "arrange.reorder",
    "audio.insert",
    "chart.options",
    "comment.add",
    "comment.delete",
    "comment.edit",
    "comment.list",
    "comment.move",
    "comment.reply",
    "comment.resolve",
    "drawing.arrange",
    "drawing.chart",
    "drawing.connect",
    "drawing.delete",
    "drawing.describe",
    "drawing.erase",
    "drawing.format",
    "drawing.group",
    "drawing.ink",
    "drawing.insert",
    "drawing.reconnect",
    "drawing.text",
    "drawing.transform",
    "drawing.ungroup",
    "edit.duplicate",
    "edit.redo",
    "edit.undo",
    "file.close",
    "file.open",
    "file.properties",
    "file.save",
    "file.saveAs",
    "font.embed",
    "format.clear",
    "image.adjust",
    "image.change",
    "image.crop",
    "image.reset",
    "link.insert",
    "master.deleteLayout",
    "master.insertLayout",
    "master.insertPlaceholder",
    "master.renameLayout",
    "media.info",
    "media.options",
    "media.posterFrame",
    "section.add",
    "section.move",
    "section.remove",
    "section.removeAll",
    "section.rename",
    "shape.altText",
    "shape.hide",
    "shape.lock",
    "shape.merge",
    "shape.move",
    "shape.presets",
    "shape.rename",
    "shape.sites",
    "show.customShow",
    "show.setup",
    "slide.background",
    "slide.delete",
    "slide.duplicate",
    "slide.fromOutline",
    "slide.headerFooter",
    "slide.hide",
    "slide.hideBackgroundGraphics",
    "slide.layout",
    "slide.move",
    "slide.new",
    "slide.notes",
    "slide.rename",
    "slide.reset",
    "slide.size",
    "smartGraphic.insert",
    "table.border",
    "table.cellFill",
    "table.cellFormat",
    "table.columnWidth",
    "table.deleteColumn",
    "table.deleteRow",
    "table.distributeColumns",
    "table.distributeRows",
    "table.insertColumnLeft",
    "table.insertColumnRight",
    "table.insertRowAbove",
    "table.insertRowBelow",
    "table.merge",
    "table.options",
    "table.rowHeight",
    "table.split",
    "table.style",
    "theme.colors",
    "theme.fonts",
    "theme.list",
    "theme.set",
    "transition.applyAll",
    "transition.list",
    "transition.options",
    "transition.set",
    "transition.sound",
    "transition.timing",
    "video.insert",
];

/// Whether an agent's call of `command` reaches the engine: an offered command or a shared one.
pub(crate) fn allowed(command: &str) -> bool {
    OFFERED.contains(&command) || SHARED.contains(&command)
}

/// Refuses an agent's call of a command that is neither offered to agents nor shared, naming what
/// an agent uses instead when `agent.editorOnly` says it. Runs before the command.
pub(crate) fn refuse_unoffered(command: &str) -> Result<(), String> {
    if allowed(command) {
        return Ok(());
    }
    match editor_only().iter().find(|(id, _)| id == command) {
        Some((_, instead)) => Err(format!("`{command}` is the editor's, not an agent's command: use {instead}")),
        None => Err(format!("`{command}` is not offered to agents: slide_commands lists the commands an agent runs")),
    }
}

/// Parameters an agent's call may not give a command that keeps them for the editor, each with what
/// an agent does instead: the `"<command>#<param>"` entries of `agent.editorOnly` in `kit.json`.
fn replaced_params() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    editor_only().iter().filter_map(|(key, instead)| key.split_once('#').map(|(id, param)| (id, param, instead.as_str())))
}

/// A parameter of `command` refused to an agent, naming what it does instead. Kition's tools
/// refuse it from the same declaration; the kit refuses it too for a host that does not.
pub(crate) fn refuse_replaced(command: &str, params: &Value) -> Result<(), String> {
    for (id, param, instead) in replaced_params() {
        if id == command && params.get(param).is_some() {
            return Err(format!("{command}: `{param}` is the editor's; an agent leaves it out and uses {instead}"));
        }
    }
    Ok(())
}

/// The commands as an agent is offered them (Kition's tools leave out [`editor_only`]): without the
/// parameters kept for the editor, and each command an agent uses found by the ids it replaces
/// (`keywords`), so a search for an old id answers the one to use.
pub(crate) fn offer(commands: &mut [kition_kit::KitCommand]) {
    for command in commands.iter_mut() {
        chart_text_type(command);
        for (id, param, _) in replaced_params() {
            if command.id == id
                && let Some(schema) = command.schema.as_mut().and_then(Value::as_object_mut)
            {
                schema.remove(param);
            }
        }
        for (old, instead) in editor_only().iter().filter(|(key, _)| !key.contains('#')) {
            if instead.split([' ', ',']).next() == Some(command.id.as_str()) && !command.keywords.iter().any(|keyword| keyword == old) {
                command.keywords.push(old.clone());
            }
        }
    }
}

/// A chart's `text` is the marks all of its text takes, the shared type `office.Chart.TextMarks`
/// (`{fontSize?, color?, fontFamily?, bold?}`), not a text body: named for Kition's tools, which
/// type a parameter by `x-khp-type` where its name alone (`text`) would say another type.
fn chart_text_type(command: &mut kition_kit::KitCommand) {
    let Some(schema) = command.schema.as_mut() else { return };
    let node = match command.id.as_str() {
        "drawing.chart" => schema.get_mut("text"),
        "drawing.insert" => schema.get_mut("chart").and_then(|chart| chart.get_mut("properties")).and_then(|members| members.get_mut("text")),
        _ => None,
    };
    if let Some(node) = node.and_then(Value::as_object_mut) {
        node.insert("x-khp-type".into(), Value::String("office.Chart.TextMarks".into()));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The allow-list (agent-interface standard, section 4): every engine command is in exactly one
    /// of the agent's set ([`OFFERED`]), the tools' shared list ([`SHARED`]) or `agent.editorOnly`;
    /// every listed command is the engine's; a closed one is not allowed, and a command in no list
    /// is refused.
    #[test]
    fn every_engine_command_is_in_exactly_one_list() {
        let closed: BTreeSet<&str> = editor_only().iter().map(|(key, _)| key.as_str()).filter(|key| !key.contains('#')).collect();
        let engine: BTreeSet<&str> = kition_slide_engine::cmd::command_specs().iter().map(|spec| spec.id).collect();
        let mut wrong = Vec::new();
        for id in &engine {
            let lists = [OFFERED.contains(id), SHARED.contains(id), closed.contains(id)];
            if lists.iter().filter(|listed| **listed).count() != 1 {
                wrong.push(format!("{id}: {lists:?} (offered, shared, editorOnly)"));
            }
        }
        for id in OFFERED.iter().chain(SHARED).chain(closed.iter()) {
            if !engine.contains(id) {
                wrong.push(format!("{id}: listed, but no engine command"));
            }
        }
        wrong.extend(closed.iter().filter(|id| allowed(id)).map(|id| format!("{id}: closed and allowed")));
        assert!(wrong.is_empty(), "{} commands:\n{}", wrong.len(), wrong.join("\n"));
        assert!(refuse_unoffered("slide.notInTheEngine").is_err_and(|error| error.contains("not offered to agents")));
        assert!(refuse_unoffered("textBox.insert").is_err_and(|error| error.contains("drawing.insert")));
    }
}
