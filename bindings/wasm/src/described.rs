//! What each command does and what each read command answers, for the model choosing a command
//! (`KitCommand.description`, `output_schema`; kition-sdk `testing::check_commands`).
use serde_json::Value;

/// Read commands that answer nothing a model reads.
pub const NO_OUTPUT: &[(&str, &str)] = &[
    ("window.next", "changes the editor's selection, mode or view and answers nothing to read"),
    ("edit.deselectAll", "changes the editor's selection, mode or view and answers nothing to read"),
    ("text.exit", "changes the editor's selection, mode or view and answers nothing to read"),
    ("text.move", "changes the editor's selection, mode or view and answers nothing to read"),
    ("text.select", "changes the editor's selection, mode or view and answers nothing to read"),
    ("text.selectAll", "changes the editor's selection, mode or view and answers nothing to read"),
    ("text.selectWord", "changes the editor's selection, mode or view and answers nothing to read"),
    ("text.selectParagraph", "changes the editor's selection, mode or view and answers nothing to read"),
    ("view.closeMaster", "changes the editor's selection, mode or view and answers nothing to read"),
    ("animation.painter", "changes the editor's selection, mode or view and answers nothing to read"),
    ("table.selectCells", "changes the editor's selection, mode or view and answers nothing to read"),
    ("media.play", "changes the editor's selection, mode or view and answers nothing to read"),
    ("media.pause", "changes the editor's selection, mode or view and answers nothing to read"),
    ("media.toggle", "changes the editor's selection, mode or view and answers nothing to read"),
    ("media.stop", "changes the editor's selection, mode or view and answers nothing to read"),
    ("media.seek", "changes the editor's selection, mode or view and answers nothing to read"),
];

