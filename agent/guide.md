# Slide kit

The Slide kit opens, edits and checks presentations (`.pptx` and `.kslide`, both ways). An agent can
add and delete slides, choose layouts and themes, write and format text, insert shapes, pictures,
tables and charts, move and size shapes, check the slides for missing media, overflowing text and
shapes off the slide, comment on slides and shapes, and export the presentation to PDF, PNG, JPEG
or a text outline.

## Tools

The kit's prefix is `slide`. Its tools are:

| Tool | Does |
|---|---|
| `slide_inspect` | The presentation as JSON (slides, layouts and size), or one slide's shapes, with a preview |
| `slide_query` | Reads objects of the presentation's object model by id, or by following fields from the root |
| `slide_commands` | Finds commands by keywords, each with its parameter schema |
| `slide_run` | Runs a list of command steps |
| `slide_batch` | Runs one batch of object-model operations |
| `slide_check` | What is wrong with the presentation, as diagnostics |
| `slide_create` | Makes a new presentation: `.pptx` by default, `.kslide` (Kition's own format) only when asked for by name |
| `slide_export` | Writes the presentation to a new PDF, PNG, JPEG or `.txt` (outline) file |
| `slide_draft_ready`, `slide_draft_reopen` | Asks the person to review your draft, or takes it back to edit |

Every tool takes `path`, the presentation's path in the workspace. With `draft: true` your edits go
to your draft of the presentation and leave the file as it is; only the person merges or discards a
draft.

## Export and handoff

For a request to convert `Review.pptx` to PDF in DeepSeek Harness, call the unified `mcp__kition__kit_export` with `{"path":"Review.pptx","to":"Review.pdf","format":"pdf"}`. After it succeeds, hand the exported file to the person with `present {"files":[{"path":"Review.pdf","description":"Review PDF"}]}`. To export a PNG, use `"format":"png"`, a `.png` destination and that destination in `present`.

<!-- agent-start -->
## Start here

Slide edits presentations (`.pptx`; `.kslide` only when asked by name). The one rule:
build each slide from `drawing.*` objects, name an object by the `id` an answer gave (`"shape:…"`,
it names its slide too), and write each value as `drawing.describe` reads it back. Unsure of a
member or a word? Ask: `slide_commands {"path": …, "query": "drawing.insert"}` lists a command's
members, `slide_query {"path": …, "describe": "office.TextBody"}` a value's full form.

### The loop

1. `slide_create {"path": "Review.pptx"}`; make its slide 1 blank (`slide.layout {"layout": "blank"}`);
   add slides with `slide.new {"layout": "blank"}`.
2. One `slide_run` per slide with `"target": {"slide": n}` (from 1) and the last `revision` as `basis`.
3. Look: `slide_inspect {"path": …, "target": {"slide": n}, "preview": true}`.
4. `slide_check`; fix with the same `drawing.*` commands.

### One slide

`"as": "card"` names a step's answer; a later step writes `"$card"` for its id.

```json
slide_run {"path": "Review.pptx", "target": {"slide": 1}, "steps": [
  {"command": "slide.layout", "params": {"layout": "blank"}},
  {"command": "drawing.insert", "params": {"kind": "textBox", "frame": {"x": 48, "y": 36, "width": 864, "height": 70},
    "text": {"paragraphs": [{"runs": [{"text": "Revenue grew 31% in Q3", "fontSize": 36, "bold": true}]}]}}},
  {"command": "drawing.insert", "as": "card", "params": {"kind": "shape", "geometry": {"preset": "roundRect"},
    "frame": {"x": 48, "y": 150, "width": 276, "height": 140}, "fill": {"color": {"rgb": "#1F6F54"}},
    "text": {"verticalAlign": "top", "insets": [20, 20, 20, 20], "paragraphs": [
      {"align": "left", "runs": [{"text": "ARR $1.24M", "fontSize": 32, "bold": true, "color": {"rgb": "#FFFFFF"}}]},
      {"align": "left", "runs": [{"text": "Up from $0.95M in Q2", "fontSize": 20, "color": {"rgb": "#FFFFFF"}}]}]}}},
  {"command": "drawing.insert", "as": "chart", "params": {"kind": "chart", "frame": {"x": 372, "y": 150, "width": 540, "height": 330},
    "chart": {"kind": "column", "categories": ["Q1", "Q2", "Q3"], "series": [{"name": "Revenue ($M)", "values": [0.82, 0.95, 1.24]}]}}},
  {"command": "drawing.connect", "params": {"from": "$card", "to": "$chart"}}
]}
```

### When something is wrong

| You see | Do |
|---|---|
| `` `text` is the text object `` | write `{"paragraphs": [{"runs": [{"text": "…"}]}]}` |
| a colour refused | `{"rgb": "#1F6F54"}` or `{"theme": "accent1"}`, never `"#hex"` |
| `has no member X: its members are …` | use a listed member |
| `holds the number …`, `expected a string` | name the shape by its `id` from an answer |
| `no command X; did you mean Y?` | use Y |
| `slide.text-overflow` | larger `frame`, shorter text, or `text.autofit {"kind": "shrink"}` |
| `slide.off-slide`, `slide.text-off-slide` | `drawing.transform` its `frame` inside 960 × 540 pt |
| `slide.empty-placeholder` | make slide 1 blank, or `drawing.delete` it |
| `slide.text-overlap` | move one box (`drawing.transform`) |
| `slide.low-contrast`, `slide.small-text` | darker text or lighter fill; 18 pt or more |
| `conflict` | others changed it: read `others`, then send again with the new `revision` |

### What the checks ask

- Titles 28 pt or more in bold, body 18 pt or more, contrast 4.5:1 (3:1 from 24 pt).
- Text fits its box and stays on the slide, no text over text, about 60 words a slide at most.
- Content spans the slide; one background through the deck; varied arrangements; alt text on pictures.
<!-- /agent-start -->

## Addressing and coordinates

- Coordinates are **points** on the slide: `x` grows right, `y` grows **down**, `(0, 0)` is the
  top-left corner. A new deck's slide is 960 × 540 pt; `slide_inspect {path}` answers `slideSize`.
  A `frame` is `{x, y, width, height}`, with `rotation` (degrees, clockwise) and `flipH`/`flipV`
  when it has them: what `slide_inspect` and `drawing.describe` read and the commands take.
- **One id per object.** `slide_inspect {path, target: {slide: N}}` lists each shape and the
  slide by `id`: a shape's is `"shape:<identity>"` (32 hex digits), the slide's `"slide:<n>"`.
  Receipts, `others`, `conflicts`, diagnostics, `slide_query` and `slide_batch` name them the same
  way, and every command takes that id: `ids` on commands that act on several objects, `id` on
  those that act on one. A shape's id names its slide, stays the same across saves, moves to
  another slide, grouping and ungrouping, and needs no slide beside it. A number is no shape id.
- **Name the slide a step works on** with the run's `target: {"slide": N}` (from 1), or one
  step's `at: {"part": {"slide": N}}`, which wins over the run's `target`. Commands that make
  something (`drawing.insert`, `slide.background`) act there.
- A step is `{command, params?, as?, at?}`. `as` names the step's answer; a later step of the run
  writes `"$name"` where it needs that answer's id.
- **Two counting bases.** Slides named in a call count from **1** (`target.slide`, `at.part.slide`,
  diagnostics' `target.slide`). Command parameters that are positions count from **0** (their schema
  says so): `index`, `at` of `slide.new`, `from`/`to` of `slide.move`, a comment anchor's `page`
  (a string). The one exception, [`show.setup`](/kits/slide/commands/show.setup/)'s `from` and
  `to`, counts from 1.
- To delete several slides, pass their ids at once, [`slide.delete`](/kits/slide/commands/slide.delete/)
  `{ids: ["slide:262", "slide:270"]}`: indexes shift after each deletion.
- **Text, tables and charts are parts of their shape**: in the object model a shape's text body,
  table and chart, and their paragraphs, rows and columns, keep object ids that last only while the
  server has the file open. Receipts name a change inside a shape by the shape's id. Sections
  (`section:<guid>`) and custom shows are objects too.

## What a call changed, and what others changed

- **Receipts.** A successful `slide_run` or `slide_batch` answers `changes`: `created`, `changed`
  (with `edits`, each field `before` and `after`), `moved` (`from`, `to`) and `deleted` (with `at`,
  where it was), by tool ids, and `diagnostics: {new, resolved}`. Equal edits of several objects
  may be compressed as `footprint: [{ids: [...], edits: [{field, by}]}]`; `by` is the numerical
  change. Request `changes: "all"` for each object's full before and after values. You do not need to inspect again
  to see what a run changed. A change inside a shape is listed under the shape, at the path to
  what changed: a text edit is `{"id": "shape:6a4063de16985dbea293b1b9f1dfdf5a", "type": "Shape", "fields":
  ["text.paragraphs.0.text"], "edits": [{"field": "text.paragraphs.0.text", "before": "Title",
  "after": "Results"}]}`; a slide's notes are listed under the slide (`notesBody.paragraphs.0`).
- **Pass the latest `revision` as `basis`.** Every answer of inspect, query, run and batch has a
  short `revision`. Pass the last one you were given as `basis` on your next call: the answer then
  says what others (people, other agents, changes made in the file) changed since, in `others`
  (with `by`).
- **A `conflict`** (retryable) means others changed what the write acts on since your `basis`: a
  target or its slide was `deleted`, `relocated` (moved, or other slides inserted or deleted before
  it, so the slide number you gave now names another slide; the conflict names that slide's id and
  `now` its number now), or `changed` (another edit of a held field),
  or `unknown` (a change in the file the server cannot describe object by object). Nothing was
  run. Read `others` and `conflicts`, inspect again if you need to, decide again, and send the call
  with the `revision` the refusal gives as `basis`. Do not undo others' changes. Changes outside the held dependencies allow your write; another shape can be a dependency
  through a connector, group, layout, theme or copied value. Some holds remain broad (below).
  Your own earlier edits do not count as changes by others.
- **After a change made in the file** (another program saved it), your target and its slide are
  followed through the change: a write on a shape the other program edited (its text included) is
  refused as `changed`, a slide number that now names another slide as `relocated`, a shape or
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
  holds the fields the operation consumes. A slide command
  that names its slide by its place (`index`, a move's `from` and `to`, a new slide's `at`) has as
  premise that the slide there is still the one that was: after others inserted, deleted or moved
  slides before it, it is refused as `relocated`, the conflict giving `place` (the place as you
  named it, with `under`, the slide it names now). When `slide.delete` gives `ids`, an unused
  `index` is not a premise. `comment.add`'s `anchor.page` (counted from 0, as a string) names a slide whose place is a
  premise. Animation timing, options and removal by
  `index` hold that animation; reordering holds the animation list. Another animation's timing
  can change independently, but moving an animation into the addressed index is refused.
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
  membership it consumes; indexed slide operations hold their addressed places. Slide-list
  traversal uses `~slideOrder`, independently of slide names/content.
- Text/format writes hold the relevant body paragraphs/properties, table cells or chart member.
  Toggles and fit/refit paths add inherited defaults, placeholder search inputs, theme fonts,
  geometry and frames when read. Table grid operations hold rows, columns, cells and frame;
  style/options paths hold the properties they replace. Selection fallbacks are represented.
- Geometry/group/order writes hold consumed target fields, ancestor frames, affected siblings,
  rerouted connectors and their other endpoints, order neighbours, animations, counts or slide
  size as needed. Picture operations hold consumed picture fields and reused media bytes;
  chart operations hold the affected `chart.parts` members. Clipboard paths hold the source
  facts they copy, while the session buffer itself remains a limit below.
- Themes/design/masters hold changed properties and refit inputs. Transition propagation holds
  its source and destination slide list; animation paths hold the addressed animation or list.
  Comment ordinal paths hold thread identity and addressed slide position; anchored additions
  hold anchor identity/existence and its address when positional, allowing content-only edits.
  Fields and hyperlinks add footer/layout inputs, edited text inputs, destination place and
  destination title only on paths that use it. Poster extraction holds
  the referenced clip bytes.

The kit reconciles a reread of its saved file: a document
with no history takes the file as read; one with history records the file's difference outside
both undo histories, so an agent's undo takes back only its own step. When another program
renumbered shapes in a session with history, the reread is refused rather than pair shapes by
number. When persisted layout identities and their order are unchanged, history rereads retain
the local part numbers; a changed layout set or order is refused safely.
Raw `slide_batch` operations declare their premise contract (`batchOps`), including positional
paragraph and table creates and list edits. Without `basis` they apply under their ordinary
validation. With `basis`, nested paragraph and table gaps refuse `relocated` when another writer
shifted the position, and later changes apply. Table rows and columns have immutable identities
within their table; they survive saves, edits and copies in their owning table. Sections use their
standard saved GUID. Layout references use `layout:<identity>`, persisted in the layout's own
extension, independently of part numbers and names. Missing or duplicated import metadata is
repaired deterministically; continuity through an editor that strips it cannot be proven.
A paragraph named by its id after an outside insertion still names that paragraph.

Picture insertion holds the historical media selected by its bytes, even when another writer
changed that media so it no longer matches. Inherited layout text style is held directly. A new
slide holds layout membership and placeholder inputs without holding ordinary layout decoration
text. Guard-only derived facts stay private in receipts while retaining their comparisons.
An isolated premise plan can follow a raw creation before its later insertion into a slide or
shape list; the incomplete plan cannot save, and actual batches still require stored owners.

A raw text offset refuses `relocated` when another writer shifted the text before it, and a
later text edit applies. A section move whose position shifted refuses `relocated`. A chart write
applies after another writer changed only an unrelated chart part (its title). A raw `list.move`
takes its `to` in pre-removal coordinates, as its guard and the platform describe. A raw
positional `list.remove` of a paragraph without `basis` applies: an object a batch takes out of
every container (and inserts nowhere else) leaves the presentation with what it owns, while an object a
batch creates and places nowhere is still refused.

Still open: command table and animation operations can refuse unrelated later edits. A history
reread keeps the local number of media whose part and bytes are unchanged. Slide creation with an
owned notes body replays. Closing returns `closed:true`, stops guarded and ordinary runs, marks
later steps `notRun`, and does not save.

Clipboard/painter buffers, last-used styling, preferences, history and media clock are not all
in the editor snapshot. Group reparenting can change ancestry without changing a held ancestor
frame. Default styles, inherited style JSON, group children, animation lists and section
membership still have broad holds that can refuse independent edits. Within the shared
ancestor-body helper, the narrowing to ancestor `text.props` is limited to reviewed clipboard paths. `shape.resize`, `shape.setFrame`, `shape.adjust`
and `shape.change` retain their matrix's conservative whole ancestor-body holds. Deletion
protects whole removed objects. The 802 structural paths do not provide complete
outside-file behavior coverage or prove every conceivable call path. The mixed table
(seed `0x9e3779b97f4a7c15`, rules unchanged) has no false refusals and no wrong writes; its
narrow scenario set does not close these gaps.

## Workflow

1. `slide_inspect {path}`: the slides, layouts and size. `slide_inspect {path, target: {slide: N}}`
   lists that slide's objects with `id`, `kind`, `frame`, `text` and `fill`; `drawing.describe`
   reads them in full, in the form the `drawing.*` commands take back; `preview: true` draws the
   slide. Reading moves nothing.
2. `slide_commands {path, query}` finds a command and lists its members; `slide_query {path,
   describe: "<type>"}` gives a value's full form. Use the exact `id` they give; an unknown id fails
   and names the nearest commands.
3. `slide_run {path, target, steps}`. Steps run in order; a failing step stops the call and the
   steps before it are undone, so nothing is saved: read `error.index`, fix that step and send the
   run again. Pass the last `revision` as `basis`, and read the answer's `changes` and `others`.
4. `slide_check {path}`; resolve what it reports, then check again.

## Replace a title and keep its style

[`drawing.text`](/kits/slide/commands/drawing.text/) `{id, text}` with runs that give only `text`
keeps each run's look (font, size, bold, colour). For part of a paragraph, edit it in one batch:
query the shape's `text.paragraphs` and use the paragraph's id. Insert first so the new text takes
the run's formatting, then delete the old characters at their new index (count Unicode code
points):

