# Slide kit

The Slide kit opens, edits and checks presentations (`.pptx` and `.kslide`, both ways). An agent can
add and delete slides, choose layouts and themes, write and format text, insert shapes, pictures,
tables and charts, move and size shapes, check the slides for missing media, overflowing text and
shapes off the slide, comment on slides and shapes, and export the presentation to MP4, PDF, PNG, JPEG
or a text outline, or a `.kslide` to a `.pptx`.

## Tools

The kit's prefix is `slide`. Its tools are:

| Tool | Does |
|---|---|
| `slide_inspect` | The presentation as JSON (slides, layouts and size), or one slide's shapes, with a preview |
| `slide_query` | Reads objects of the presentation's object model by id, or by following fields from the root |
| `slide_commands` | Finds commands by keywords, each with its parameter schema |
| `slide_run` | Runs a list of command steps |
| `slide_check` | What is wrong with the presentation, as diagnostics |
| `slide_create` | Makes a new presentation: `.pptx` by default, `.kslide` (Kition's own format) only when asked for by name |
| `slide_export` | Writes the presentation to a new MP4, PDF, PNG, JPEG or `.txt` (outline) file, or a `.kslide` to a `.pptx` |
| `slide_draft_ready`, `slide_draft_reopen` | Asks the person to review your draft, or takes it back to edit |

Every tool takes `path`, the presentation's path in the workspace. With `draft: true` your edits go
to your draft of the presentation and leave the file as it is; only the person merges or discards a
draft.

## Export and handoff

For a request to convert `Review.pptx` to PDF in DeepSeek Harness, call the unified `mcp__kition__kit_export` with `{"path":"Review.pptx","to":"Review.pdf","format":"pdf"}`. After it succeeds, hand the exported file to the person with `present {"files":[{"path":"Review.pdf","description":"Review PDF"}]}`. To export a PNG, use `"format":"png"`, a `.png` destination and that destination in `present`.

A `.kslide` for someone without Kition: `slide_export {"path":"Plan.kslide","to":"Plan.pptx"}`. It is the
whole presentation, so it takes no `options`. The answer's `note` says what the `.pptx` does not hold of
it; tell the person who asked.

For an MP4 use the original presentation as the source. For example,
`slide_export {"path":"Review.kslide","to":"Review.mp4","options":{"pages":"1-3,5","fps":24,"secondsPerSlide":5,"scale":2,"audio":true}}`.
The host returns the actual output path. Use that path for delivery.

- Without `pages` the whole visible deck plays once. Set `includeHidden` to include hidden
  slides. An explicit range plays the named slides in order.
- With slide timings enabled a slide with a stored advance time holds, after its transition, that
  long or until its main animations finish, whichever takes longer, as in the slide show. Its main
  click steps are spread over that time: what the steps leave of it is parted evenly, before each
  click's step and after the last. Another slide holds for the requested seconds or until its main
  animations and finite clips finish, whichever takes longer, and its main click steps run in
  sequence. Object triggers need interaction.
- Embedded clips start once the slide is in, one that does not play by itself with its Play
  animation; Pause and Stop animations pause and stop them, and Play plays them again.
  The sounds of transitions and animations are in the movie. Trims, looping, fades, volume and audio across slides
  apply. Set `audio` to false for a silent movie. Embed linked media before exporting.
- The defaults are 24 fps and two pixels per point (1920 by 1080 for the standard deck).
  Use a smaller `scale` for a quick preview.

<!-- agent-start -->
## Start here

For MP4 use `slide_export {"path":"Review.pptx","to":"Review.mp4"}`.

Edit `.pptx` by default. Use `.kslide` on request. Use the returned `id` (`"slide:…"`, `"shape:…"`)
and the forms from `drawing.describe`. Look up parameters with
`slide_commands {"path": …, "query": "<command id>"}` and types with
`slide_query {"path": …, "describe": "<type>"}`.

### Build a presentation

1. `slide_create {"path": "Review.pptx"}`, then `slide_inspect {"path": …}`: each slide's `id`.
   `slide.new {"layout": "blank"}` adds one and answers its id.
2. One `slide_run` per slide with `"target": {"id": "slide:…"}` and the last `revision` as `basis`.
   Its `slide.headerFooter` step puts the footer and slide number on every slide, later ones too.
3. Look: `slide_inspect {"path": …, "target": {"id": "slide:…"}, "preview": true}`; then `slide_check`.

`"as": "chart"` names a step's answer; a later step writes `"$chart"` for its id.

```json
slide_run {"path": "Review.pptx", "target": {"id": "slide:257"}, "steps": [
  {"command": "slide.layout", "params": {"layout": "blank"}},
  {"command": "slide.headerFooter", "params": {"footerText": "Q3 review", "slideNumber": true}},
  {"command": "drawing.insert", "params": {"kind": "textBox", "frame": {"x": 48, "y": 36, "width": 864, "height": 70},
    "text": {"paragraphs": [{"lineSpacing": 1.2, "runs": [{"text": "Revenue grew 31% in Q3", "fontSize": 36, "bold": true}]}]}}},
  {"command": "drawing.insert", "params": {"kind": "table", "frame": {"x": 48, "y": 150, "width": 288, "height": 160},
    "table": {"cells": [["Quarter", "Revenue"], ["Q1", "$0.82M"], ["Q2", "$0.95M"], ["Q3", "$1.24M"]]}}},
  {"command": "drawing.insert", "as": "chart", "params": {"kind": "chart", "frame": {"x": 372, "y": 150, "width": 540, "height": 330},
    "chart": {"kind": "column", "categories": ["Q1", "Q2", "Q3"], "series": [{"name": "Revenue ($M)", "values": [0.82, 0.95, 1.24],
      "color": {"rgb": "#9AA5B1"}, "points": [{"index": 2, "fill": {"color": {"rgb": "#1F6F54"}}}]}]}}},
  {"command": "drawing.chart", "params": {"ids": ["$chart"], "labels": {"value": true, "numberFormat": "0.00"}}}
]}
```

### A template, or a presentation to change

1. `slide_create {"path", "from"}` copies a template. One `slide_inspect` reads it whole: each shape's
   `id`, `frame`, words and look (named in `formats`), and what each layout holds.
2. Write it all in one `slide_run`. New words take the look of those they replace, so give words
   alone: `drawing.text {"ids": ["shape:…"], "text": {"paragraphs": [{"runs": [{"text": "…"}]}]}}`; a
   whole table's `{"ids", "cells": [["…", "…"], …]}`; new rows: `table.insertRowBelow {"id", "row",
   "cells"}`. A chart: `drawing.chart {"ids", "title", "categories", "series"}`. Slides: `slide.new`,
   `slide.delete`, `slide.move {"ids", "to"}`.
3. Look at the slides, then `slide_check`: is sample text left?

### When something is wrong

| You see | Do |
|---|---|
| `` `text` is the text object `` | write `{"paragraphs": [{"runs": [{"text": "…"}]}]}` |
| a colour refused | `{"rgb": "#1F6F54"}` or `{"theme": "accent1"}` |
| `holds the number …` | name the object by its `id` from an answer |
| `is the editor's, not an agent's` | use the command it names |
| `conflict` | read `others`; send again with the new `revision` |

### What the checks ask

Titles 28 pt or more in bold, body 18 pt or more, contrast 4.5:1; text fits its box and stays on
the slide; about 60 words a slide at most; alt text on pictures.
<!-- /agent-start -->

## Addressing and coordinates

- Coordinates are **points** on the slide: `x` grows right, `y` grows **down**, `(0, 0)` is the
  top-left corner. A new deck's slide is 960 × 540 pt; `slide_inspect {path}` answers `slideSize`.
  A `frame` is `{x, y, width, height}`, with `rotation` (degrees, clockwise) and `flipH`/`flipV`
  when it has them: what `slide_inspect` and `drawing.describe` read and the commands take.
- **One id per object.** `slide_inspect {path}` lists each slide by `id` (`"slide:<n>"`) and its
  shapes by `id`, a shape's `"shape:<identity>"` (32 hex digits).
  Receipts, `others`, `conflicts`, diagnostics and `slide_query` name them the same
  way, and every command takes that id: `ids` on commands that act on several objects, `id` on
  those that act on one. A shape's id names its slide, stays the same across saves, moves to
  another slide, grouping and ungrouping, and needs no slide beside it. A number is no shape id.
- **Name the slide a step works on** by its id: the run's `target: {"id": "slide:<n>"}`, or one
  step's `at: {"part": {"id": "slide:<n>"}}`, which wins over the run's `target`. A slide's place
  (`{"slide": N}`, `{"slideId": n}`) is refused. Commands that make something (`drawing.insert`,
  `slide.background`) act there.
- A step is `{command, params?, as?, at?}`. `as` names the step's answer; a later step of the run
  writes `"$name"` where it needs that answer's id.
- **A slide is named by its id.** Every command that takes a slide takes its id, `"slide:<n>"` as
  `slide_inspect` lists it: `id` (or `ids` where it acts on several), and left out, the slide the
  run's `target` names. A section is named by `"section:<identity>"`; a layout by its type
  (`"blank"`, `"titleAndContent"`, …) or, for a custom layout, `"layout:<identity>"`: what a slide's
  `layout` reads. A position appears only where something goes (`at` of `slide.new`, `to` of
  `slide.move` and `section.move`) and counts from **1**.
- [`slide.delete`](/kits/slide/commands/slide.delete/) `{ids: ["slide:262", "slide:270"]}` deletes
  several slides at once; [`slide.move`](/kits/slide/commands/slide.move/) `{ids, to}` moves them
  together, the first to position `to`.
- **Text, tables and charts are parts of their shape**: in the object model a shape's text body,
  table and chart, and their paragraphs, rows and columns, keep object ids that last only while the
  server has the file open. Receipts name a change inside a shape by the shape's id. Sections
  (`section:<guid>`) and custom shows are objects too.

## What a call changed, and what others changed

- **Receipts.** A successful `slide_run` answers `changes`: `created`, `changed`
  (with `edits`, each field `before` and `after`), `moved` (`from`, `to`) and `deleted` (with `at`,
  where it was), by tool ids, and `diagnostics: {new, resolved}`. Equal edits of several objects
  may be compressed as `footprint: [{ids: [...], edits: [{field, by}]}]`; `by` is the numerical
  change. Request `changes: "all"` for each object's full before and after values. You do not need to inspect again
  to see what a run changed. A change inside a shape is listed under the shape, at the path to
  what changed: a text edit is `{"id": "shape:6a4063de16985dbea293b1b9f1dfdf5a", "type": "Shape", "fields":
  ["text.paragraphs.0.text"], "edits": [{"field": "text.paragraphs.0.text", "before": "Title",
  "after": "Results"}]}`; a slide's notes are listed under the slide (`notesBody.paragraphs.0`).
- **Pass the latest `revision` as `basis`.** Every answer of inspect, query and run has a
  short `revision`. Pass the last one you were given as `basis` on your next call: the answer then
  says what others (people, other agents, changes made in the file) changed since, in `others`
  (with `by`).
- **A `conflict`** (retryable) means others changed what the write acts on since your `basis`: a
  target or its slide was `deleted`, `relocated` (moved, or other slides inserted or deleted before
  it: the place you named holds another slide now; the conflict names that slide's id and
  `now` its number now), or `changed` (another edit of a held field),
  or `unknown` (a change in the file the server cannot describe object by object). Nothing was
  run. Read `others` and `conflicts`, inspect again if you need to, decide again, and send the call
  with the `revision` the refusal gives as `basis`. Do not undo others' changes. Changes outside the held dependencies allow your write; another shape can be a dependency
  through a connector, group, layout, theme or copied value. Some holds remain broad (below).
  Your own earlier edits do not count as changes by others.
- **After a change made in the file** (another program saved it), your target and its slide are
  followed through the change: a write on a shape the other program edited (its text included) is
  refused as `changed`, a place that now holds another slide as `relocated`, a shape or
  slide it deleted as `deleted`, and a write on a shape or slide it did not touch applies.
  `others` names what the other program changed and nothing else, as receipts do: a text edit by
  the shape and the path to its text, a slide it added or duplicated under `created`, a slide's
  new layout under the slide, a table cell's text as one edit under the table's shape
  (`table.cells.<row>:<col>.text.paragraphs.0.text`; the key is not an id you can use), and a
  replaced picture image counted in `unnamed` (`{"Media": {"changed": 1}}`). A file saved again
  unchanged is no change. If another program numbers shapes again while preserving their stored
  identities, writes through those identities still reach the same shapes.
  Presentations of any size are compared object by object (on one of a thousand slides a write after a
  change made in the file takes some seconds longer). What your own writes leave in the presentation is
  what its saved file holds (sizes, rotations and shrink-to-fit scales as the file rounds them), so
  your own edits never come back as changes by others. Known exceptions, which name shapes you did
  not touch in `others` after a change made in the file: some imported chart/media relationships,
  animation targets, transition XML and font metadata do not survive save/reopen unchanged.
  Text-run ids are paired by the SDK when comparing a reread. A cross-slide shape move is a move
  in both its receipt and the saved file (its `address`, slide and number, changes; nothing is
  deleted or created), and its animations and the comments anchored on it go with it; continue
  writing through the held persistent identity.
- **Name a step's target by its id.** The server checks every object a step names, in `on`, in
  the command's targets parameter and other declared object parameters (a shape given as `id`
  to a command whose targets parameter is `ids`, a connector's ends). Integer parameters are
  object ids only when the completed schema marks them; a scanner checks every command.
  A parameter the command does not take is refused as `invalid-params`, naming it. A step acting
  on the slide named by `at.part` checks its own fields, including its layout; a named shape
  holds the fields the operation consumes. A slide named by
  its id is that slide wherever it is; where slides go (`slide.new`'s `at`, `slide.move`'s `to`)
  has as premise the gap it names: after others inserted, deleted or moved slides before it, the
  step is refused as `relocated`, the conflict giving `place` (the place as you named it, with
  `under`, what it names now). A comment's `anchor.page` is the slide's id. Animation effects,
  timing, options, sounds and removal by `index` or `indices` hold those animations; reordering
  holds the animation list. Another animation's timing can change independently, but moving an
  animation into an addressed index is refused.
  Animation operations selecting shapes by id hold the whole animation list, including newly
  added animations. This can also refuse an edit after another shape's animation changed.
  Retry with the refusal's `revision` after inspecting.

### Handler Readings And Guard Limits

The handlers and engine operations behind all **193** advertised writes have been read, including
`text.edit`'s stored-body creation path; static metadata rows also cover 29 editor/query
commands. The readings live in `bindings/wasm/tests/declarations_independent.rs` and its family
files (`bindings/wasm/tests/declarations_independent/`). Its dynamic comparison covers **802 call
paths over the 193 write commands** and finds no command whose declared premises differ from
what its handler reads (`DIFFERING_FLOOR` is zero); static metadata equality passes too. Some
paths and editor-state facts are pinned by review (their row comments say why); they are
not counted as blind readings. This comparison does not prove every conceivable call path.

What writes hold depends on the call path:

- File replacement and history commands hold the presentation whole; properties hold only replaced
  properties. Slide creation/copy/deletion holds the shapes, threads, layouts and section
  membership it consumes; slides named by id are held wherever they are, and where slides go holds that gap. Slide-list
  traversal uses `~slideOrder`, independently of slide names/content.
- Text/format writes hold the relevant body paragraphs/properties, table cells or chart member.
  Toggles and fit/refit paths add inherited defaults, placeholder search inputs, theme fonts,
  geometry and frames when read. Table grid operations hold rows, columns, cells and frame;
  style/options paths hold the properties they replace. Selection fallbacks are represented.
- Geometry/group/order writes hold consumed target fields, ancestor frames, affected siblings,
  rerouted connectors and their other endpoints, order neighbours, animations, counts or slide
  size as needed. Picture operations hold consumed picture fields and reused media bytes;
  chart operations hold the affected `chart.parts` members, and a chart's fill, line and shadow
  hold its `chart.parts.chartArea`. Clipboard paths hold the source
  facts they copy, while the session buffer itself remains a limit below.
- Themes/design/masters hold changed properties and refit inputs. Transition propagation holds
  its source and destination slide list; animation paths hold the addressed animation or list.
  Comment threads and comments are held by their identity (`thread:<id>`: whether it is resolved and
  its place, and its comments when it is deleted; `comment:<id>`: its text); anchored additions
  hold the slide and the shape their anchor names, allowing content-only edits.
  Fields and hyperlinks add footer/layout inputs, edited text inputs, destination place and
  destination title only on paths that use it. Poster extraction holds
  the referenced clip bytes.

Still open: command table and animation operations can refuse unrelated later edits. A history
reread keeps the local number of media whose part and bytes are unchanged. Slide creation with an
owned notes body replays. Closing returns `closed:true`, stops guarded and ordinary runs, marks
later steps `notRun`, and does not save.

Clipboard/painter buffers, last-used styling, preferences, history and media clock are not all
in the editor snapshot. Group reparenting can change ancestry without changing a held ancestor
frame. Default styles, inherited style JSON, group children, animation lists and section
membership still have broad holds that can refuse independent edits. Within the shared
ancestor-body helper, the narrowing to ancestor `text.props` is limited to reviewed clipboard paths.
`drawing.chart` holds only the chart parts a change names. Deletion
protects whole removed objects. The 802 structural paths do not provide complete
outside-file behavior coverage or prove every conceivable call path. The mixed table
(seed `0x9e3779b97f4a7c15`, rules unchanged) has no false refusals and no wrong writes; its
narrow scenario set does not close these gaps.

## Workflow

1. `slide_inspect {path}` reads the whole presentation: its size, each slide's `notes` and objects
   under `shapes` (`id`, `kind`, `name`, `placeholder`, `frame`, `text`, a table's `cells`, a chart's
   `title`, `categories` and `series`), and each layout with the `placeholders` it holds. How words
   look is named by `format` and listed once in `formats`, with the members `drawing.text` takes for a
   paragraph and its runs; a text with more than one look is read as `paragraphs`. A member that is not
   there is at rest: a shape that is no placeholder has no `placeholder`. In a long deck, the slides
   one answer has no room for give only `shapeCount`; `slide_inspect {path, target: {id:
   "slide:<n>"}}` reads one of them. `drawing.describe` reads an object in full, in the form the
   `drawing.*` commands take back; `preview: true` draws the slide. Reading moves nothing.
2. `slide_commands {path, query}` finds a command and lists its members; `slide_query {path,
   describe: "<type>"}` gives that type's form, and `typesMore` the types it refers to. Use the exact `id` they give; an unknown id fails
   and names the nearest commands.
3. `slide_run {path, target, steps}`. Steps run in order; a failing step stops the call and the
   steps before it are undone, so nothing is saved: read `error.index`, fix that step and send the
   run again. Pass the last `revision` as `basis`, and read the answer's `changes` and `others`.
4. `slide_check {path}`; resolve what it reports, then check again.

## Replace words and keep their look

[`drawing.text`](/kits/slide/commands/drawing.text/) `{ids, text}` with runs that give only `text`
keeps the look of the words they replace (font, size, bold, colour, bullet, list level), also in a
paragraph more than there was, which looks as the last one does. To give part of a paragraph another
look, give that part its own run. A whole table is written in one step, each cell keeping its look:
`{ids: [table], cells: [["Task", "Owner"], ["Draft", "Lin"]]}`, a list for each row and a text for each
cell of the table's size; a cell under a merged one is `""`. A table with too few rows takes more with
`table.insertRowBelow {id, row, cells: [["Review", "Ada"], ["Print", "Sam"]]}`, a row for each, looking as
row `row`, with those words in it; one with too many, `table.deleteRow` first.
In a cell's plain text, CRLF, CR and LF each start one new paragraph. Reading the cell
back gives LF between paragraphs, including empty ones.

## Common tasks

| Need | Command and parameters |
|---|---|
| Blank slide | [`slide.new`](/kits/slide/commands/slide.new/) `{layout: "blank"}` |
| Shape, text box, chart, table, picture | [`drawing.insert`](/kits/slide/commands/drawing.insert/) `{kind, geometry, frame, fill, stroke, text, chart, table, picture}` |
| Text and its look | [`drawing.text`](/kits/slide/commands/drawing.text/) `{ids, text}`; a run's `link` (`{"kind": "url", "url": "https://…"}` or `{"kind": "slide", "slide": "slide:<n>"}`) links its words |
| Speaker notes | [`slide.notes`](/kits/slide/commands/slide.notes/) `{id, text}`: `text` is a plain string, not a text object; a line break starts a paragraph |
| All the words of a table | [`drawing.text`](/kits/slide/commands/drawing.text/) `{ids: [table], cells: [["…", "…"], …]}` |
| One table cell's text | [`drawing.text`](/kits/slide/commands/drawing.text/) `{ids: [table], cell: {row, column}, text}`, each counted from 0 as `table.cells[row][column]` of `drawing.describe` |
| Fill, outline, geometry | [`drawing.format`](/kits/slide/commands/drawing.format/) `{ids, fill, stroke, geometry, effects}`; a chart's are those of its chart area, and its effect is a shadow |
| Frame, move, turn | [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids: [one id], frame}` or `{ids, dx, dy}` |
| Chart data and options | [`drawing.chart`](/kits/slide/commands/drawing.chart/) `{ids, kind, grouping, categories, series, legend, labels, text: {fontSize, color, fontFamily, bold}, axes}`; a series' `points: [{index, fill: {color}}]` colour single bars; an axis is named by its `id` (1 the category axis, 2 the value axis, 4 the secondary value axis, there once a series is `secondary: true`, in that call too); a scatter chart's X values are its `categories`, numbers as texts |
| Connector | [`drawing.connect`](/kits/slide/commands/drawing.connect/) `{from, to}` |
| Order, group | [`drawing.arrange`](/kits/slide/commands/drawing.arrange/) `{ids, order}`, [`drawing.group`](/kits/slide/commands/drawing.group/) `{ids}` |
| Delete objects | [`drawing.delete`](/kits/slide/commands/drawing.delete/) `{ids}` |
| Table | `drawing.insert {kind: "table", frame, table: {cells: [["Region", "Sales"], ["East", "10"]], widths?, heights?, headerRow?, totalRow?, fills?, textSize?}}` |
| Picture | `drawing.insert {kind: "picture", frame, picture: {path, description}}` (an image file in the workspace) |
| Bullets, numbering, indents, spacing, list level | [`drawing.text`](/kits/slide/commands/drawing.text/) with a paragraph's `bullet`, `indentLeft`, `indentFirstLine`, `spaceBefore`, `spaceAfter`, `lineSpacing`, `level`, `bulletColor`, `bulletSize`, `rightToLeft`; a run's `strikethrough`, `highlight`, `caps`, `spacing`, `baseline`, `stroke`, `effects` |
| Theme | [`theme.set`](/kits/slide/commands/theme.set/) `{name}` (names from [`theme.list`](/kits/slide/commands/theme.list/)) |