pub fn describe(id: &str) -> &'static str {
    match id {
        "file.new" => "Starts a new presentation, from a theme and slide size or blank, replacing the open one in this session.",
        "file.open" => "Opens a .kslide or .pptx file from the workspace as the presentation in this session.",
        "file.openBytes" => "Opens a presentation from base64 `data` named `name` (.kslide or .pptx) instead of a file path.",
        "file.save" => "Saves the presentation to its file, or to `path` in `format` (kslide or pptx).",
        "file.saveAs" => {
            "Saves the presentation to a new file `path` (kslide, pptx, or potx, a PowerPoint template, by extension) and makes it the file being edited."
        }
        "file.saveBytes" => "Answers the presentation encoded as kslide or pptx (base64) without writing a file.",
        "file.export" => {
            "Exports the slides in `format` (pdf, mp4, png, jpg, txt: the slides' text as an outline, or pptx: the whole presentation as a PowerPoint file, for a .kslide that has to open elsewhere, with a `note` of what that file does not hold) without changing the presentation: to `path`, or without it answers the file as base64 `data` (several pictures as outputs). `pages` (\"1-3,5\", from 1) picks slides; a picture without it is the current slide. A parameter that does not apply to the format is refused."
        }
        "file.saveCopy" => {
            "Writes a copy of the presentation in the kit's own format (.kslide) to `path`, or answers it as base64 `data`; the open presentation keeps its file and its unsaved state."
        }
        "file.print" => {
            "Answers the slides to print as one PDF in base64 `data` for the host's print: `pages` (\"1-3,5\", from 1; else every slide shown), `copies` times over, as slides, notes pages or handouts."
        }
        "file.render" => {
            "Answers one slide as a PNG (base64) with its size in pixels (`pixelWidth`, `pixelHeight`), the agent's preview: `target.slide` (from 1) or `target.slideId`, or a slide_check diagnostic's `target` as it is (`{part, objectId, path}`: the object it is about, with a little of the slide around it, or the slide `part` names when it is about the slide), else the first slide, never the current one; `scale` pixels per point (default 1, at most 16), brought down so the longest side is at most `maxSize` pixels; date fields show 2000-01-01, so the same call answers the same bytes. `edit: true` draws placeholder prompts as the editor does. Without `click` the slide is drawn with every shape shown; `click: n` draws it as the slide show shows it after n clicks of its animations (0: as it comes up, with what starts before any click played), and `clicks` answers how many clicks the slide has."
        }
        "file.close" => "Closes the presentation in this session.",
        "file.properties" => {
            "Answers the presentation's facts (slides, hidden slides, slide size, sections, comments, layouts, masters) and its metadata (title, subject, author, keywords, comments, category, company); with `set` it changes those metadata fields in one undoable edit."
        }
        "file.recovery.save" => "Writes an AutoRecover copy of the presentation to the host's recovery folder now.",
        "file.recovery.list" => "Lists the AutoRecover copies in the host's recovery folder (uid, path, title, saved time).",
        "file.recovery.open" => "Opens every AutoRecover copy as a recovered presentation.",
        "file.recovery.discard" => {
            "Deletes the AutoRecover copy `uid` names (the number `file.recovery.list` answers), or every copy when `uid` is left out; a `uid` that names no copy is refused and deletes nothing."
        }
        "file.revert" => "Throws away unsaved changes and reloads the presentation from its file.",
        "window.next" => "Switches the editor to the next open presentation window (or window `index`).",
        "edit.undo" => {
            "Takes back the caller's last edit (the person's, or the agent's with `scope: \"agent\"`), leaving the other's edits in place."
        }
        "edit.redo" => "Applies again the edit the caller's last undo took back, in the same scope as `edit.undo`.",
        "edit.cut" => "Removes the selected shapes (or with `scope: \"slides\"` the selected slides) and puts them on the clipboard.",
        "edit.copy" => "Copies the selected shapes or slides to the clipboard and answers their plain text.",
        "edit.paste" => "Pastes the clipboard (or `text` as plain text) onto the current slide, or as slides with `scope: \"slides\"`.",
        "edit.pasteText" => "Pastes `text` (or the clipboard) taking the destination's formatting instead of the source's.",
        "edit.duplicate" => "Duplicates shapes in place, slightly offset. Applies to the shapes in `ids` or else the selection.",
        "edit.delete" => {
            "Deletes shapes, or the selected slides with `scope: \"slides\"`. Applies to the shapes in `ids` or else the selection; with nothing selected it deletes nothing."
        }
        "edit.selectAll" => "Selects every shape on the current slide and answers their ids.",
        "edit.deselectAll" => "Clears the selection on the current slide.",
        "edit.select" => {
            "Selects the shapes in `ids` for selection-based commands; `add`/`toggle` change the selection instead of replacing it. Answers the selection."
        }
        "slide.new" => {
            "Adds a slide with a layout (its type such as title, titleAndContent, blank, or a custom layout's layout:<identity>, as slide_inspect reads a slide's `layout`) at position `at` (from 1; else after the current slide) and answers its `id`. The later steps of the same call act on the new slide; a later call names it by that id in `target`."
        }
        "slide.duplicate" => {
            "Duplicates the slides in `ids` (else the selected slides, else the current one) after the last of them and answers the copies' `ids`."
        }
        "slide.delete" => "Deletes the slides in `ids` (else the selected slides, else the current one).",
        "slide.move" => {
            "Moves the slides in `ids` (else the current one) together to position `to` (from 1): they keep their deck order, and the first of them is at `to` afterwards. Answers their `ids`."
        }
        "slide.go" => "Makes slide `index` (from 0) or slide id `id` the current slide, which selection-based commands act on.",
        "slide.next" => "Makes the next slide current and answers its index.",
        "slide.previous" => "Makes the previous slide current and answers its index.",
        "slide.first" => "Makes the first slide current and answers its index (0).",
        "slide.last" => "Makes the last slide current and answers its index.",
        "slide.selectSlides" => {
            "Selects slides by id or index (from 0) in the slide panel, for slide-scope commands such as `edit.cut {scope: \"slides\"}`. Answers the selection."
        }
        "slide.hide" => {
            "Hides the slides in `ids` (else the selected slides, else the current one) from the slide show, or shows them again with `hidden: false`."
        }
        "slide.layout" => {
            "Applies a layout (its type, such as titleAndContent, or a custom layout's layout:<identity>) to the slides in `ids` (else the selected slides, else the current one), keeping placeholder content."
        }
        "slide.reset" => "Resets the placeholders of slide `id` (else the current one) to their layout's position, size and formatting.",
        "slide.notes" => {
            "Sets the speaker notes of slide `id` (else the current one) to `text`, a plain string; a line break in it starts a paragraph and \"\" clears the notes."
        }
        "slide.rename" => "Sets the name of slide `id` (else the current one).",
        "section.add" => {
            "Adds a section starting at slide `slide` (its id, else the current slide), optionally named, and answers the section's `id`."
        }
        "section.rename" => "Renames the section `id` names (its id, as slide_inspect lists the deck's sections) to `name`.",
        "section.remove" => "Removes section `id`, keeping its slides unless `slides: true`.",
        "section.removeAll" => "Removes every section; the slides stay.",
        "section.move" => "Moves section `id` with its slides to section position `to` (from 1).",
        "slide.fromOutline" => {
            "Adds slides from an outline `text`, a plain string: each top-level line becomes a slide title and the lines under it, indented by a tab, its bullets. They go after the current slide (the run's `target`), in the outline's order, at the end when that is the last one."
        }
        "shape.insert" => {
            "Inserts a preset shape (rect, roundRect, ellipse, rightArrow, star5, …; see `shape.presets`) on the current slide at `frame` {x, y, width, height} in points, with optional text and the preset's `adjust` values (as `geometry.adjust` reads them), selects it and answers its id."
        }
        "shape.presets" => "Lists the preset shapes `shape.insert` and `shape.change` take, with label and category.",
        "textBox.insert" => {
            "Inserts a text box at `frame` {x, y, width, height} in points on the current slide with optional `text`, selects it and answers its id."
        }
        "image.insert" => "Inserts a picture from a workspace file or base64 `data` on the current slide, at `frame` or fitted to the slide.",
        "table.insert" => {
            "Inserts a table of `rows` × `columns` (left out: the size of `data`) on the current slide, at `frame` or centered, its cells filled from `data` row by row."
        }
        "chart.insert" => {
            "Inserts a chart (column, bar, line, pie, waterfall, funnel, treemap, combo, …) with categories and series (each with an optional color, combo `kind` and waterfall totals) on the current slide; format.fontSize, format.color, format.bold and format.fontName on it format its text."
        }
        "audio.insert" => "Inserts an audio clip from a workspace file or base64 `data` on the current slide.",
        "video.insert" => "Inserts a video from a workspace file or base64 `data` on the current slide.",
        "artText.insert" => "Inserts art text in one of the gallery styles on the current slide.",
        "field.insertSlideNumber" => {
            "Inserts a slide-number field in the text being edited; with no text being edited, shows the slide number on every slide, as slide.headerFooter does."
        }
        "field.insertDateTime" => {
            "Inserts the date and time as a field in the text being edited, in a `format`; with no text being edited, shows the date on every slide, as slide.headerFooter does."
        }
        "symbol.insert" => "Inserts `text` (special characters) at the text insertion point.",
        "link.insert" => {
            "Adds a link to a URL or to the slide whose id is `slide` on the selected text or on the shapes in `ids`; with nothing selected inserts `text` as a link."
        }
        "chart.type" => "Changes the chart `id` (else the selected chart) to another chart type, keeping its data; an unknown type is refused.",
        "chart.data" => {
            "Replaces the categories and series values (and any series color, `kind` or waterfall totals given) of chart `id` (else the selected chart)."
        }
        "chart.options" => {
            "Sets which chart elements show (title, legend position, data labels, gridlines), the colour palette (colorful1–4, monochrome1–13; others are refused), series colours, gap width and overlap of the selected or named chart."
        }
        "smartGraphic.insert" => {
            "Inserts a smart graphic (list, process, cycle with arrows, hierarchy with connecting lines, pyramid, matrix) built from `items` in `frame` (else the lower slide) on the current slide, as a group: shape.fill, shape.line, shape.effects and format.* on the group format all its shapes."
        }
        "actionButton.insert" => "Inserts an action button (back, forward, home, …) that moves through the slide show when clicked.",
        "shape.connect" => {
            "Draws a connector between shapes `from` and `to` (at given connection sites or the closest pair) that follows them when they move."
        }
        "shape.freeform" => "Draws a freeform line or closed filled shape through `points` (slide points), optionally smoothed into curves.",
        "shape.sites" => "Answers the connection sites of shape `id` as [x, y] slide points, numbered as `shape.connect` takes them.",
        "shape.move" => {
            "Moves shapes by `dx`/`dy` or to `x`/`y` in slide points (a group member too; its group's box follows). Applies to the shapes in `ids` or else the selection."
        }
        "shape.resize" => {
            "Sets the width and/or height in points, optionally keeping the aspect ratio. Applies to the shapes in `ids` or else the selection."
        }
        "shape.delete" => "Deletes the shapes in `ids`.",
        "shape.setFrame" => {
            "Sets position and size exactly: the members of `frame` given ({x, y, width, height, rotation, flipH, flipV} in slide points and degrees, as slide.inspect reads a shape's `frame`, a group member's too). Applies to the shapes in `ids` or else the selection."
        }
        "shape.rotate" => "Rotates to `rotation` degrees clockwise, or by `by` degrees. Applies to the shapes in `ids` or else the selection.",
        "shape.flip" => "Flips horizontally or vertically. Applies to the shapes in `ids` or else the selection.",
        "shape.adjust" => {
            "Sets a preset shape's adjustment handle `index` (corner radius, arrow head size) to `value`. Applies to the shapes in `ids` or else the selection."
        }
        "shape.change" => "Changes the preset geometry (keeping text, fill and size). Applies to the shapes in `ids` or else the selection.",
        "shape.fill" => "Sets the fill: a color, none, a gradient, a picture or a pattern. Applies to the shapes in `ids` or else the selection.",
        "shape.line" => {
            "Sets the outline: color or none, width in points, dash, caps, joins and arrowheads. Applies to the shapes in `ids` or else the selection."
        }
        "shape.effects" => {
            "Sets shadow, glow, soft edges, reflection, bevel or 3-D rotation effects. The shadow presets: `outer` is Offset: Bottom Right (black at 40 %, blurred 4 pt, 3 pt down and right; subtle by design), `bottom` is Offset: Bottom, `center` is Offset: Center; give {color, blur, distance, angle} (points, degrees) for a stronger one. Applies to the shapes in `ids` or else the selection."
        }
        "shape.quickStyle" => "Applies a theme quick style (0..41: style row × accent color). Applies to the shapes in `ids` or else the selection.",
        "shape.rename" => "Sets the name of shape `id` (else the selected shape), as shown in the selection pane.",
        "shape.altText" => {
            "Sets the alternative text (`altText`, \"\" for none) and whether the shapes are decorative (`decorative`); the one left out stays as it is. Applies to the shapes in `ids` or else the selection."
        }
        "shape.hide" => "Shows or hides shapes on the slide. Applies to the shapes in `ids` or else the selection.",
        "shape.lock" => "Locks shapes against moving and editing, or unlocks them. Applies to the shapes in `ids` or else the selection.",
        "shape.setDefault" => "Makes the formatting of shape `id` (else the selected shape) the default for new shapes drawn in this session.",
        "image.crop" => "Crops pictures by fractions (0..1) of each edge. Applies to the shapes in `ids` or else the selection.",
        "image.adjust" => {
            "Sets picture brightness, contrast, saturation, grayscale, opacity or recolor. Applies to the shapes in `ids` or else the selection."
        }
        "image.reset" => "Removes the crop and corrections from pictures. Applies to the shapes in `ids` or else the selection.",
        "image.change" => {
            "Replaces the picture with another file or base64 data, keeping size and position. Applies to the shapes in `ids` or else the selection."
        }
        "media.options" => {
            "Sets audio/video playback options (autoplay, loop, volume, acrossSlides, hide, fullScreen, trim, fade, rewind). Applies to the shapes in `ids` or else the selection."
        }
        "drawing.describe" => {
            "Answers the drawing objects (shapes, text boxes, connectors, groups, charts) in KitDrawing form: geometry, frame, fill, stroke, text. Without `ids`, the selection, else every object on the current slide, with that slide's id as `slide`. Name the slide with the run's `target` or the step's `at.part`; otherwise it is the one an earlier step went to, the one the editor shows, or the first. In Slide Master view it is the layout or master shown, and `slide` is left out."
        }
        "drawing.insert" => {
            "Inserts a KitDrawing object (shape, text box or chart) from geometry, frame, fill, stroke and text on the current slide and answers its id."
        }
        "drawing.delete" => "Deletes the objects in `ids`: drawing objects, tables, pictures, media and groups.",
        "drawing.transform" => {
            "Sets the frame of the one object `ids` names ({ids: [one id], frame}: one call per object), or moves (dx, dy), rotates or flips the objects `ids` names."
        }
        "drawing.format" => "Sets fill, stroke or geometry of drawing objects by KitDrawing ids.",
        "drawing.text" => {
            "Sets the text (paragraphs with runs), body properties and warp of the drawing objects in `ids`; of the table `ids` names, with `cells` the words of all its cells, with `cell` one cell's text. New words keep the look of those they replace: give a member of a run or a paragraph only to change it."
        }
        "drawing.arrange" => "Moves drawing objects to the front, back, forward or backward in the stacking order.",
        "drawing.reconnect" => "Moves one end of the connector `ids` names to another object's site or to a point.",
        "drawing.connect" => {
            "Draws a connector of a given geometry between drawing objects `from` and `to`, with its `stroke` and `effects` as drawing.format takes them, and answers its id."
        }
        "drawing.group" => "Groups two or more drawing objects on the slide into one group and answers its id.",
        "drawing.ungroup" => "Ungroups the groups in `ids` into their members.",
        "drawing.chart" => "Changes the charts in `ids`: their kind, title, legend, data labels, text (size, colour, font, weight), axes or data.",
        "drawing.ink" => "Draws ink strokes (pen, pencil or highlighter) through `points` on the current slide.",
        "drawing.erase" => "Deletes the ink strokes a path, or a circle at `x`, `y`, touches, and an ink layer with its last stroke.",
        "ink.pen" => "Selects the pen ink tool in the editor with a color and width; answers the tool state.",
        "ink.pencil" => "Selects the pencil ink tool in the editor; answers the tool state.",
        "ink.highlighter" => "Selects the highlighter ink tool in the editor; answers the tool state.",
        "ink.eraser" => "Selects the ink eraser in the editor; answers the tool state.",
        "ink.select" => "Leaves inking in the editor and goes back to selecting; answers the tool state.",
        "ink.state" => "Answers the editor's current ink tool, color and width.",
        "arrange.bringToFront" => "Brings shapes to the front of the stacking order. Applies to the shapes in `ids` or else the selection.",
        "arrange.bringForward" => "Brings shapes one step forward in the stacking order. Applies to the shapes in `ids` or else the selection.",
        "arrange.sendBackward" => "Sends shapes one step backward in the stacking order. Applies to the shapes in `ids` or else the selection.",
        "arrange.sendToBack" => "Sends shapes to the back of the stacking order. Applies to the shapes in `ids` or else the selection.",
        "arrange.reorder" => "Puts shape `id` at position `index` in the slide's stacking order (0 is the back).",
        "arrange.group" => "Groups the shapes into one group. Applies to the shapes in `ids` or else the selection.",
        "arrange.ungroup" => "Ungroups the selected groups into their members. Applies to the shapes in `ids` or else the selection.",
        "arrange.regroup" => "Groups again the shapes that were last ungrouped.",
        "arrange.align" => {
            "Aligns shapes' edges or centers: `{\"ids\": [\"shape:…\"], \"horizontal\": \"left\" | \"center\" | \"right\", \"vertical\": \"top\" | \"center\" | \"bottom\", \"to\": \"slide\" | \"selection\"}`, with `horizontal`, `vertical` or both; `to` is what they line up with, the slide or the bounds of the shapes together (default: the slide for one shape, the selection for several). Without `ids` it aligns the selection."
        }
        "arrange.distribute" => {
            "Spaces shapes evenly across or down the slide or the selection. Applies to the shapes in `ids` or else the selection."
        }
        "arrange.rotateLeft" => "Rotates shapes 90° counter-clockwise. Applies to the shapes in `ids` or else the selection.",
        "arrange.rotateRight" => "Rotates shapes 90° clockwise. Applies to the shapes in `ids` or else the selection.",
        "arrange.flipHorizontal" => "Flips shapes horizontally. Applies to the shapes in `ids` or else the selection.",
        "arrange.flipVertical" => "Flips shapes vertically. Applies to the shapes in `ids` or else the selection.",
        "arrange.nudge" => "Moves shapes by `dx`/`dy` points, as the arrow keys do. Applies to the shapes in `ids` or else the selection.",
        "shape.merge" => "Merges shapes (union, combine, fragment, intersect, subtract) into new shapes; the first shape gives the formatting.",
        "text.edit" => {
            "Starts editing the text of shape `id` (or a table cell, or the notes) with the insertion point at a paragraph and character, for the `text.*` typing commands."
        }
        "text.exit" => "Stops editing text and selects the shape that was edited.",
        "text.insert" => {
            "Types `text` at the insertion point of the text being edited (`\\n` starts a paragraph). Needs `text.edit` first; to replace a shape's whole text use `text.set`."
        }
        "text.delete" => "Deletes a character or word backward or forward from the insertion point of the text being edited.",
        "text.move" => {
            "Moves the insertion point of the text being edited (left, right, word, line, paragraph, start, end), extending the selection with `extend`."
        }
        "text.select" => "Selects text from `anchor` to `caret` ([paragraph, character]) in the text being edited.",
        "text.selectAll" => "Selects all the text of the shape being edited.",
        "text.selectWord" => "Selects the word at the insertion point (or at `at`) in the text being edited.",
        "text.selectParagraph" => "Selects the paragraph at the insertion point (or at `at`) in the text being edited.",
        "text.set" => {
            "Replaces all the text of shape `id` (or a table cell) with `text`, keeping the first run's formatting. The way to write a shape's text without `text.edit`."
        }
        "text.get" => "Answers the text of shape `id` (else the selected shape) as plain text and as paragraphs with runs.",
        "format.bold" => "Turns bold on or off (toggles without `on`) for the selected text or the whole text of shapes in `ids`.",
        "format.italic" => "Turns italic on or off for the selected text or the whole text of shapes in `ids`.",
        "format.underline" => "Turns underline on or off, in a style, for the selected text or the whole text of shapes in `ids`.",
        "format.strikethrough" => "Turns single or double strikethrough on or off for the selected text or shapes in `ids`.",
        "format.superscript" => "Turns superscript on or off for the selected text or shapes in `ids`.",
        "format.subscript" => "Turns subscript on or off for the selected text or shapes in `ids`.",
        "format.fontName" => {
            "Sets the font family of the selected text or the whole text of shapes in `ids`; the answer says when this machine lacks the font and what draws it."
        }
        "format.fontSize" => "Sets the font size in points of the selected text or shapes in `ids`.",
        "format.increaseFontSize" => "Increases the font size one step of the size list for the selected text or shapes in `ids`.",
        "format.decreaseFontSize" => "Decreases the font size one step of the size list for the selected text or shapes in `ids`.",
        "format.color" => {
            "Sets the font color (hex, a theme color such as accent1, or a scheme color with modifiers) of the selected text or the whole text of shapes in `ids`."
        }
        "format.highlight" => "Sets or removes the text highlight color of the selected text or shapes in `ids`.",
        "format.case" => "Changes the case (sentence, lower, upper, title, toggle) of the selected text or shapes in `ids`.",
        "format.caps" => "Sets small caps or all caps (or none) for the selected text or shapes in `ids`.",
        "format.spacing" => "Sets character spacing in points for the selected text or shapes in `ids`.",
        "format.clear" => "Removes character formatting from the selected text or shapes in `ids`, back to the placeholder's style.",
        "format.textShadow" => "Turns a text shadow on or off for the selected text or shapes in `ids`.",
        "format.textOutline" => "Sets a text outline color and width (or none) for the selected text or shapes in `ids`.",
        "format.transform" => "Applies an art text warp (arch, circle, wave, inflate, …) to shapes in `ids` or the selection.",
        "format.align" => {
            "Sets paragraph alignment (auto, left, center, right, justify; a justified paragraph's last line by `alignLast` and its spread by `justifyBy`) of the selected paragraphs or the shapes in `ids`."
        }
        "format.rtl" => "Sets right-to-left (or left-to-right) paragraph direction for the selected paragraphs or shapes in `ids`.",
        "format.alignLeft" => "Aligns the selected paragraphs, or shapes in `ids`, left.",
        "format.alignCenter" => "Centers the selected paragraphs, or shapes in `ids`.",
        "format.alignRight" => "Aligns the selected paragraphs, or shapes in `ids`, right.",
        "format.justify" => "Justifies the selected paragraphs, or shapes in `ids`.",
        "format.bullets" => "Turns bullets on or off, with a character, color and size, for the selected paragraphs or shapes in `ids`.",
        "format.numbering" => "Turns numbering on or off, with a scheme and start number, for the selected paragraphs or shapes in `ids`.",
        "format.indent" => "Raises the list level of the selected paragraphs or shapes in `ids` by one.",
        "format.outdent" => "Lowers the list level of the selected paragraphs or shapes in `ids` by one.",
        "format.lineSpacing" => "Sets line spacing as a multiple or exact points for the selected paragraphs or shapes in `ids`.",
        "format.paragraph" => "Sets paragraph alignment, indents and spacing before/after for the selected paragraphs or shapes in `ids`.",
        "format.verticalAlign" => "Sets the vertical alignment of text (top, center, bottom) in shapes in `ids` or the selection.",
        "format.direction" => {
            "Sets text direction (horizontal, vertical, vertical270, stacked, eastAsianVertical, mongolianVertical) in shapes in `ids` or the selection."
        }
        "format.columns" => "Sets the number of text columns and their spacing in shapes in `ids` or the selection.",
        "format.autofit" => "Sets autofit: none, shrink text on overflow, or resize the shape to fit the text, for shapes in `ids` or the selection.",
        "format.wrap" => "Turns text wrapping inside the shape on or off for shapes in `ids` or the selection.",
        "format.insets" => {
            "Sets the text body's insets, the text's distance from the shape's edges in points (`left`, `top`, `right`, `bottom`), for shapes in `ids` or the selection."
        }
        "format.painter" => {
            "Picks up the formatting of shape `id` (else of the text being edited or the selected shape) for `format.painterApply` (`sticky` keeps it for several applies)."
        }
        "format.painterApply" => "Applies the formatting picked up by `format.painter` to the shapes in `ids` or the selection.",
        "format.state" => {
            "Answers the formatting at the selection: at the top level the values the text has set (`null` when inherited), which format.fontName, format.fontSize, format.bold, format.align and format.paragraph take back as they are; under `effective` the values in effect after inheritance (font, size, bold, italic, alignment, bullets, …), read only, as the ribbon shows them."
        }
        "theme.set" => "Applies a theme by name (see `theme.list`) to the whole presentation.",
        "theme.list" => "Lists the themes, color schemes and font schemes the design commands take.",
        "theme.colors" => {
            "Applies a color scheme by name, or sets theme colors (dark1, light1, dark2, light2, accent1…accent6, hyperlink, followedHyperlink), each a colour object ({\"rgb\": \"#RRGGBB\"}, a system, preset, CMYK, Lab or spot colour, with its alpha and mods; not a theme slot); a name of your own given with the colors names the set. It answers the theme's scheme as {name, colors, colorMap?}, each slot the colour object it stores, and colorMap the slots text1, background1, text2 and background2 name when they are not the usual ones; with no parameters it only reads it."
        }
        "theme.fonts" => "Applies a font scheme by name, or sets the major (heading) and minor (body) fonts; the answer says when a font is missing.",
        "font.embed" => {
            "Embeds a TrueType or OpenType font (or collection) from a workspace file or base64 `data` in the presentation, so its text is drawn with it and a .pptx saved from it carries it; answers the family names it is embedded under (each face's family, name ID 1: the one the deck already uses, else the English one). A font whose licence forbids embedding (OS/2 fsType) is refused; one embedded already changes nothing."
        }
        "slide.background" => {
            "Sets the background of slide `id` (else the current one) to a color, gradient, picture or style, or resets it to the layout's; with `all` it is applied to all (Apply to All): the slide masters and layouts take it and the slides drop their own, so slides added later have it too."
        }
        "slide.hideBackgroundGraphics" => {
            "Hides or shows the master's background graphics on slide `id` (else the current one); without `hidden` it toggles."
        }
        "slide.size" => "Sets the slide size by preset or width/height in points, scaling content to maximize or ensure fit.",
        "slide.headerFooter" => "Turns date, slide number and footer placeholders on or off (and sets their text) on the current or all slides.",
        "view.slideMaster" => "Opens slide master view on a master or layout, so edits apply to it.",
        "view.closeMaster" => "Leaves slide master view and goes back to the slides.",
        "master.insertLayout" => "Adds a new layout to the current master in slide master view.",
        "master.renameLayout" => "Renames the layout `layout` names (its type or layout:<identity>).",
        "master.deleteLayout" => "Deletes the layout `layout` names (its type or layout:<identity>); refused while slides use it.",
        "master.insertPlaceholder" => {
            "Inserts a placeholder (content, text, picture, chart, table, media) on the layout `layout` names (its type or layout:<identity>), or without `layout` on the layout being edited in slide master view, and answers its id."
        }
        "transition.set" => {
            "Sets the transition into the slides in `ids` (else the selected slides, else the current one): none, morph, fade, push, wipe, …"
        }
        "transition.options" => {
            "Sets the transition's effect option (such as the direction) on the slides in `ids` (else the selected slides, else the current one)."
        }
        "transition.timing" => {
            "Sets transition duration, advance on click and automatic advance after a time on the slides in `ids` (else the selected slides, else the current one)."
        }
        "transition.sound" => {
            "Sets the sound a transition plays on the slides in `ids` (else the selected slides, else the current one): one of the kit's own by its name (chime, applause, click, …), a sound file, or null for none."
        }
        "transition.applyAll" => "Applies the transition and timing of slide `id` (else the current slide) to every slide.",
        "transition.list" => "Lists the transitions `transition.set` takes, with category, default duration and effect options.",
        "animation.set" => {
            "Replaces the animations of shapes in `ids` or the selection with one effect (see `animation.list`), or only the animation `index` or the ones `indices` list (not both), each keeping its place and trigger, and its start and delay unless given; a `customPath` motion path goes through `points` ([[dx, dy]] in points from the shape's place), straight or `smooth`, open or `closed`."
        }
        "animation.add" => {
            "Adds an animation effect to shapes in `ids` or the selection, after their existing ones, with start, duration and delay; a `customPath` motion path goes through `points` ([[dx, dy]] in points from the shape's place)."
        }
        "animation.remove" => "Removes animation `index` or the ones `indices` list (not both) on the slide, or all animations of shapes in `ids`.",
        "animation.move" => "Moves animation `index` to position `to` in the slide's animation order.",
        "animation.timing" => {
            "Sets start (on click, with or after previous), duration and delay of animation `index`, of the ones `indices` list (not both) or of the selected shapes' animations. Appear and Disappear happen at once and take no duration, as a .pptx stores none for them: a duration given to them stays 0."
        }
        "animation.options" => {
            "Sets, for animation `index`, the ones `indices` list (not both) or the selected shapes' animations, the effect option (a word from its effect's options), text build (as one, by paragraph, word or letter), a Wheel's spokes, the colour or amount an emphasis changes to, what happens after it (dim, hide) and how it starts, ends and turns back; a value the effect does not take is refused."
        }
        "animation.sound" => {
            "Sets the sound that plays with animation `index`, the ones `indices` list (not both) or the animations of the shapes in `ids` or the selection: one of the kit's own by its name (chime, applause, click, …), a sound file, or null for none."
        }
        "animation.clear" => "Removes every animation from slide `id` (else the current one).",
        "animation.painter" => "Picks up the animations of a shape for `animation.painterApply`.",
        "animation.painterApply" => "Applies the animations picked up by `animation.painter` to shapes in `ids` or the selection.",
        "animation.list" => {
            "Lists the animation effects the animation commands take, with class (entrance, emphasis, exit, path, media), options and a Wheel's spokes."
        }
        "animation.get" => {
            "Answers the animations on slide `id` in playing order. Without `id`, on the slide the run is on: the one its `target` names, or an earlier step's `at.part`, `slide.new` or `slide.duplicate` without `ids` went to. A run on none is refused when the presentation has several."
        }
        "table.state" => "Answers the selected or named table's selected cells, rows, columns and style options, or null when no table is selected.",
        "table.cellFormat" => {
            "Sets the vertical alignment (`verticalAlign`), the text insets (`insets`) and the borders of the selected (or given) cells of a table."
        }
        "table.border" => "Sets borders on edges (all, outside, inside, top, …) of the selected or given cells of a table.",
        "table.clearCells" => "Clears the text of the given (else selected) cells of a table.",
        "table.insertRowAbove" => {
            "Inserts a row above row `row` (from 0, else the selected row) of the table `id` or the selected table, looking as that row; with `cells` a row for each list of texts, with those words in it."
        }
        "table.insertRowBelow" => {
            "Inserts a row below row `row` (from 0, else the selected row) of the table, looking as that row; with `cells` a row for each list of texts, with those words in it."
        }
        "table.insertColumnLeft" => "Inserts a column left of column `column` (from 0, else the selected column) of the table.",
        "table.insertColumnRight" => "Inserts a column right of column `column` (from 0, else the selected column) of the table.",
        "table.deleteRow" => "Deletes row `row` (from 0, else the selected rows) of the table.",
        "table.deleteColumn" => "Deletes column `column` (from 0, else the selected columns) of the table.",
        "table.merge" => "Merges the cells from [row, col] `from` to `to` (from 0) into one cell.",
        "table.split" => "Splits a merged cell at [row, col] back into its cells.",
        "table.style" => "Applies a table style (medium2Accent1, light1Accent2, grid, none, …) to the table.",
        "table.options" => "Turns table style options on or off: header row, total row, banded rows, first/last column, banded columns.",
        "table.cellFill" => {
            "Sets the fill (`{color}` or `{none: true}`, as drawing.format takes one) of the given, selected or all cells of a table."
        }
        "table.distributeRows" => "Makes the table's rows the same height.",
        "table.distributeColumns" => "Makes the table's columns the same width.",
        "table.columnWidth" => "Sets the width in points of column `column` (from 0) of the table.",
        "table.rowHeight" => "Sets the height in points of row `row` (from 0) of the table.",
        "table.selectCells" => "Selects table cells from [row, col] `from` to `to` (from 0) for cell commands.",
        "comment.add" | "comment.reply" | "comment.edit" | "comment.delete" | "comment.resolve" | "comment.move" | "comment.list" => {
            shared_comments().iter().find(|command| command.id == id).map_or("", |command| command.description.as_str())
        }
        "comment.goto" => {
            "Shows comment thread `id`: goes to its slide and selects its shape, and answers its slide's id (`page`); a thread whose slide is gone has none."
        }
        "comment.next" => {
            "Shows the next comment thread in deck order after thread `id` (else after the current slide), wrapping; null without threads."
        }
        "comment.previous" => {
            "Shows the previous comment thread in deck order before thread `id` (else before the current slide), wrapping; null without threads."
        }
        "view.comments" => "Shows or hides the comments (`value`, else the other way) in this session and answers whether they are shown.",
        "comment.anchor" => {
            "Answers the selected text (or the word at the caret), shapes, or point (`x`, `y`), else the current slide, as a comment anchor of object ids and the slide's id (`page`), for a host that keeps comment threads and for `comment.add`."
        }
        "comment.place" => {
            "Answers where each comment anchor in `anchors` is now: whether its object is found, its slide, and its shape's frame or point (in points)."
        }
        "accessibility.check" => "Lists accessibility issues (missing slide titles, missing alt text, reading order) by slide and shape.",
        "spelling.check" => "Lists the words not in the built-in word list, by slide and shape.",
        "show.fromStart" => "Starts the slide show from the first slide.",
        "show.fromCurrent" => "Starts the slide show from the current slide.",
        "show.setup" => {
            "Sets slide show options: presenter or kiosk mode, looping, narration, animations, timings, media controls and the slides it shows (a range or a custom show)."
        }
        "show.customShow" => "Creates or replaces a custom show named `name` from the slides in `slides` (their ids), or deletes it.",
        "file.inspect" => {
            "Answers the presentation: slides with ids, titles, layouts and shape counts, sections, layouts, the current slide and selection, slide size, document properties, theme and fonts. Start here."
        }
        "slide.inspect" => {
            "Answers one slide (`index` from 0, else the current one): its shapes with ids, kinds, boxes, text (`shownText` too where a field, such as a slide number, shows something else than the text saved for it) and fills (a group's children with their boxes on the slide), plus animations, transition, notes and comments. An agent's read leaves the current slide and the selection as they were: name the slide in later calls (the run's `target` or a step's `at.part`)."
        }
        "shape.inspect" => "Answers the full properties of shape `id` with its effective formatting.",
        "command.list" => "Lists the kit's commands with labels, parameters and whether they are enabled, filtered by a substring.",
        "media.play" => "Plays the audio or video `id` (else the one on the slide) in the editor, from `start` milliseconds.",
        "media.pause" => "Pauses the audio or video `id` (else the one on the slide) in the editor.",
        "media.toggle" => "Plays or pauses the audio or video `id` (else the one on the slide) in the editor.",
        "media.stop" => "Stops the audio or video `id` (else the one on the slide) and rewinds it.",
        "media.seek" => "Moves the playback position of the audio or video `id` to `time` milliseconds.",
        "media.info" => "Answers the audio or video `id` (else the one on the slide): name, content type, size, duration and playback options.",
        "media.posterFrame" => "Sets the video's poster frame to the frame at `time` (else the current position).",
        "media.gifPlay" => "Plays or pauses the animated GIF `id` (else the one on the slide) in the editor.",
        "presence.selection" => "Answers the selection in the form collaborators' presence shows it (slide and objects).",
        "presence.locate" => {
            "Answers where the objects in `ids` are drawn, as `{id, area: {x, y, width, height}}` in slide points (read only), for showing collaborators' cursors."
        }
        _ => "",
    }
}