```json
slide_batch {"path":"Review.pptx","basis":"<revision>","ops":[
  {"op":"text.insert","target":"<title paragraph id>","field":"text","index":0,"text":"July results"},
  {"op":"text.delete","target":"<title paragraph id>","field":"text","index":12,"count":4}
]}
```

## Common tasks

| Need | Command and parameters |
|---|---|
| Blank slide | [`slide.new`](/kits/slide/commands/slide.new/) `{layout: "blank"}` |
| Shape, text box, chart | [`drawing.insert`](/kits/slide/commands/drawing.insert/) `{kind, geometry, frame, fill, stroke, text, chart}` |
| Text and its look | [`drawing.text`](/kits/slide/commands/drawing.text/) `{id, text}` |
| Fill, outline, geometry | [`drawing.format`](/kits/slide/commands/drawing.format/) `{ids, fill, stroke, geometry, effects}` |
| Frame, move, turn | [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, frame}` or `{ids, dx, dy}` |
| Chart data and options | [`drawing.chart`](/kits/slide/commands/drawing.chart/) `{id, kind, categories, series, legend, …}` |
| Connector | [`drawing.connect`](/kits/slide/commands/drawing.connect/) `{from, to}` |
| Order, group | [`drawing.arrange`](/kits/slide/commands/drawing.arrange/) `{ids, order}`, [`drawing.group`](/kits/slide/commands/drawing.group/) `{ids}` |
| Delete objects | [`drawing.delete`](/kits/slide/commands/drawing.delete/) `{ids}` |
| Table | [`table.insert`](/kits/slide/commands/table.insert/) `{rows, columns, data, frame}` |
| Picture | [`image.insert`](/kits/slide/commands/image.insert/) `{path}` (in the workspace) or `{data: base64, name, frame}` |
| Bullets, line spacing | [`format.bullets`](/kits/slide/commands/format.bullets/), [`format.lineSpacing`](/kits/slide/commands/format.lineSpacing/) `{ids, …}` |
| Theme | [`theme.set`](/kits/slide/commands/theme.set/) `{name}` (names from [`theme.list`](/kits/slide/commands/theme.list/)) |

A colour is a colour object, as the slides store it and `drawing.describe` reads it:
`{"rgb": "#C00000"}`, or `{"theme": "accent1", "mods": [["lumMod", 0.75]], "alpha": 0.5}`.
Lengths are points and angles degrees, in parameters and in what the reads answer alike.

## Comments

A comment thread is on a slide, or on a shape of it, at a point. `comment.add {body, anchor}`
starts one: `anchor` is `{ids: [shape id], page: "<slide index from 0>", point: {x, y}}`, each
part optional (without `anchor`, the selected shape or the current slide). `comment.list` lists
every thread with its `id`, its anchor and its comments; `comment.reply`, `comment.edit`,
`comment.resolve`, `comment.delete` and `comment.move` name a thread by that `id`, and
`comment.edit` and `comment.delete` one of its comments by `comment`. `file.properties` reads the
presentation's facts and metadata; it changes metadata only with `set`.

The kit reads and writes files only in the workspace, through the host: `image.insert`,
`image.change`, `audio.insert` and `video.insert` take a `path` in the workspace (relative to the
presentation's folder) or base64 `data`; a path outside the workspace is refused. The host opens, saves and
exports presentations. Use `kit_export` with `path` and `to` for a PDF or PNG. For a picture of one
slide, pass its number from 1 in `options`, for example `{"pages":"2"}`.
A picture a presentation links (rather than holds) is never read.

The kit draws text only with its own fonts and the fonts the presentation embeds, whatever this
machine has installed: a family it lacks is drawn with a substitute, which `slide_check` reports as
`slide.font-substituted`. To draw text in a family the kit lacks, embed its font file from the
workspace with [`font.embed`](/kits/slide/commands/font.embed/) `{path}`; a `.pptx` saved from the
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
    "slide": 1},
  "fix": {"command": "drawing.transform", "params": {"ids": ["shape:8c1f0b5e2d7a4c3b9e6f1a2d3c4b5a69"], "dx": -1200.0, "dy": 0.0}}}]}
```

