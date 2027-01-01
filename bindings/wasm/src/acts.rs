//! What each command acts on and the editor state it reads besides its parameters
//! (`KitCommand::targets`, `KitCommand::reads`), for kition-sdk's explicit call context: a host
//! sets the selection and the current slide a command reads from a run step's `on` and `at.part`,
//! and puts them back after the call.
//!
//! `reads` is what the engine's code reads, not what descriptions say: `tests/acts.rs` follows
//! each command's `enabled` predicate and `run` code through the engine to the accessors of the
//! selection and of the current slide, and fails when this table says otherwise.
use kition_kit::EditorState::{self, Part, Selection};
use serde_json::Value;

const SELECTION_AND_PART: &[EditorState] = &[Selection, Part];
const PART: &[EditorState] = &[Part];
const SELECTION: &[EditorState] = &[Selection];

/// The editor state command `id` reads besides its parameters: the selection (the selected shapes
/// or slides, the text being edited, table cells) and the current slide (or the master or layout
/// in Slide Master view). Slides have no time.
pub fn reads(id: &str) -> &'static [EditorState] {
    match id {
        "edit.undo"
        | "edit.redo"
        | "edit.cut"
        | "edit.copy"
        | "edit.paste"
        | "edit.pasteText"
        | "edit.duplicate"
        | "edit.delete"
        | "edit.selectAll"
        | "edit.select"
        | "slide.duplicate"
        | "slide.delete"
        | "slide.hide"
        | "slide.layout"
        | "image.insert"
        | "field.insertSlideNumber"
        | "field.insertDateTime"
        | "symbol.insert"
        | "link.insert"
        | "chart.type"
        | "chart.data"
        | "chart.options"
        | "shape.move"
        | "shape.resize"
        | "shape.setFrame"
        | "shape.rotate"
        | "shape.flip"
        | "shape.adjust"
        | "shape.change"
        | "shape.fill"
        | "shape.line"
        | "shape.effects"
        | "shape.quickStyle"
        | "shape.rename"
        | "shape.altText"
        | "shape.hide"
        | "shape.lock"
        | "shape.setDefault"
        | "image.crop"
        | "image.adjust"
        | "image.reset"
        | "image.change"
        | "media.options"
        | "drawing.describe"
        | "arrange.bringToFront"
        | "arrange.bringForward"
        | "arrange.sendBackward"
        | "arrange.sendToBack"
        | "arrange.group"
        | "arrange.ungroup"
        | "arrange.regroup"
        | "arrange.align"
        | "arrange.distribute"
        | "arrange.rotateLeft"
        | "arrange.rotateRight"
        | "arrange.flipHorizontal"
        | "arrange.flipVertical"
        | "arrange.nudge"
        | "shape.merge"
        | "text.edit"
        | "text.insert"
        | "text.delete"
        | "text.move"
        | "text.selectAll"
        | "text.selectWord"
        | "text.selectParagraph"
        | "text.set"
        | "text.get"
        | "format.bold"
        | "format.italic"
        | "format.underline"
        | "format.strikethrough"
        | "format.superscript"
        | "format.subscript"
        | "format.fontName"
        | "format.fontSize"
        | "format.increaseFontSize"
        | "format.decreaseFontSize"
        | "format.color"
        | "format.highlight"
        | "format.case"
        | "format.caps"
        | "format.spacing"
        | "format.clear"
        | "format.textShadow"
        | "format.textOutline"
        | "format.transform"
        | "format.align"
        | "format.rtl"
        | "format.alignLeft"
        | "format.alignCenter"
        | "format.alignRight"
        | "format.justify"
        | "format.bullets"
        | "format.numbering"
        | "format.indent"
        | "format.outdent"
        | "format.lineSpacing"
        | "format.paragraph"
        | "format.verticalAlign"
        | "format.direction"
        | "format.columns"
        | "format.autofit"
        | "format.wrap"
        | "format.insets"
        | "format.painter"
        | "format.painterApply"
        | "format.state"
        | "transition.set"
        | "transition.sound"
        | "transition.options"
        | "transition.timing"
        | "animation.set"
        | "animation.add"
        | "animation.remove"
        | "animation.timing"
        | "animation.options"
        | "animation.sound"
        | "animation.painter"
        | "animation.painterApply"
        | "table.state"
        | "table.cellFormat"
        | "table.border"
        | "table.clearCells"
        | "table.insertRowAbove"
        | "table.insertRowBelow"
        | "table.insertColumnLeft"
        | "table.insertColumnRight"
        | "table.deleteRow"
        | "table.deleteColumn"
        | "table.merge"
        | "table.split"
        | "table.style"
        | "table.options"
        | "table.cellFill"
        | "table.distributeRows"
        | "table.distributeColumns"
        | "table.columnWidth"
        | "table.rowHeight"
        | "table.selectCells"
        | "comment.add"
        | "shape.inspect"
        | "media.play"
        | "media.pause"
        | "media.toggle"
        | "media.stop"
        | "media.seek"
        | "media.info"
        | "media.posterFrame"
        | "media.gifPlay"
        | "comment.anchor"
        | "slide.move" => SELECTION_AND_PART,
        "file.export"
        | "file.inspect"
        | "comment.next"
        | "comment.previous"
        | "slide.new"
        | "slide.go"
        | "slide.next"
        | "slide.previous"
        | "slide.first"
        | "slide.last"
        | "slide.reset"
        | "slide.notes"
        | "slide.rename"
        | "section.add"
        | "section.remove"
        | "slide.fromOutline"
        | "shape.freeform"
        | "shape.delete"
        | "smartGraphic.insert"
        | "drawing.delete"
        | "drawing.transform"
        | "drawing.format"
        | "drawing.text"
        | "drawing.reconnect"
        | "drawing.group"
        | "drawing.ungroup"
        | "drawing.chart"
        | "theme.fonts"
        | "shape.insert"
        | "textBox.insert"
        | "table.insert"
        | "chart.insert"
        | "audio.insert"
        | "video.insert"
        | "artText.insert"
        | "actionButton.insert"
        | "shape.connect"
        | "shape.sites"
        | "drawing.insert"
        | "drawing.arrange"
        | "drawing.connect"
        | "drawing.ink"
        | "drawing.erase"
        | "arrange.reorder"
        | "theme.set"
        | "theme.colors"
        | "slide.background"
        | "slide.hideBackgroundGraphics"
        | "slide.headerFooter"
        | "view.slideMaster"
        | "master.insertLayout"
        | "master.renameLayout"
        | "master.deleteLayout"
        | "master.insertPlaceholder"
        | "transition.applyAll"
        | "animation.move"
        | "animation.clear"
        | "animation.get"
        | "show.fromCurrent"
        | "slide.inspect"
        | "presence.selection"
        | "presence.locate"
        | "comment.place" => PART,
        "edit.deselectAll" | "slide.selectSlides" | "text.exit" | "text.select" => SELECTION,
        _ => &[],
    }
}