pub fn output(id: &str) -> Option<Value> {
    if let Some(command) = shared_comments().iter().find(|command| command.id == id) {
        return command.output_schema.clone();
    }
    let schema = match id {
        "file.saveBytes" => r#"{"type":"object","additionalProperties":true,"properties":{"bytes":{"type":"integer"},"data":{"type":"string"}}}"#,
        "file.export" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"data":{"type":"string","description":"the file as base64, without path"},"extension":{"type":"string"},"bytes":{"type":"integer"},"outputs":{"type":"array","description":"several pictures without path: {id, suggestedName, mime, size}, taken with takeOutput"},"path":{"type":"string"},"files":{"type":"array","items":{"type":"string"}},"note":{"type":"string","description":"pptx only: what of the presentation the file does not hold; left out when it holds everything"}}}"#
        }
        "file.saveCopy" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"data":{"type":"string","description":"the copy as base64, without path"},"extension":{"type":"string"},"bytes":{"type":"integer"},"path":{"type":"string"}}}"#
        }
        "file.print" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"data":{"type":"string","description":"the pages as a PDF, base64"},"extension":{"type":"string"},"bytes":{"type":"integer"}}}"#
        }
        "file.properties" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"facts":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"label":{"type":"string"},"value":{"type":"string"}}}},"metadata":{"type":"object","additionalProperties":true,"properties":{"title":{"type":"string"},"subject":{"type":"string"},"author":{"type":"string"},"keywords":{"type":"string"},"description":{"type":"string"},"category":{"type":"string"},"company":{"type":"string"}}}}}"#
        }
        "file.render" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"pixelHeight":{"type":"integer"},"png":{"type":"string"},"scale":{"type":"number"},"slide":{"type":"integer"},"slideId":{"type":"integer"},"pixelWidth":{"type":"integer"}}}"#
        }
        "edit.copy" => r#"{"type":"object","additionalProperties":true,"properties":{"text":{"type":"string"}}}"#,
        "edit.selectAll" => r#"{"type":"object","additionalProperties":true,"properties":{"ids":{"type":"array","items":{"type":"integer"}}}}"#,
        "edit.select" => r#"{"type":"object","additionalProperties":true,"properties":{"selected":{"type":"array"}}}"#,
        "slide.go" => r#"{"type":"object","additionalProperties":true,"properties":{"index":{"type":"integer"}}}"#,
        "slide.next" => r#"{"type":"object","additionalProperties":true,"properties":{"index":{"type":"integer"}}}"#,
        "slide.previous" => r#"{"type":"object","additionalProperties":true,"properties":{"index":{"type":"integer"}}}"#,
        "slide.first" => r#"{"type":"object","additionalProperties":true,"properties":{"index":{"type":"integer"}}}"#,
        "slide.last" => r#"{"type":"object","additionalProperties":true,"properties":{"index":{"type":"integer"}}}"#,
        "slide.selectSlides" => r#"{"type":"object","additionalProperties":true,"properties":{"selected":{"type":"array"}}}"#,
        "shape.presets" => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"category":{"type":"string"},"label":{"type":"string"},"name":{"type":"string"}}}}"#
        }
        "shape.sites" => r#"{"type":"array","items":{"type":"array","items":{"type":"number"}}}"#,
        "drawing.describe" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"objects":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"frame":{"type":"json"},"geometry":{"type":"json"},"id":{"type":"string"},"kind":{"type":"string"},"placement":{"type":"json"},"text":{"type":"json"}}}},"slide":{"type":"string","description":"without ids: the slide the objects are on, its id"},"selection":{"type":"object","additionalProperties":true,"properties":{"frame":{"type":"object","additionalProperties":true,"properties":{"mixed":{"type":"boolean"}}},"geometry":{"type":"object","additionalProperties":true,"properties":{"adjust":{"type":"json"},"preset":{"type":"string"}}},"ids":{"type":"array","items":{"type":"string"}},"kind":{"type":"object","additionalProperties":true,"properties":{"mixed":{"type":"boolean"}}},"placement":{"type":"object","additionalProperties":true,"properties":{"kind":{"type":"string"}}},"text":{"type":"object","additionalProperties":true,"properties":{"mixed":{"type":"boolean"}}}}}}}"#
        }
        "ink.pen" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"color":{"type":"object","additionalProperties":true,"description":"the pen's colour, an RGB colour object (rgb)"},"tool":{"type":"string"},"width":{"type":"number"}}}"#
        }
        "ink.pencil" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"color":{"type":"object","additionalProperties":true,"description":"the pen's colour, an RGB colour object (rgb)"},"tool":{"type":"string"},"width":{"type":"number"}}}"#
        }
        "ink.highlighter" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"color":{"type":"object","additionalProperties":true,"description":"the pen's colour, an RGB colour object (rgb)"},"tool":{"type":"string"},"width":{"type":"number"}}}"#
        }
        "ink.eraser" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"color":{"type":"object","additionalProperties":true,"description":"the pen's colour, an RGB colour object (rgb)"},"tool":{"type":"string"},"width":{"type":"number"}}}"#
        }
        "ink.select" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"color":{"type":"object","additionalProperties":true,"description":"the pen's colour, an RGB colour object (rgb)"},"tool":{"type":"string"},"width":{"type":"number"}}}"#
        }
        "ink.state" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"color":{"type":"object","additionalProperties":true,"description":"the pen's colour, an RGB colour object (rgb)"},"tool":{"type":"string"},"width":{"type":"number"}}}"#
        }
        "text.edit" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"at":{"type":"array","items":{"type":"integer"}},"id":{"type":"integer"}}}"#
        }
        "text.get" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"paragraphs":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"level":{"type":"integer"},"text":{"type":"string"}}}},"text":{"type":"string"}}}"#
        }
        "format.painter" => r#"{"type":"object","additionalProperties":true,"properties":{"armed":{"type":"boolean"}}}"#,
        "format.state" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"align":{"oneOf":[{"type":"string"},{"type":"null"}]},"alignLast":{"oneOf":[{"type":"string"},{"type":"null"}]},"justifyBy":{"oneOf":[{"type":"string"},{"type":"null"}]},"bold":{"oneOf":[{"type":"boolean"},{"type":"null"}]},"effective":{"type":"object","additionalProperties":true,"properties":{"align":{"type":"string"},"alignLast":{"oneOf":[{"type":"string"},{"type":"null"}]},"justifyBy":{"oneOf":[{"type":"string"},{"type":"null"}]},"bold":{"type":"boolean"},"bullets":{"type":"boolean"},"fontFamily":{"type":"string"},"fontSize":{"type":"number"},"italic":{"type":"boolean"},"lineSpacing":{"type":"json"},"numbering":{"type":"boolean"},"strikethrough":{"type":"boolean"},"subscript":{"type":"boolean"},"superscript":{"type":"boolean"},"underline":{"type":"boolean"}}},"fontFamily":{"oneOf":[{"type":"string"},{"type":"null"}]},"fontSize":{"oneOf":[{"type":"number"},{"type":"null"}]},"italic":{"oneOf":[{"type":"boolean"},{"type":"null"}]},"lineSpacing":{"type":"json"},"painter":{"type":"boolean"},"strikethrough":{"oneOf":[{"type":"boolean"},{"type":"null"}]},"subscript":{"oneOf":[{"type":"boolean"},{"type":"null"}]},"superscript":{"oneOf":[{"type":"boolean"},{"type":"null"}]},"underline":{"oneOf":[{"type":"boolean"},{"type":"null"}]}}}"#
        }
        "theme.list" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"colorSchemes":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"colors":{"type":"json"},"name":{"type":"string"}}}},"fontSchemes":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"major":{"type":"string"},"minor":{"type":"string"},"name":{"type":"string"}}}},"themes":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"colors":{"type":"json"},"major":{"type":"string"},"minor":{"type":"string"},"name":{"type":"string"}}}}}}"#
        }
        "view.slideMaster" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"kind":{"type":"string"},"layout":{"type":"string","description":"the layout opened, as slide.layout takes it"},"master":{"type":"integer"}}}"#
        }
        "transition.list" => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"category":{"type":"string"},"duration":{"type":"integer"},"id":{"type":"string"},"label":{"type":"string"},"options":{"type":"array","items":{"type":"string"}}}}}"#
        }
        "animation.list" => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"category":{"type":"string"},"id":{"type":"string"},"label":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"spokes":{"type":"array","items":{"type":"integer"}}}}}"#
        }
        "animation.get" => r#"{"type":"array"}"#,
        "comment.goto" => r#"{"type":"object","additionalProperties":true,"properties":{"id":{"type":"string"},"page":{"type":"string"}}}"#,
        "comment.next" | "comment.previous" => {
            r#"{"type":"json","description":"{id, page} of the thread shown, or null when the deck has no thread"}"#
        }
        "view.comments" => r#"{"type":"object","additionalProperties":true,"properties":{"shown":{"type":"boolean"}}}"#,
        "comment.anchor" => r#"{"type":"json"}"#,
        "comment.place" => r#"{"type":"array"}"#,
        "accessibility.check" => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"issue":{"type":"string"},"slide":{"type":"integer"}}}}"#
        }
        "spelling.check" => r#"{"type":"array"}"#,
        "show.fromStart" => r#"{"type":"object","additionalProperties":true,"properties":{"from":{"type":"integer"}}}"#,
        "show.fromCurrent" => r#"{"type":"object","additionalProperties":true,"properties":{"from":{"type":"integer"}}}"#,
        "file.inspect" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"dirty":{"type":"boolean"},"fonts":{"type":"object","additionalProperties":true,"properties":{"major":{"type":"string"},"minor":{"type":"string"}}},"layouts":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"id":{"type":"string","description":"the layout as slide.new and slide.layout take it: its type, or layout:<identity> for a custom layout"},"kind":{"type":"string","description":"the layout type"},"name":{"type":"string"}}}},"media":{"type":"array"},"path":{"type":"json"},"properties":{"type":"json"},"redo":{"type":"json"},"sections":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"id":{"type":"string","description":"section:<identity>"},"name":{"type":"string"},"slides":{"type":"array","items":{"type":"string"}}}}},"selection":{"type":"object","additionalProperties":true,"properties":{"cells":{"type":"json"},"shapes":{"type":"array"},"slide":{"type":"integer"},"slides":{"type":"array"},"target":{"type":"object","additionalProperties":true,"properties":{"kind":{"type":"string"}}},"text":{"type":"json"}}},"slideSize":{"type":"object","additionalProperties":true,"properties":{"width":{"type":"number"},"height":{"type":"number"}}},"slides":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"animations":{"type":"integer"},"hidden":{"type":"boolean"},"id":{"type":"string","description":"slide:<n>"},"layout":{"type":"string","description":"as slide.layout takes it"},"notes":{"type":"string"},"shapes":{"type":"integer"},"title":{"type":"string"},"transition":{"type":"json"}}}},"theme":{"type":"string"},"title":{"type":"string"},"undo":{"type":"json"}}}"#
        }
        "slide.inspect" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"animations":{"type":"array"},"background":{"type":"json"},"comments":{"type":"integer"},"hidden":{"type":"boolean"},"id":{"type":"string","description":"slide:<n>"},"index":{"type":"integer"},"layout":{"type":"string","description":"as slide.layout takes it"},"notes":{"type":"string"},"shapes":{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"fill":{"type":"json"},"frame":{"type":"object","additionalProperties":true,"properties":{"x":{"type":"number"},"y":{"type":"number"},"width":{"type":"number"},"height":{"type":"number"},"rotation":{"type":"number"},"flipH":{"type":"boolean"},"flipV":{"type":"boolean"}}},"geometry":{"type":"object","additionalProperties":true,"properties":{"preset":{"type":"string"}}},"id":{"type":"integer"},"kind":{"type":"string"},"name":{"type":"string"},"text":{"type":"string"}}}},"title":{"type":"string"},"transition":{"type":"json"}}}"#
        }
        "shape.inspect" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"shape":{"type":"object","additionalProperties":true,"properties":{"click":{"type":"json"},"decorative":{"type":"boolean"},"altText":{"type":"string"},"effects":{"type":"json"},"fill":{"type":"json"},"frame":{"type":"object","additionalProperties":true,"properties":{"x":{"type":"number"},"y":{"type":"number"},"width":{"type":"number"},"height":{"type":"number"},"rotation":{"type":"number"},"flipH":{"type":"boolean"},"flipV":{"type":"boolean"}}},"frameInherited":{"type":"boolean"},"geometry":{"type":"object","additionalProperties":true,"properties":{"adjust":{"type":"json"},"paths":{"type":"json"},"preset":{"type":"string"}}},"hidden":{"type":"boolean"},"hover":{"type":"json"},"id":{"type":"integer"},"kind":{"type":"string"},"stroke":{"type":"json"},"locked":{"type":"boolean"},"name":{"type":"string"},"placeholder":{"type":"json"},"style":{"type":"json"},"text":{"type":"json"},"toolId":{"type":"string"}}}}}"#
        }
        "command.list" => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"enabled":{"type":"boolean"},"id":{"type":"string"},"label":{"type":"string"},"menu":{"type":"array","items":{"type":"string"}},"params":{"type":"string"},"shortcut":{"type":"json"},"disabledReason":{"type":"string"}}}}"#
        }
        "presence.selection" => r#"{"type":"object","additionalProperties":true,"properties":{"objects":{"type":"array"},"slide":{"type":"json"}}}"#,
        "presence.locate" => r#"{"type":"array"}"#,
        "media.info" => {
            r#"{"type":"object","additionalProperties":true,"properties":{"id":{"type":"integer"},"name":{"type":"string"},"contentType":{"type":"string"},"bytes":{"type":"integer"},"duration":{"type":"number","description":"milliseconds"},"video":{"type":"boolean"},"pixelWidth":{"type":"integer"},"pixelHeight":{"type":"integer"},"probe":{"type":"json"},"options":{"type":"json"},"status":{"type":"json"}}}"#
        }
        "file.recovery.list" => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":true,"properties":{"uid":{"type":"integer","description":"the entry's uid, as file.recovery.discard takes it"},"path":{"type":"string"},"title":{"type":"string"},"saved":{"type":"json"}}}}"#
        }
        "table.state" => {
            r#"{"type":"json","description":"the table selection's cells, rows, columns and style options; null when no table is selected"}"#
        }
        "media.gifPlay" => r#"{"type":"object","additionalProperties":true,"properties":{"id":{"type":"integer"},"playing":{"type":"boolean"}}}"#,
        _ => return None,
    };
    serde_json::from_str(schema).ok()
}