A colour is a colour object, as the slides store it and `drawing.describe` reads it:
`{"rgb": "#C00000"}`, or `{"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}], "alpha": 0.5}`.
Lengths are points and angles degrees, in parameters and in what the reads answer alike.

## Comments

A comment thread is on a slide, on a shape of it, or on text of a shape, at a point.
`comment.add {anchor, body}` starts one and answers its id: `anchor` says where, `{page: "slide:<n>"}`
or `{ids: [shape id]}` (which names its slide), with `point: {x, y}` in points or, for words of the
shape, `range: {start, end}`, characters of its text, one between paragraphs, which follows the text
as it is edited. `comment.list` answers `{threads}`, each with its `id` (`thread:<id>`), its anchor
and its comments (`comment:<id>` each). `comment.reply {id, body}`, `comment.resolve {id}` and
`comment.move {id, anchor}` take a thread's id, `comment.edit {id, body}` a comment's, and
`comment.delete {id}` a comment's or a thread's.

You write as yourself: a comment carries your name and the time, so `name`, `author` and `created` are
not yours to give. You change the text of your own comments alone and answer the others with
`comment.reply`. A thread whose shape or slide was deleted stays, with `orphaned: true` and what it was
on; answer it, resolve it, or give it a new place with `comment.move`. `comment.add`,
`comment.reply` and `comment.edit` take `mentions: [{person, name, start, length}]`: the people the
body mentions, each where it says "@" + their name (letter case aside), `start` and `length` in
UTF-16 units of the body (as a JavaScript string counts); any other is refused. `comment.edit`
replaces them: give them again to keep them; without `mentions` the comment mentions no one. `file.properties` reads the
presentation's facts and metadata; it changes metadata only with `set`.