/// Commands whose parameter `id` is not what they act on, with what is.
pub const NOT_TARGETS: &[(&str, &str)] = &[
    ("comment.reply", "`id` names a comment thread, not a shape or a slide"),
    ("comment.edit", "`id` names a comment, not a shape or a slide"),
    ("comment.resolve", "`id` names a comment thread, not a shape or a slide"),
    ("comment.delete", "`id` names a comment or a thread, not a shape or a slide"),
    ("comment.move", "`id` names a comment thread, not a shape or a slide"),
    ("comment.goto", "`id` names a comment thread, not a shape or a slide"),
    ("comment.next", "`id` names a comment thread, not a shape or a slide"),
    ("comment.previous", "`id` names a comment thread, not a shape or a slide"),
];

/// The parameter that names what command `id` acts on (shapes or slides, by the ids slide_inspect
/// lists): `ids`, else `id`. `None` for a command without one.
pub fn names_objects(id: &str, schema: &Value) -> Option<&'static str> {
    if NOT_TARGETS.iter().any(|(command, _)| *command == id) {
        return None;
    }
    ["ids", "id"].into_iter().find(|name| schema.get(*name).is_some())
}

/// [`names_objects`] as `KitCommand::targets` declares it: only where kition-sdk's
/// `schema::check_targets` takes the parameter's schema for ids, including this kit's number or
/// string (`oneOf`) forms. A command without a target parameter takes `on` through its selection.
pub fn targets(id: &str, schema: Option<&Value>) -> Option<&'static str> {
    let schema = schema?;
    names_objects(id, schema).filter(|name| kition_kit::schema::check_targets(schema, name).is_ok())
}