/// Types for parameter keys the command notation leaves untyped (`json`), from the engine's
/// parsing of each.
fn key_type(id: &str, key: &str) -> Option<Value> {
    let node = match (id, key) {
        ("shape.move", "toSlide") => {
            r#"{"oneOf":[{"type":"string"},{"type":"integer"}],"description":"destination slide id; shape identities are retained"}"#
        }
        ("animation.timing", "repeat") => {
            r#"{"oneOf":[{"type":"integer","minimum":0,"maximum":4294967294},{"type":"string","enum":["untilNextClick"]}],"description":"how many times it plays, or untilNextClick"}"#
        }
        ("theme.fonts", "major") => r#"{"type":"string","description":"the headings' font family, such as \"Georgia\""}"#,
        ("theme.fonts", "minor") => r#"{"type":"string","description":"the body's font family, such as \"Arial\"; left out: `major`"}"#,
        ("file.openBytes", "data") => r#"{"type":"string","description":"the file as base64"}"#,
        ("file.saveAs", "format") => {
            r#"{"type":"string","description":"kslide, pptx, or potx, a PowerPoint template (else from the extension)","enum":["kslide","pptx","potx"]}"#
        }
        ("file.render", "target") => {
            r#"{"type":"object","description":"the slide to draw: `id` as slide_inspect lists it (`slide:<n>`); `slide` counted from 1 and `slideId` for a host that names slides by place; or a slide_check diagnostic's `target` as it is ({part, objectId, path}: the object alone, with a little of the slide around it, or the slide `part` names)","properties":{"id":{"type":"string","description":"the slide's id, slide:<n>"},"slide":{"type":"integer","description":"the slide, counted from 1"},"slideId":{"type":"integer","description":"the slide's id as a number"},"part":{"type":"string","description":"the slide's id, slide:<n>, as a slide_check diagnostic's target.part gives it"},"objectId":{"type":"string","description":"the object to draw (shape:<identity>, or the slide slide:<n>), as a slide_check diagnostic's target.objectId gives it, with `part` or without"},"path":{"type":"string","description":"the object or its field (<object id>.<field>), as a slide_check diagnostic's target.path gives it"}},"additionalProperties":false}"#
        }
        ("shape.insert", "adjust") => {
            r#"{"type":"object","additionalProperties":true,"description":"the preset's adjust values by guide name, in the guide's units, as a shape's geometry.adjust reads them: {\"adj\": 16667} for a preset with one, {\"adj1\": 25000, \"adj2\": 50000} for more"}"#
        }
        ("file.render", "scale") => r#"{"type":"number","description":"pixels per point, more than 0 and at most 16 (default 1)"}"#,
        ("file.render", "click") => {
            r#"{"type":"integer","minimum":0,"description":"draw the slide as the slide show shows it after this many clicks of its animations (0: as it comes up); at most the `clicks` a render answers"}"#
        }
        ("file.render", "maxSize") => {
            r#"{"type":"integer","description":"the longest side in pixels, 16 to 8192; a larger render is brought down to it"}"#
        }
        ("edit.cut", "scope") => r#"{"type":"string","description":"slides: act on the selected slides","enum":["slides"]}"#,
        ("edit.copy", "scope") => r#"{"type":"string","description":"slides: act on the selected slides","enum":["slides"]}"#,
        ("edit.paste", "scope") => r#"{"type":"string","description":"slides: paste as slides","enum":["slides"]}"#,
        ("edit.delete", "scope") => r#"{"type":"string","description":"slides: delete the selected slides","enum":["slides"]}"#,
        ("edit.paste" | "edit.pasteText", "text") => r#"{"type":"string","description":"plain text to paste instead of the clipboard"}"#,
        // A bare `text` stays open and is then offered to an agent as the text object
        // (`office.TextBody`), which these commands do not take.
        ("slide.notes", "text") => r#"{"type":"string","description":"the notes as plain text; a line break starts a paragraph, \"\" clears them"}"#,
        ("slide.fromOutline", "text") => {
            r#"{"type":"string","description":"the outline as plain text: a line for each slide's title and, under it, its bullets, each indented by a tab"}"#
        }
        ("artText.insert", "text") => r#"{"type":"string","description":"the art text, plain"}"#,
        ("text.insert", "text") => r#"{"type":"string","description":"the plain text to insert at the caret"}"#,
        ("text.set", "text") => {
            r#"{"type":"string","description":"the whole text, plain; a line break starts a paragraph, leading tabs set its level"}"#
        }
        ("slide.new" | "slide.layout", "page") => include_str!("page-schema.json"),
        ("slide.new" | "slide.layout", "layout") => {
            r#"{"oneOf":[{"type":"integer","description":"a layout's id, as file.inspect lists it; it holds only while the file is open"},{"type":"string","description":"\"name:<name>\", a layout's name as file.inspect lists it (one layout of the deck, else of the current master, must have it); a layout type, the master's first layout of that type: title, titleAndContent, sectionHeader, twoContent, comparison, titleOnly, blank, contentWithCaption, pictureWithCaption, titleAndVerticalText or verticalTitleAndText; or layout:<identity> (file.inspect's `ref`, as receipts write it). Names, types and identities still hold after the file is saved and opened again"}],"description":"the layout: its name, type, identity or id"}"#
        }
        ("section.move", "to") => r#"{"type":"integer","description":"the position among the sections (from 1)"}"#,
        ("image.insert", "data") => r#"{"type":"string","description":"the picture as base64, instead of path"}"#,
        ("audio.insert", "data") => r#"{"type":"string","description":"the audio as base64, instead of path"}"#,
        ("video.insert", "data") => r#"{"type":"string","description":"the video as base64, instead of path"}"#,
        ("font.embed", "data") => r#"{"type":"string","description":"the font file as base64, instead of path"}"#,
        ("image.change", "data") => r#"{"type":"string","description":"the picture as base64, instead of path"}"#,
        ("table.insert", "columns") => {
            r#"{"type":"integer","description":"number of columns, 1 to 75; left out, the longest row of `data`, else 2"}"#
        }
        ("chart.insert", "kind") => {
            r#"{"type":"string","description":"a chart type; an unknown one is refused","enum":["column","stackedColumn","percentColumn","bar","stackedBar","percentBar","line","lineMarkers","stackedLine","area","stackedArea","pie","doughnut","scatter","bubble","radar","filledRadar","waterfall","funnel","histogram","pareto","treemap","sunburst","boxWhisker","stock","surface","combo"]}"#
        }
        ("chart.insert", "title") => {
            r#"{"oneOf":[{"type":"string"},{"type":"null"}],"description":"the chart's title, null for none; left out, one series' name, else none"}"#
        }
        ("artText.insert", "style") => r#"{"type":"integer","description":"the art text gallery style, from 0"}"#,
        ("field.insertDateTime", "format") => {
            r#"{"type":"string","description":"a Unicode date pattern of y, M, d, E, H, h, m, s and a, text in single quotes (\"MMMM d, yyyy\", \"M/d/yyyy h:mm a\"); left out, the language's short date"}"#
        }
        ("symbol.insert", "text") => r#"{"type":"string","description":"the character(s) to insert"}"#,
        ("link.insert", "slide") => r#"{"type":"string","description":"a slide's id, \"slide:<n>\", as slide_inspect lists it"}"#,
        ("link.insert", "text") => r#"{"type":"string","description":"the link text, used when nothing is selected"}"#,
        ("link.insert", "tooltip") => r#"{"type":"string","description":"the tooltip shown on hover"}"#,
        ("chart.type", "kind") => r#"{"type":"string","description":"the chart kind: column, bar, line, pie, doughnut, area, scatter, …"}"#,
        ("chart.options", "legend") => {
            r#"{"oneOf":[{"type":"string","enum":["top","bottom","left","right","topRight"]},{"type":"null"}],"description":"legend position, null for none"}"#
        }
        ("chart.options", "palette") => r#"{"type":"string","description":"a palette name"}"#,
        ("chart.options", "title") => r#"{"oneOf":[{"type":"string"},{"type":"null"}],"description":"chart title, null for none"}"#,
        ("shape.connect", "from") => {
            r#"{"oneOf":[{"type":"integer"},{"type":"string"}],"description":"a shape id (number, number string or KitDrawing id)"}"#
        }
        ("shape.connect", "to") => {
            r#"{"oneOf":[{"type":"integer"},{"type":"string"}],"description":"a shape id (number, number string or KitDrawing id)"}"#
        }
        ("shape.connect", "fromSite") => r#"{"type":"integer","description":"connection site index (shape.sites)"}"#,
        ("shape.connect", "toSite") => r#"{"type":"integer","description":"connection site index (shape.sites); default: the closest pair"}"#,
        ("shape.connect", "id") => {
            r#"{"oneOf":[{"type":"integer"},{"type":"string"}],"description":"an existing line to glue; else a new connector"}"#
        }
        ("shape.freeform", "points") => {
            r#"{"type":"array","items":{"type":"array","items":{"type":"number"}},"description":"[[x, y], …] in slide points"}"#
        }
        ("shape.rotate", "by") => r#"{"type":"number","description":"degrees to rotate by, clockwise"}"#,
        ("shape.rotate", "rotation") => r#"{"type":"number","description":"absolute rotation in degrees, clockwise"}"#,
        ("shape.adjust", "value") => r#"{"type":"number","description":"the adjustment value in file units"}"#,
        ("shape.line", "cap") => r#"{"type":"string","description":"line cap","enum":["flat","round","square"]}"#,
        ("shape.line", "join") => r#"{"type":"string","description":"line join","enum":["round","bevel","miter"]}"#,
        ("shape.line", "none") => r#"{"type":"boolean","description":"remove the outline"}"#,
        ("shape.line", "reset") => r#"{"type":"boolean","description":"back to the theme outline"}"#,
        ("shape.line", "tail") => r#"{"type":"string","description":"arrowhead at the line's end: none, triangle, stealth, diamond, oval, arrow"}"#,
        ("shape.effects", "reset") => r#"{"type":"boolean","description":"remove every effect"}"#,
        ("shape.effects", "shadow") => {
            r#"{"oneOf":[{"type":"string","enum":["none","outer","bottom","center","inner","perspective"]},{"type":"object","additionalProperties":false,"properties":{"color":{"type":"json"},"blur":{"type":"number","minimum":0,"maximum":200},"distance":{"type":"number","minimum":0,"maximum":200},"angle":{"type":"number"},"inner":{"type":"boolean"}}}],"description":"shadow preset or custom shadow"}"#
        }
        ("shape.effects", "glow") => {
            r#"{"oneOf":[{"type":"number","minimum":0,"maximum":150},{"type":"object","additionalProperties":false,"properties":{"color":{"type":"json"},"size":{"type":"number","minimum":0,"maximum":150}}},{"type":"null"},{"type":"string","enum":["none"]}],"description":"glow size in points or custom glow; null or none removes it"}"#
        }
        ("shape.effects", "softEdges") => {
            r#"{"type":"number","minimum":0,"maximum":100,"description":"soft edge radius in points; zero removes it"}"#
        }
        ("image.crop", "bottom") => r#"{"type":"number","description":"fraction 0..1 cropped from the bottom"}"#,
        ("media.options", "acrossSlides") => r#"{"type":"boolean"}"#,
        ("media.options", "autoplay") => r#"{"type":"boolean"}"#,
        ("media.options", "fullScreen") => r#"{"type":"boolean"}"#,
        ("media.options", "hide") => r#"{"type":"boolean","description":"hide while not playing"}"#,
        ("media.options", "loop") => r#"{"type":"boolean"}"#,
        ("media.options", "rewind") => r#"{"type":"boolean","description":"rewind after playing"}"#,
        ("animation.timing", "rewind") => r#"{"type":"boolean","description":"when it has played, the object is again as it was before it"}"#,
        ("drawing.transform", "flipH") => r#"{"type":"boolean"}"#,
        ("drawing.transform", "flipV") => r#"{"type":"boolean"}"#,
        ("drawing.transform", "rotateBy") => r#"{"type":"number","description":"degrees"}"#,
        ("drawing.text", "warp") => r#"{"oneOf":[{"type":"string"},{"type":"null"}],"description":"a text warp preset, or null for none"}"#,
        ("drawing.connect", "from") => {
            r#"{"oneOf":[{"type":"integer"},{"type":"string"}],"description":"a shape id (number, number string or KitDrawing id)"}"#
        }
        ("drawing.connect", "to") => {
            r#"{"oneOf":[{"type":"integer"},{"type":"string"}],"description":"a shape id (number, number string or KitDrawing id)"}"#
        }
        ("drawing.connect", "fromSite" | "toSite") => {
            r#"{"type":"integer","description":"the connection site of the object to glue this end to, from 0, in the order its geometry lists them (shape.sites lists each site's point): a rectangle's are 0 top, 1 left, 2 bottom, 3 right. Left out: the nearest pair of sites"}"#
        }
        ("drawing.insert", "picture") => {
            r#"{"type":"object","additionalProperties":false,"properties":{"path":{"type":"file","access":"read","accept":["png","jpg","jpeg","gif","webp","bmp","tif","tiff","svg","emf","wmf"],"description":"the image file, by its path in the workspace"},"media":{"type":"string","description":"a picture the presentation holds, by the media id drawing.describe gives it"},"description":{"type":"string","description":"its alternative text"}},"description":"kind picture: an image file to insert (`path`) or a picture the presentation holds (`media`); one of them"}"#
        }
        ("drawing.chart", "categories") => {
            r#"{"type":"array","items":{"type":"string"},"description":"the categories; a scatter chart's X values, numbers as texts (\"0.5\"), one per value"}"#
        }
        ("drawing.chart", "grouping") => {
            r#"{"type":"string","enum":["clustered","stacked","percentStacked"],"description":"how a column, bar, line or area chart's series stand"}"#
        }
        ("drawing.chart", "labels") => {
            r#"{"type":"object","additionalProperties":false,"properties":{"value":{"type":"boolean"},"position":{"oneOf":[{"type":"string","enum":["bestFit","bottom","center","insideBase","insideEnd","left","outsideEnd","right","top"]},{"type":"null"}]},"numberFormat":{"oneOf":[{"type":"string"},{"type":"null"}]}},"description":"the data labels: whether they show the value, where they sit, their number format"}"#
        }
        ("drawing.chart", "axes") => {
            r#"{"type":"array","items":{"type":"object","additionalProperties":false,"properties":{"id":{"type":"integer","description":"the axis id drawing.describe gives (1 the category axis, 2 the value axis, 4 the secondary value axis: there once a series is secondary, in this call too)"},"min":{"oneOf":[{"type":"number"},{"type":"null"}]},"max":{"oneOf":[{"type":"number"},{"type":"null"}]},"major":{"oneOf":[{"type":"number"},{"type":"null"}]},"numberFormat":{"oneOf":[{"type":"string"},{"type":"null"}]},"hidden":{"type":"boolean"},"title":{"oneOf":[{"type":"string"},{"type":"null"}]},"majorGridlines":{"oneOf":[{"type":"object","maxProperties":0},{"type":"null"}],"description":"{} shows them, null hides them"}},"required":["id"]},"description":"the axes changed, each named by its id"}"#
        }
        ("drawing.chart", "kind") => r#"{"type":"string","description":"the chart kind: column, bar, line, pie, …"}"#,
        ("drawing.chart", "legend") => {
            r#"{"oneOf":[{"type":"string","enum":["top","bottom","left","right","topRight"]},{"type":"null"}],"description":"legend position, null for none"}"#
        }
        ("drawing.chart", "title") => r#"{"oneOf":[{"type":"string"},{"type":"null"}],"description":"chart title, null for none"}"#,
        ("arrange.reorder", "index") => r#"{"type":"integer","description":"position in the stack, 0 is the back"}"#,
        ("shape.merge", "ids") => {
            r#"{"type":"array","items":{"oneOf":[{"type":"integer"},{"type":"string"}]},"description":"shapes in selection order; the first one's formatting is kept"}"#
        }
        ("format.spacing", "spacing") => {
            r#"{"type":"number","description":"character spacing in points (veryTight -3, tight -1.5, normal 0, loose 3, veryLoose 6)"}"#
        }
        ("format.transform", "preset") => {
            r#"{"type":"string","description":"a text warp preset: textArchUp, textArchDown, textCircle, textWave1, textInflate, textDeflate, …"}"#
        }
        ("format.bullets", "char") => r#"{"type":"string","description":"the bullet character: •, ○, ■, □, ◆, ➢, ✓, –"}"#,
        ("format.bullets", "bulletSize") => {
            r#"{"type":"number","unit":"ratio","minimum":0.25,"maximum":4,"description":"the bullet's size as a fraction of the text's font size"}"#
        }
        ("format.lineSpacing" | "format.paragraph", "lineSpacing") => {
            r#"{"oneOf":[{"type":"number","description":"lines: 1 single, 1.5, 2, …"},{"type":"object","additionalProperties":false,"properties":{"points":{"type":"number","unit":"pt","required":true}}},{"type":"object","additionalProperties":false,"properties":{"atLeast":{"type":"number","unit":"pt","required":true}}}],"description":"line spacing: a number of lines, {points} exactly or {atLeast} at least, as format.state reads it"}"#
        }
        ("format.paragraph", "align") => {
            r#"{"type":"string","description":"auto (as the paragraph's direction), left, center, right or justify","enum":["auto","left","center","right","justify"]}"#
        }
        ("slide.size", "preset") => {
            r#"{"type":"string","description":"a slide size preset","enum":["widescreen","standard","onScreenShow","letter","ledger","a3","a4","b4","b5","slides35mm","overhead","banner","square","portrait"]}"#
        }
        ("slide.headerFooter", "dateText") => r#"{"type":"string","description":"fixed date text"}"#,
        ("view.slideMaster", "layout") => {
            r#"{"oneOf":[{"type":"string","description":"a layout type (titleAndContent, blank, …) or a custom layout's layout:<identity>, as slide_inspect reads it"},{"type":"null"}],"description":"the layout to open, or null for the master itself; left out, the current slide's layout"}"#
        }
        ("view.slideMaster", "master") => r#"{"type":"integer","description":"the master to open with layout null (from 0)"}"#,
        ("master.renameLayout" | "master.deleteLayout", "layout") => {
            r#"{"type":"string","description":"a layout type (title, titleAndContent, sectionHeader, twoContent, comparison, titleOnly, blank, contentWithCaption, pictureWithCaption, titleAndVerticalText, verticalTitleAndText) or a custom layout's layout:<identity>, as slide_inspect reads it; else the layout open in slide master view, or the current master's first"}"#
        }
        ("master.insertPlaceholder", "layout") => {
            r#"{"type":"string","description":"a layout type (title, titleAndContent, sectionHeader, twoContent, comparison, titleOnly, blank, contentWithCaption, pictureWithCaption, titleAndVerticalText, verticalTitleAndText) or a custom layout's layout:<identity>, as slide_inspect reads it; else the layout open in slide master view"}"#
        }
        ("master.insertPlaceholder", "kind") => {
            r#"{"type":"string","description":"placeholder kind","enum":["content","text","picture","chart","table","media"]}"#
        }
        ("transition.set", "kind") => {
            r#"{"type":"string","description":"the transition: none, morph, fade, push, wipe, split, reveal, cut, randomBar, shape, uncover, cover, flash, … (transition.list)"}"#
        }
        ("transition.set", "option") => r#"{"type":"string","description":"an effect option the transition offers (transition.list)"}"#,
        ("transition.options", "option") => r#"{"type":"string","description":"an effect option the transition offers (transition.list)"}"#,
        ("transition.timing", "advanceAfter") => {
            r#"{"oneOf":[{"type":"integer","minimum":0,"maximum":86400000},{"type":"null"}],"description":"advance automatically after this many milliseconds; null for never"}"#
        }
        ("animation.set", "category") => r#"{"type":"string","description":"animation class","enum":["entrance","emphasis","exit","path","media"]}"#,
        ("animation.add", "category") => r#"{"type":"string","description":"animation class","enum":["entrance","emphasis","exit","path","media"]}"#,
        ("animation.set", "effect") => {
            r#"{"type":"string","description":"an effect id from animation.list: fade, fly, zoom, wipe, appear, spin, pulse, …"}"#
        }
        ("animation.add", "effect") => r#"{"type":"string","description":"an effect id from animation.list"}"#,
        ("animation.set", "option") => r#"{"type":"string","description":"an effect option from animation.list"}"#,
        ("animation.add", "option") => r#"{"type":"string","description":"an effect option from animation.list"}"#,
        ("animation.options", "option") => r#"{"type":"string","description":"an effect option from animation.list"}"#,
        ("animation.options", "amount") => {
            r#"{"type":"number","description":"how much: degrees of a spin, the scale of growShrink (1.5: half as large again), what transparency takes away (0 to 1)"}"#
        }
        ("animation.options", "after") => {
            r#"{"oneOf":[{"type":"string","enum":["dim","hide","hideOnNextClick"]},{"type":"null"}],"description":"after it has played: hide at once, or on the next click hideOnNextClick or dim (to afterColor); null for nothing"}"#
        }
        ("animation.options", "smoothStart" | "smoothEnd" | "bounceEnd") => {
            r#"{"type":"number","minimum":0,"maximum":1,"description":"the part of its time it gathers speed, slows down or bounces, 0 to 1"}"#
        }
        ("animation.options", "autoReverse") => r#"{"type":"boolean","description":"it then plays backwards, back to the start"}"#,
        ("animation.sound" | "transition.sound", "sound") => {
            r#"{"oneOf":[{"type":"string","enum":["applause","arrow","breeze","camera","cashRegister","chime","click","drumRoll","explosion","hammer","laser","push","suction","typewriter","voltage","whoosh"]},{"type":"null"}],"description":"one of the kit's own sounds; null for none"}"#
        }
        ("animation.sound" | "transition.sound", "data") => r#"{"type":"string","description":"the sound as base64, instead of path"}"#,
        ("animation.set" | "animation.remove" | "animation.timing" | "animation.options" | "animation.sound", "index") => {
            r#"{"type":"integer","minimum":0,"description":"the one animation's place in animation.get, from 0"}"#
        }
        ("animation.set" | "animation.remove" | "animation.timing" | "animation.options" | "animation.sound", "indices") => {
            r#"{"type":"array","items":{"type":"integer","minimum":0},"description":"these animations' places in animation.get, from 0, each once; instead of index"}"#
        }
        ("animation.move", "to") => r#"{"type":"integer","description":"the animation position (from 0)"}"#,
        ("animation.timing", "trigger") => {
            r#"{"oneOf":[{"type":"integer"},{"type":"string"},{"type":"null"}],"description":"start on a click on this shape; null for the slide's click order"}"#
        }
        ("table.style", "style") => r#"{"type":"string","description":"a table style: medium2Accent1, light1Accent2, dark1Text1, grid, none, …"}"#,
        ("table.insertColumnLeft", "column") => r#"{"type":"integer","description":"column (from 0)"}"#,
        ("table.insertColumnRight", "column") => r#"{"type":"integer","description":"column (from 0)"}"#,
        ("table.deleteColumn", "column") => r#"{"type":"integer","description":"column (from 0)"}"#,
        ("table.columnWidth", "column") => r#"{"type":"integer","description":"column (from 0)"}"#,
        ("table.options", "bandedRows") => r#"{"type":"boolean"}"#,
        ("table.options", "firstColumn") => r#"{"type":"boolean"}"#,
        ("table.options", "headerRow") => r#"{"type":"boolean"}"#,
        ("table.options", "lastColumn") => r#"{"type":"boolean"}"#,
        ("table.options", "totalRow") => r#"{"type":"boolean"}"#,
        ("comment.anchor", "x") => r#"{"type":"number","description":"a point on the slide, in points from its left"}"#,
        ("comment.anchor", "y") => r#"{"type":"number","description":"a point on the slide, in points from its top"}"#,
        ("comment.place", "anchors") => r#"{"type":"array","description":"comment anchors: {ids, range?}"}"#,
        ("show.setup", "range") => {
            r#"{"oneOf":[{"type":"object","properties":{"first":{"type":"integer","minimum":1,"required":true},"last":{"type":"integer","minimum":1,"required":true}},"additionalProperties":false},{"type":"null"}],"description":"{first, last}: slide numbers from 1, or null for every slide"}"#
        }
        ("show.setup", "customShow") => {
            r#"{"oneOf":[{"type":"string"},{"type":"null"}],"description":"the custom show to play, by its name; null for the slides of `range`"}"#
        }
        ("command.list", "filter") => r#"{"type":"string","description":"a substring of the ids and labels"}"#,
        ("media.seek", "time") => r#"{"type":"number","description":"milliseconds from the start"}"#,
        ("media.posterFrame", "time") => r#"{"type":"number","description":"frame time in milliseconds; default: the current position"}"#,
        _ => return None,
    };
    serde_json::from_str(node).ok()
}