The kit reads and writes files only in the workspace, through the host: `drawing.insert`'s
`picture.path`, and the `path` of `image.change`, `audio.insert`, `video.insert` and `font.embed`,
name a file by its path in the workspace (`assets/logo.png`), whatever folder the presentation is
in; a path outside the workspace is refused. The host opens, saves and exports presentations. Use `kit_export` with `path` and `to` for an MP4, PDF or PNG. For a picture of one
slide, pass its number from 1 in `options`, for example `{"pages":"2"}`.
A picture a presentation links (rather than holds) is never read.

The kit draws text with the fonts the presentation embeds, then those of this computer, which the
host lends it, then its own: a family none of them has is drawn with a substitute, which
`slide_check` reports as `slide.font-substituted`. A font of this computer is not in the file; to
draw the text the same everywhere, embed its font file from the workspace with [`font.embed`](/kits/slide/commands/font.embed/) `{path}`; a `.pptx` saved from the
presentation then carries the font too. A font whose licence forbids embedding is refused.

## Example: fix what the check reports

`Pitch.kslide` has a rectangle someone dragged off the slide.

```json
slide_check {"path": "Pitch.kslide"}
```

→

```json
{"diagnostics": [{"code": "slide.off-slide", "severity": "warning",
  "message": "\"Rectangle 3\" lies entirely outside the slide, so the show never displays it.",
  "target": {"objectId": "shape:8c1f0b5e2d7a4c3b9e6f1a2d3c4b5a69", "path": "shape:8c1f0b5e2d7a4c3b9e6f1a2d3c4b5a69.frame",
    "part": "slide:257"},
  "fix": {"command": "drawing.transform", "params": {"ids": ["shape:8c1f0b5e2d7a4c3b9e6f1a2d3c4b5a69"], "dx": -1200.0, "dy": 0.0}}}]}
```