/// Mark the completed schema: notation conversion and `described::type_keys` may add
/// the single-id form beside a list. Numbers in all of these parameters name objects.
pub fn mark_objects(command: &mut kition_kit::KitCommand) {
    const SHAPE: &[&str] = &["Shape"];
    const SLIDE: &[&str] = &["Slide"];
    const LAYOUT: &[&str] = &["Layout"];
    let has = |name: &str| command.schema.as_ref().is_some_and(|schema| schema.get(name).is_some());
    command.objects = match command.id.as_str() {
        "shape.move" => &["toSlide"],
        "slide.new" | "slide.layout" | "master.renameLayout" | "master.deleteLayout" | "master.insertPlaceholder" | "view.slideMaster" => &["layout"],
        "shape.connect" => &["from", "to"],
        "drawing.connect" => &["from", "to"],
        "drawing.reconnect" => &["to"],
        "animation.timing" => &["trigger"],
        "comment.add" => &["anchor.ids", "anchor.page"],
        "comment.move" => &["id", "anchor.ids", "anchor.page"],
        "comment.reply" | "comment.resolve" | "comment.edit" | "comment.delete" | "comment.goto" | "comment.next" | "comment.previous" => &["id"],
        "file.render" => &["target.id", "target.slideId"],
        "section.add" | "link.insert" => &["slide"],
        "show.customShow" => &["slides"],
        _ if has("id") && command.targets != Some("id") => &["id"],
        _ => &[],
    };
    command.object_types = match command.id.as_str() {
        "shape.move" => &[("ids", SHAPE), ("toSlide", SLIDE)],
        "slide.layout" => &[("layout", LAYOUT), ("ids", SLIDE)],
        "slide.new" | "master.renameLayout" | "master.deleteLayout" | "master.insertPlaceholder" | "view.slideMaster" => &[("layout", LAYOUT)],
        "shape.connect" => &[("from", SHAPE), ("to", SHAPE), ("id", SHAPE)],
        "drawing.connect" => &[("from", SHAPE), ("to", SHAPE)],
        "drawing.reconnect" => &[("ids", SHAPE), ("to", SHAPE)],
        "animation.timing" => &[("trigger", SHAPE)],
        "comment.add" => &[("anchor.ids", SHAPE), ("anchor.page", SLIDE)],
        "comment.move" => &[("id", &["CommentThread"]), ("anchor.ids", SHAPE), ("anchor.page", SLIDE)],
        "comment.reply" | "comment.resolve" | "comment.goto" | "comment.next" | "comment.previous" => &[("id", &["CommentThread"])],
        "comment.edit" => &[("id", &["Comment"])],
        "comment.delete" => &[("id", &["Comment", "CommentThread"])],
        "file.render" => &[("target.id", SLIDE), ("target.slideId", SLIDE)],
        "section.add" => &[("slide", SLIDE)],
        "link.insert" => &[("slide", SLIDE), ("ids", SHAPE)],
        "show.customShow" => &[("slides", SLIDE)],
        "section.rename" | "section.remove" | "section.move" => &[("id", &["Section"])],
        id if takes_slides(id) => match command.targets {
            Some("id") => &[("id", SLIDE)],
            Some("ids") => &[("ids", SLIDE)],
            _ => &[],
        },
        _ if has("id") && has("ids") => &[("id", SHAPE), ("ids", SHAPE)],
        _ if has("id") => &[("id", SHAPE)],
        _ if has("ids") => &[("ids", SHAPE)],
        _ => &[],
    };
    command.name_params = match command.id.as_str() {
        // A layout is given by its type, the stored `kind` (or by its id).
        "slide.new" | "slide.layout" | "master.renameLayout" | "master.deleteLayout" | "master.insertPlaceholder" | "view.slideMaster" => {
            &[("layout", "props.kind")]
        }
        _ => &[],
    };
    // `onSlide` and the shape and slide tool ids name the slide a step acts on, so such a step
    // does not read the current slide (kition-sdk `KitCommand::part_params`, `targets_name_part`;
    // case regressions/issue-part-named-by-params).
    let target_types = command.targets.and_then(|name| command.object_types.iter().find(|(param, _)| *param == name)).map(|(_, types)| *types);
    command.targets_name_part = target_types.is_some_and(|types| types.iter().any(|kind| matches!(*kind, "Shape" | "Slide")));
    if has(crate::ON_SLIDE) {
        command.part_params = &[crate::ON_SLIDE];
        command.places = match command.id.as_str() {
            "section.move" => &["to", "onSlide"],
            "animation.set" | "animation.remove" | "animation.timing" | "animation.options" => &["index", "indices", "onSlide"],
            "animation.sound" => &["index", "indices", "data", "path", "onSlide"],
            "transition.sound" => &["data", "path", "onSlide"],
            "arrange.reorder" => &["index", "onSlide"],
            "image.insert" | "audio.insert" | "video.insert" => &["data", "path", "onSlide"],
            "shape.fill" => &["picture", "onSlide"],
            "table.insertRowAbove" | "table.insertRowBelow" => &["row", "onSlide"],
            "table.insertColumnLeft" | "table.insertColumnRight" => &["column", "onSlide"],
            _ => &["onSlide"],
        };
    }
}

/// Commands whose `id` or `ids` name slides (`"slide:<n>"`), not shapes.
pub fn takes_slides(id: &str) -> bool {
    id.starts_with("slide.") || id.starts_with("transition.") || matches!(id, "animation.clear" | "animation.get")
}