/// What a parameter naming a slide says of it.
const SLIDE_ID: &str = "a slide's id, \"slide:<n>\", as slide_inspect lists it";
/// What a parameter naming a section says of it.
const SECTION_ID: &str = "a section's id, \"section:<identity>\", as slide_inspect lists it";

/// Objects whose members the command notation leaves untyped, typed whole by `key_type`.
const TYPED_OBJECTS: &[(&str, &str)] = &[
    ("slide.new", "page"),
    ("slide.layout", "page"),
    ("file.render", "target"),
    ("shape.insert", "adjust"),
    ("shape.effects", "shadow"),
    ("shape.effects", "glow"),
    ("shape.effects", "softEdges"),
    ("animation.timing", "repeat"),
    ("animation.timing", "rewind"),
    ("animation.options", "amount"),
    ("animation.options", "after"),
    ("animation.options", "smoothStart"),
    ("animation.options", "smoothEnd"),
    ("animation.options", "bounceEnd"),
    ("animation.options", "autoReverse"),
    ("animation.sound", "sound"),
    ("transition.sound", "sound"),
    ("drawing.insert", "picture"),
];

/// Gives the untyped keys of a command's schema their types from `key_type`, keeping `required`.
pub fn type_keys(id: &str, schema: &mut Value) {
    let Some(properties) = schema.as_object_mut() else { return };
    // A slide is named by its id (`slide:<n>`), a section by its (`section:<identity>`): the
    // strings slide_inspect lists. `slide.go` and `slide.inspect` keep the forms Kition's tools
    // call them with.
    let named: &[(&str, &str, bool)] = match id {
        "slide.go" | "slide.inspect" | "slide.selectSlides" => &[],
        "section.rename" | "section.remove" | "section.move" => &[("id", SECTION_ID, false)],
        "section.add" | "link.insert" => &[("slide", SLIDE_ID, false)],
        "show.customShow" => &[("slides", SLIDE_ID, true)],
        _ if crate::acts::takes_slides(id) => &[("id", SLIDE_ID, false), ("ids", SLIDE_ID, true)],
        _ => &[],
    };
    for (key, description, list) in named {
        if let Some(node) = properties.get_mut(*key) {
            let required = node.get("required").cloned();
            let mut typed = if *list {
                serde_json::json!({ "type": "array", "items": { "type": "string", "description": description } })
            } else {
                serde_json::json!({ "type": "string", "description": description })
            };
            if let Some(required) = required {
                typed["required"] = required;
            }
            *node = typed;
        }
    }
    // A list of shape or slide ids (`[shape id]`, `[slide id]`): each a number, or a string such
    // as the tool id `shape:<slideId>/<n>` slide_inspect lists.
    if let Some(items) = properties.get_mut("ids").and_then(|node| node.get_mut("items"))
        && items.get("type").and_then(Value::as_str) == Some("json")
    {
        *items = serde_json::json!({ "oneOf": [{ "type": "integer" }, { "type": "string" }] });
    }
    for (key, node) in properties.iter_mut() {
        if node.get("type").and_then(Value::as_str) != Some("json") && !TYPED_OBJECTS.contains(&(id, key.as_str())) {
            continue;
        }
        let Some(mut typed) = key_type(id, key) else { continue };
        if node.get("required") == Some(&Value::Bool(true)) {
            typed["required"] = Value::Bool(true);
        }
        *node = typed;
    }
    // A table's row and column are whole numbers counted from 0; the handlers refuse any other
    // value (`"2"` is no row).
    if id.starts_with("table.") {
        for key in ["row", "column"] {
            if let Some(node) = properties.get_mut(key).and_then(Value::as_object_mut)
                && node.get("type").is_none_or(|kind| kind == "json")
            {
                node.insert("type".into(), serde_json::json!("integer"));
                node.insert("minimum".into(), serde_json::json!(0));
            }
        }
    }
    // The editor's cell is the pair `[r, c]`; the handlers take the agent's `{row, column}` too,
    // and nothing else.
    if id.starts_with("table.") || matches!(id, "text.edit" | "text.set") {
        for key in ["from", "to", "cell"] {
            if let Some(node) = properties.get_mut(key)
                && node.get("type").and_then(Value::as_str) == Some("array")
            {
                let mut cell = serde_json::json!({
                    "oneOf": [
                        { "type": "array", "items": { "type": "integer", "minimum": 0 }, "description": "[row, column]" },
                        { "type": "object", "additionalProperties": false, "properties": {
                            "row": { "type": "integer", "minimum": 0, "required": true },
                            "column": { "type": "integer", "minimum": 0, "required": true }
                        } }
                    ],
                    "description": "a cell, [row, column] or {row, column}, each counted from 0"
                });
                // `table.selectCells` starts at the first cell and ends where it starts when they are left out.
                if node.get("required") == Some(&Value::Bool(true)) && id != "table.selectCells" {
                    cell["required"] = Value::Bool(true);
                }
                *node = cell;
            }
        }
    }
    // Milliseconds are whole: the handlers refuse a fraction (`1.5` is no duration in ms).
    let whole_ms: &[&str] = match id {
        "animation.set" | "animation.add" | "animation.timing" => &["duration", "delay"],
        "transition.set" | "transition.timing" => &["duration"],
        _ => &[],
    };
    for key in whole_ms {
        if let Some(node) = properties.get_mut(*key).and_then(Value::as_object_mut) {
            node.insert("type".into(), serde_json::json!("integer"));
        }
    }
    // These are the command handlers' clamps, not limits inferred from example decks.
    let limits: &[(&str, f64, f64)] = match id {
        "format.fontSize" => &[("fontSize", 1.0, 4000.0)],
        "format.spacing" => &[("spacing", -100.0, 400.0)],
        "format.columns" => &[("count", 1.0, 16.0)],
        "format.numbering" => &[("start", 1.0, 32767.0)],
        "ink.pen" | "ink.pencil" | "ink.highlighter" => &[("width", 0.25, 72.0)],
        "slide.background" => &[("style", 1.0, 12.0)],
        "table.columnWidth" => &[("width", 4.0, 4000.0)],
        "table.rowHeight" => &[("height", 4.0, 4000.0)],
        "table.insert" => &[("rows", 1.0, 75.0), ("columns", 1.0, 75.0)],
        "shape.line" => &[("width", 0.0, 1584.0)],
        "image.adjust" => &[("brightness", -1.0, 1.0), ("contrast", -1.0, 1.0), ("saturation", 0.0, 4.0), ("opacity", 0.0, 1.0)],
        "image.crop" => &[("left", -10.0, 0.95), ("top", -10.0, 0.95), ("right", -10.0, 0.95), ("bottom", -10.0, 0.95)],
        "media.options" => &[("volume", 0.0, 1.0)],
        "animation.set" | "animation.add" | "animation.timing" => &[("duration", 0.0, 600_000.0), ("delay", 0.0, 600_000.0)],
        "transition.set" => &[("duration", 0.0, 59_000.0)],
        "transition.timing" => &[("duration", 0.0, 59_000.0)],
        "slide.size" => &[("width", 72.0, 4032.0), ("height", 72.0, 4032.0)],
        _ => &[],
    };
    for (field, minimum, maximum) in limits {
        if let Some(node) = properties.get_mut(*field).and_then(Value::as_object_mut) {
            node.insert("minimum".into(), serde_json::json!(minimum));
            node.insert("maximum".into(), serde_json::json!(maximum));
        }
    }
}