A target's `path` is its object (`objectId`) or the field of it the finding is about,
`<objectId>.<field>`.

Run the fix as it is (the person asked to clean up the slide), then check again:

```json
slide_run {"path": "Pitch.kslide", "steps": [
  {"command": "drawing.transform", "params": {"ids": ["shape:8c1f0b5e2d7a4c3b9e6f1a2d3c4b5a69"], "dx": -1200.0, "dy": 0.0}}]}
slide_check {"path": "Pitch.kslide"}
```

→ `{"diagnostics": []}`.

## Pitfalls

- **An id that names nothing:** the answer says which slide it looked on. Read the slide again with
  `slide_inspect {path, target: {id: "slide:<n>"}}` and use the `id`s it lists.
- **Part of a text:** to give part of a text another look, give it its own run in `drawing.text`.

## Checks

`slide_check` lists what is wrong with the presentation. Each diagnostic has a stable `code`, a
`severity` (`error`, `warning` or `info`), a `message`, a `target` and, for some, a `fix`: a
command step to run as it is. Act on the code, not on the message. A `fix` is a suggestion: run it
only when it is what the person asked for. A diagnostic's `target` (`{part, objectId, path}`)
previews as it is: `slide_inspect {"path": …, "target": <the diagnostic's target>, "preview": true}`
draws the object it is about, with a little of the slide around it, or the slide when it is about
the slide. Every code the kit reports is on the
[checks page](/kits/slide/checks/).