A target's `path` is its object (`objectId`) or the field of it the finding is about,
`<objectId>.<field>`: the field a `slide_batch` `set` writes on that object.

Run the fix as it is (the person asked to clean up the slide), then check again:

```json
slide_run {"path": "Pitch.kslide", "steps": [
  {"command": "drawing.transform", "params": {"ids": ["shape:8c1f0b5e2d7a4c3b9e6f1a2d3c4b5a69"], "dx": -1200.0, "dy": 0.0}}]}
slide_check {"path": "Pitch.kslide"}
```

→ `{"diagnostics": []}`.

## Pitfalls

- **An id that names nothing:** the answer says which slide it looked on. Read the slide again with
  `slide_inspect {path, target: {slide: N}}` and use the `id`s it lists.
- **Part of a text:** to give part of a text another look, give it its own run in `drawing.text`.
- **Run colours through the object model:** a run's `color` set through `slide_batch` text marks is
  accepted but neither drawn nor saved. Set it with `drawing.text` (a run's `color`).

## Checks

`slide_check` lists what is wrong with the presentation. Each diagnostic has a stable `code`, a
`severity` (`error`, `warning` or `info`), a `message`, a `target` and, for some, a `fix`: a
command step to run as it is. Act on the code, not on the message. A `fix` is a suggestion: run it
only when it is what the person asked for. Every code the kit reports is on the
[checks page](/kits/slide/checks/).

| Code | Severity | What to do |
|---|---|---|
| `slide.missing-media` | error | The picture or clip has no bytes: insert it again or delete the shape |
| `slide.unreadable-picture` | error | The bytes are not a picture: insert a PNG, JPEG, GIF, WebP, BMP, TIFF or SVG |
| `slide.text-overflow` | warning | `fix`: [`drawing.text`](/kits/slide/commands/drawing.text/) `{id, text: {autofit: {kind: "shrink"}}}`; or shorten the text, or enlarge the box |
| `slide.text-overlap` | warning | The message names both shapes: move one ([`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, dx, dy}`), give a box room ([`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, frame}`), or shorten its text |
| `slide.effects-dropped` | warning | Reduce the shadow, glow, soft edge or reflection size |
| `slide.font-substituted` | warning or info | Embed the font file from the workspace with [`font.embed`](/kits/slide/commands/font.embed/) `{path}`, or choose a family the kit has in [`drawing.text`](/kits/slide/commands/drawing.text/) (a run's `fontFamily`) (info: a stand-in with the same metrics) |
| `slide.off-slide` | warning | `fix`: [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, dx, dy}` puts it back on the slide; or delete it |
| `slide.text-off-slide` | warning | `fix`: [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, frame}` brings the box inside the slide; or narrow it so its text wraps |
| `slide.empty-placeholder` | info | Fill it with [`drawing.text`](/kits/slide/commands/drawing.text/), or `fix`: [`drawing.delete`](/kits/slide/commands/drawing.delete/) `{ids}` |
| `slide.small-text` | info | Enlarge the named text and its box |
| `slide.low-contrast` | info | Change the text colour or its backing |
| `slide.empty-space` | info | Enlarge the main visual or spread the composition across the available area |
| `slide.body-underuse` | info | The reported body content spans under 60% of the available height. Enlarge the main visual or spread the body items vertically |
| `slide.overcrowded` | info | Shorten the visible copy or divide the content across two slides |
| `slide.repeated-layout` | info | Recompose one of the listed pages around its takeaway |
| `slide.partly-off-slide` | info | The shape reaches past the named edge: keep it for a deliberate bleed, or `fix`: [`drawing.transform`](/kits/slide/commands/drawing.transform/) `{ids, frame}` |
| `slide.missing-alt-text` | info | Describe the picture: [`shape.altText`](/kits/slide/commands/shape.altText/) `{ids, text}` (or `decorative: true`) |

`slide.render-failed` (error) means the renderer could not draw a slide: simplify what was last
changed on it.