/// Where a thread may be in a presentation, for the comment commands' catalogue. The engine holds the
/// threads in its view of the slides and reads an anchor there (`cmd::review::read_anchor`).
struct SlideAnchors;

impl kition_kit::comments::Anchors for SlideAnchors {
    fn schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "additionalProperties": true,
            "x-khp-type": "kdm.CommentAnchor",
            "description": "Where the thread is: the slide `page`, or a shape in `ids`, which names its slide. In comment.move without either the thread stays on its slide, and without `point` it keeps its point.",
            "properties": {
                "ids": { "type": "array", "items": { "oneOf": [{ "type": "integer" }, { "type": "string" }] }, "description": "The shape the thread is on, by its id (shape:<identity>, as slide_inspect lists it)." },
                "page": { "type": "string", "description": "The slide, by its id (slide:<n>, as slide_inspect lists it)." },
                "point": { "type": "object", "additionalProperties": false, "description": "The point the thread marks, in points from the slide's top left. A new thread without one is at its shape's top right corner, or near the slide's top left.", "properties": { "x": { "type": "number", "required": true }, "y": { "type": "number", "required": true } } },
                "range": { "type": "object", "additionalProperties": false, "description": "A thread on text: characters [start, end) of the shape's text (the first of `ids`), one character between paragraphs.", "properties": { "start": { "type": "integer", "required": true }, "end": { "type": "integer", "required": true } } },
                "label": { "type": "string", "description": "The place's name, as comment.list gives it; not read." },
                "quote": { "type": "string", "description": "The words the thread is on, as comment.list gives them; not read." }
            }
        })
    }

    fn notation(&self) -> String {
        "{ids?: [shape id], page?: slide id, point?: {x, y}, range?: {start, end}}".into()
    }

    fn check(&self, _tx: &kition_kit::kdm::Tx<'_>, value: &Value) -> kition_kit::session::Result<kition_kit::kdm::comment::CommentAnchor> {
        Err(kition_kit::session::KitError::new(format!("invalid-params: the slides' engine reads the anchor {value}")))
    }
}