| Code | Severity | What to do |
|---|---|---|
| `slide.missing-media` | error | The picture or clip has no bytes: insert it again or delete the shape |
| `slide.unreadable-picture` | error | The bytes are not a picture: insert a PNG, JPEG, GIF, WebP, BMP, TIFF or SVG |
| `slide.text-overflow` | warning | `fix`: [`drawing.text`](/kits/slide/commands/drawing.text/) `{ids, text: {autofit: {kind: "shrink"}}}`; or shorten the text, or enlarge the box |
| `slide.text-overlap` | warning | The message names both shapes: move one ([`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, dx, dy}`), give a box room ([`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids: [one id], frame}`), or shorten its text |
| `slide.effects-dropped` | warning | Reduce the shadow, glow, soft edge or reflection size |
| `slide.font-substituted` | warning or info | Embed the font file from the workspace with [`font.embed`](/kits/slide/commands/font.embed/) `{path}`, or choose a family the kit has in [`drawing.text`](/kits/slide/commands/drawing.text/) (a run's `fontFamily`) (info: a stand-in with the same metrics) |
| `slide.missing-glyph` | warning | The message names the characters: write the text without them, or embed a font file that has them with [`font.embed`](/kits/slide/commands/font.embed/) `{path}` |
| `slide.off-slide` | warning | `fix`: [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, dx, dy}` puts it back on the slide; or delete it |
| `slide.text-off-slide` | warning | `fix`: [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids: [one id], frame}` moves the box so its text is inside the slide, or, for a box on the slide whose text runs out of it, [`drawing.text`](/kits/slide/commands/drawing.text/) `{ids, text}` wraps the text or shrinks it to the box |
| `slide.empty-placeholder` | info | Fill it with [`drawing.text`](/kits/slide/commands/drawing.text/), or `fix`: [`drawing.delete`](/kits/slide/commands/drawing.delete/) `{ids}` |
| `slide.small-text` | info | Enlarge the named text and its box |
| `slide.low-contrast` | info | Change the text colour or its backing |
| `slide.empty-space` | info | Enlarge the main visual or spread the composition across the available area |
| `slide.body-underuse` | info | The reported body content spans under 60% of the available height. Enlarge the main visual or spread the body items vertically |
| `slide.overcrowded` | info | Shorten the visible copy or divide the content across two slides |
| `slide.repeated-layout` | info | Recompose one of the listed pages around its takeaway |
| `slide.partly-off-slide` | info | The shape reaches past the named edge: keep it for a deliberate bleed, or `fix`: [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids: [one id], frame}` |
| `slide.missing-alt-text` | info | Describe the picture: [`shape.altText`](/kits/slide/commands/shape.altText/) `{ids, altText}` (or `decorative: true`) |

`slide.render-failed` (error) means the renderer could not draw a slide: simplify what was last
changed on it.