/// Commands whose work is moving the editor (the selection, the current slide, the text being
/// edited, Slide Master view, the tool): given ids or `onSlide`, they keep what they set, where
/// every other command leaves the editor as it was ([`crate::SlideDocument::run_named`]). A host
/// still puts an agent's run back afterwards.
pub fn moves_the_editor(id: &str) -> bool {
    matches!(
        id,
        "edit.select"
            | "edit.selectAll"
            | "edit.deselectAll"
            | "slide.go"
            | "slide.next"
            | "slide.previous"
            | "slide.first"
            | "slide.last"
            | "slide.selectSlides"
            | "text.edit"
            | "text.exit"
            | "text.move"
            | "text.select"
            | "text.selectAll"
            | "text.selectWord"
            | "text.selectParagraph"
            | "table.selectCells"
            | "view.slideMaster"
            | "view.closeMaster"
            | "comment.goto"
            | "comment.next"
            | "comment.previous"
    )
}

/// The parameters of command `id` that name a slide or animation by its place rather than by its id
/// (kition-sdk `KitCommand::places`): where a move puts slides or a section (`to`) and where a new
/// slide goes (`at`), counted from 1; a slide itself is named by its id. With `basis`, the premise
/// of a place is the gap it names ([`crate::SlideDocument`]'s `under`). A slide named by
/// `at.part` (`{slide: n}`) is the part premise's, and a shape's number on its slide (`id: 13`)
/// is its id there, not a place. Animation commands' `index` and `indices` name items in the slide's
/// animation list; their `under` premise holds those items (for a reorder, the window of that item and the gap
/// it goes into, not any animation's content).
pub fn places(id: &str) -> &'static [&'static str] {
    match id {
        // Where moved or new slides and sections go, counted from 1.
        "slide.move" => &["to"],
        "slide.new" => &["at"],
        "section.move" => &["to"],
        "view.slideMaster" => &["master"],
        "drawing.erase" => &["path", "x", "y"],
        "animation.set" | "animation.timing" | "animation.options" | "animation.remove" => &["index", "indices"],
        "animation.sound" => &["index", "indices", "data", "path"],
        "transition.sound" => &["data", "path"],
        "animation.move" => &["index", "to"],
        "arrange.reorder" => &["index"],
        "image.insert" | "audio.insert" | "video.insert" | "font.embed" => &["data", "path"],
        "shape.fill" => &["picture"],
        "table.insertRowAbove" | "table.insertRowBelow" => &["row"],
        "table.insertColumnLeft" | "table.insertColumnRight" => &["column"],
        _ => &[],
    }
}

/// Whether what command `id` does to the shapes it names does not depend on where they are
/// (kition-sdk `KitCommand::position_independent`): their place in their slide's list
/// (the stacking order) or their slide's place in the deck. Each was read: `text.set` replaces the
/// text of the shape (or table cell) its id names, `shape.rename` its name, `shape.altText` its
/// description; none reads a stack index. Drawing geometry and text edits hold their frames as
/// content premises, and table insertion indexes address the table grid, not its stack position.
/// Order/group commands still hold stack positions; positional addresses are held by under().
pub fn position_independent(id: &str) -> bool {
    matches!(
        id,
        "text.set"
            | "shape.setDefault"
            | "shape.rename"
            | "shape.altText"
            | "shape.delete"
            | "shape.adjust"
            | "shape.change"
            | "shape.fill"
            | "shape.line"
            | "shape.effects"
            | "shape.quickStyle"
            | "shape.hide"
            | "shape.lock"
            | "image.crop"
            | "image.adjust"
            | "image.reset"
            | "image.change"
            | "media.options"
            | "link.insert"
            | "chart.type"
            | "chart.data"
            | "chart.options"
            | "drawing.delete"
            | "drawing.format"
            | "drawing.chart"
            | "drawing.transform"
            | "drawing.text"
            | "drawing.reconnect"
            | "shape.connect"
            | "table.insertRowAbove"
            | "table.insertRowBelow"
            | "table.insertColumnLeft"
            | "table.insertColumnRight"
            | "slide.delete"
            | "slide.hide"
            | "slide.layout"
            | "slide.reset"
            | "slide.notes"
            | "slide.rename"
            | "slide.background"
            | "slide.hideBackgroundGraphics"
            | "transition.set"
            | "transition.sound"
            | "transition.options"
            | "transition.timing"
            | "transition.applyAll"
            | "animation.clear"
            | "section.rename"
            | "section.remove"
            | "animation.set"
            | "animation.add"
            | "animation.remove"
            | "animation.timing"
            | "animation.options"
            | "animation.sound"
            | "animation.painterApply"
    )
}