/// The seven comment commands as every kit declares them (KitCommon CM-C2a): their words, their
/// parameters and what they answer.
fn shared_comments() -> &'static [kition_kit::KitCommand] {
    static COMMANDS: std::sync::OnceLock<Vec<kition_kit::KitCommand>> = std::sync::OnceLock::new();
    COMMANDS.get_or_init(|| {
        let mut commands = kition_kit::comments::commands(&SlideAnchors);
        for list in commands.iter_mut().filter(|command| command.id == "comment.list") {
            list.description.push_str(" The threads of a slide are together, in the slides' order; those whose slide is gone come last.");
        }
        commands
    })
}

/// The hand-written parameter schemas (KHP A6a) of the commands KitCommon names (`file.export`,
/// `file.saveCopy`, `file.print`, `file.properties`, the comment commands and `view.comments`):
/// their parameters are the common ones, with the formats each `file.export` parameter applies to
/// (`Formats: …`, CM-F3). `None` for a command whose schema comes from its notation.
pub fn schema(id: &str) -> Option<Value> {
    use serde_json::json;
    let text = |description: &str| json!({ "type": "string", "description": description });
    let flag = |description: &str| json!({ "type": "boolean", "description": description });
    let required = |mut node: Value| {
        node["required"] = json!(true);
        node
    };
    let pages = "The slides, counted from 1: numbers and ranges separated by commas, such as \"1-3,5\".";
    let layout = json!({ "type": "string", "enum": ["slides", "notes", "handouts"], "default": "slides", "description": "The PDF's pages: the slides, notes pages, or handouts." });
    let per_page =
        json!({ "type": "integer", "enum": [1, 2, 3, 4, 6, 9], "default": 6, "description": "Slides per handout page (layout handouts)." });
    let thread = |what: &str| required(text(&format!("The comment thread {what}, by the id comment.list answers (thread:<id>).")));
    let schema = match id {
        "file.export" => {
            let mut properties = serde_json::Map::new();
            properties.insert(
                "format".into(),
                json!({ "type": "string", "required": true, "enum": kition_slide_engine::cmd::file::EXPORT_FORMATS, "description": "The file's format: pdf (the slides, notes pages or handouts), mp4 (a timed movie with sound), png or jpg (one picture per slide), txt (the slides' text as an outline), or pptx (the whole presentation as a PowerPoint file)." }),
            );
            properties.insert(
                "path".into(),
                text("Where to write the file. Without it the file is answered as base64 `data` (several pictures as outputs)."),
            );
            let mut add = |key: &str, mut node: Value| {
                let formats =
                    kition_slide_engine::cmd::file::EXPORT_FORMAT_PARAMS.iter().find(|(name, _)| *name == key).map(|(_, formats)| formats.join(", "));
                if let (Some(formats), Some(description)) = (formats, node.get("description").and_then(Value::as_str).map(str::to_owned)) {
                    node["description"] = json!(format!("{description} Formats: {formats}."));
                }
                properties.insert(key.into(), node);
            };
            add(
                "pages",
                json!({ "type": "string", "description": format!("{pages} Without it a PDF or MP4 includes all visible slides and a picture is the current slide.") }),
            );
            add("scale", json!({ "type": "number", "default": 2, "minimum": 0.01, "maximum": 16, "description": "Pixels per point." }));
            add("fps", json!({"type":"integer","minimum":1,"maximum":60,"default":24,"description":"Movie frames per second."}));
            add(
                "secondsPerSlide",
                json!({"type":"number","minimum":0.05,"maximum":3600,"default":5,"description":"Seconds per slide without a recorded advance time. Finite clips and builds may extend the hold."}),
            );
            add("audio", json!({"type":"boolean","default":true,"description":"Include the mixed sound of embedded clips and transitions."}));
            add("quality", json!({ "type": "integer", "default": 92, "minimum": 1, "maximum": 100, "description": "The JPEG quality, 1 to 100." }));
            add(
                "dpi",
                json!({ "type": "number", "default": 200, "minimum": 36, "maximum": 600, "description": "The resolution of the PDF's pictures, in dots per inch." }),
            );
            add("layout", layout.clone());
            add("perPage", per_page.clone());
            add(
                "includeHidden",
                json!({ "type": "boolean", "default": false, "description": "Hidden slides too: without it a PDF or MP4 of the whole deck leaves them out." }),
            );
            add("textLayer", json!({ "type": "boolean", "default": true, "description": "Keep the slides' text selectable and searchable." }));
            add("frame", json!({ "type": "boolean", "default": true, "description": "A thin frame around each slide on notes pages and handouts." }));
            Value::Object(properties)
        }
        "file.saveCopy" => json!({ "path": text("Where to write the copy (.kslide). Without it the copy is answered as base64 `data`.") }),
        "file.print" => json!({
            "pages": { "type": "string", "description": format!("{pages} Without it every slide but the hidden ones.") },
            "copies": { "type": "integer", "default": 1, "minimum": 1, "maximum": kition_slide_engine::cmd::file::MAX_COPIES, "description": "How many times the pages are printed." },
            "layout": layout,
            "perPage": per_page,
        }),
        "file.properties" => {
            let field = |what: &str| json!({ "type": "string", "description": what });
            json!({
                "set": {
                    "type": "object",
                    "additionalProperties": false,
                    "description": "The metadata to change; without it the call only reads.",
                    "properties": {
                        "title": field("The presentation's title."),
                        "subject": field("Its subject."),
                        "author": field("Its author."),
                        "keywords": field("Its keywords."),
                        "description": field("Its description (a comment on the file, not a comment thread)."),
                        "category": field("Its category."),
                        "company": field("Its company."),
                    }
                }
            })
        }
        "comment.add" | "comment.reply" | "comment.edit" | "comment.resolve" | "comment.move" | "comment.list" | "comment.delete" => {
            let mut schema = shared_comments().iter().find(|command| command.id == id)?.schema.clone()?;
            if id == "comment.delete" {
                schema["all"] = flag(
                    "Every thread of the presentation, in one step: the editor's Delete All Comments, for a person who may edit it. `id` is then left out.",
                );
                if let Some(id) = schema["id"].as_object_mut() {
                    id.remove("required");
                }
            }
            schema
        }
        "comment.goto" => json!({ "id": thread("to show") }),
        "comment.next" | "comment.previous" => {
            json!({ "id": text("The thread to go on from (thread:<id>, as comment.list answers it); without it, the current slide.") })
        }
        "view.comments" => json!({ "value": flag("Shown (true) or hidden (false); without it, the other way.") }),
        _ => return None,
    };
    Some(schema)
}
