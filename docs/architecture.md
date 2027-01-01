# Kition Slide architecture

How Kition Slide is built today: the layering, the commands and the thin editor, and the rule
that it never crashes (below). Building and testing are in [development.md](development.md). It
holds 23 crates, 1 app (`kition-slide`) and `xtask` (`cargo xtask stats` counts the lines and
`#[test]` functions of each crate).

The repository holds the engine (reachable from `bindings/wasm`), the headless kit executable
(`bindings/headless`), `xtask`, and the kit's own web editor at `web/`. It has no desktop app, CLI
or MCP server of its own.

## Layers

`cargo xtask layers` enforces that a crate depends only on lower layers (the table in
`tools/xtask/src/layers.rs`, which is authoritative).

| Layer | Crates | What they do |
|---|---|---|
| L0 | `geom`, `color`, `kslide` | EMU/pt units, transforms, ~150 preset shape generators re-derived from ECMA-376, adjust handles, hit testing; RGB/HSL and DrawingML colour transforms; the `.kslide` container (bytes only) |
| L1 | `model`, `fonts` | Presentation, masters, layouts, slides, shapes, text, themes, tables, charts, transitions, animations, placeholder inheritance (`resolve`); font database (the fonts the presentation embeds, then the host's, then the files the kit brings, `resources.lock.json`, and the system's) with metric-compatible substitutes for Office fonts (Carlito for Calibri, Caladea for Cambria, Arimo for Arial, Tinos for Times New Roman) |
| L2 | `text`, `format`, `media` | Shaping (HarfRust), UAX #9 bidi, UAX #14 line breaking, autofit, caret hit testing; outline text; media probing, decoding, mixer and clock |
| L3 | `render`, `pptx` | `vello_cpu` raster of slides, masters and layouts (fills, outlines, effects, pictures, tables, charts); PPTX import/export from ECMA-376 |
| L4 | `pdf`, `kdm-model` | PDF export through krilla; the `kit.slide` KDM bridge (Kition's own: the slide file as a kition-base KDM state) |
| L5 | `engine` | Sessions, documents, selection, undo history on shared slide snapshots, the command registry (in `cmd/*`), pointer tools, keys, crash-recovery copies (`recovery.rs`, only where a host names a folder for them: the web and the headless kit name none), whether a presentation is what its file holds (`saved.rs`), the panic guard (`guard.rs`) |
| L6 | `kition-slide-kit` (TABLE key `kit`) | Kition's in-page editor engine (Apache-2.0): the slides as a `KitDocument`, the pointer tools as `KitTools`. The kit's web editor sits above it, outside this Cargo workspace (`web/`) |
| test tooling | `visual` | Renders slides clean and compares them with reference images (SSIM and pixel metrics); its `reference` test runs only with `KITION_SLIDE_REFERENCE_ROOT` set |
| apps | `kition-slide` (the headless kit executable for Kition's agent), `xtask` | Exempt from layering |

Kition SDK’s `kition-media-playback` inspects embedded files, decodes audio and video, and
generates poster frames. Slide’s `media` crate schedules video frames and mixes clips against the
presentation clock, applying their trim, fade and volume settings.

## Data model

The engine edits a `SlideFile` (`crates/engine/model`): slide masters with their themes and
layouts, slides, sections, custom shows, media, document properties and show settings. Shapes are a
tree; what a shape is (`ShapeKind`) is a shape (or a text box), a picture, a group, a connector, a
table, a chart, a media clip, an ink layer, or an object read from a PPTX that Kition Slide does not
model (`opaque`: its XML is kept and written back). Text bodies hold paragraphs of runs with
DrawingML properties; formatting resolves slide → layout → master → theme at render time.
Transitions live on slides; animations are the flat ordered list the Animation Pane shows, rebuilt
into the PPTX timing tree on save. An animation left as it was read keeps its part of the file's tree.

A document is stored as a `kit.slide` KDM state (`crates/kdm/kdm-model/model/schema.json`): one
object table, written to a `.kslide`'s `content.json`.

```text
SlideFile ─ masters ─ Master ─ layouts ─ Layout ─ shapes ─ Shape
          ─ slides  ─ Slide  ─ shapes ─ Shape ─ body ─ TextBody ─ paragraphs ─ Paragraph (text)
                                              ─ children (a group), table ─ Table, chart ─ Chart,
                                                media ─ Media
          ─ media ─ Media, sections ─ Section, customShows ─ CustomShow; CommentThread ─ Comment
```

- The values Doc, Sheet and Slide share are kition-office-core's stored types
  (`kition_office_core::stored`, the JSON `KitDrawing` describes them in), not types of this kit:
  a colour (`Color`: `{"theme": "accent1", "mods": [{"kind": "luminanceMultiply", "amount": 0.75}], "alpha": 0.5}`), a fill
  (`Fill`: `{"color": …}`, `{"gradient": …}`, `{"picture": …}`, `{"pattern": …}`, `{"none": true}`,
  `{"group": true}`, `{"background": true}`), a line (`Line`), effects (`Effects`), a geometry
  (`Geom`: `{"preset": "roundRect", "adjust": {"adj": 16667}}` or custom `paths`), a shape's theme
  references (`ShapeStyle`), a theme (`Theme`) and its colour map (`ColorMap`), a picture's crop,
  mode and corrections (`PictureFill`, `PictureAdjust`), the document properties (`DocProps`,
  the root's `properties` register, `KitCommon` CM-P1), a chart (`Chart`), an ink stroke
  (`InkStroke`) and the text of a shape, a table cell and the notes (`TextBody`, `Paragraph`, `Run`,
  `RunProps`, `ListStyle`, `Hyperlink`; `KitDrawing` 10.8). `crates/engine/model/src/style.rs` and
  `text.rs` re-export them; the PPTX reader and writer map their words to DrawingML's.
- A `TextBody` object's `props` register is the body's frame (`TextBody::frame`: `verticalAlign`,
  `insets` `{left, top, right, bottom}` in points, `wrap`, `autofit` `{kind: none|shrink|resize}` with a
  shrink's `fontScale` and `lineSpacingReduction`, `warp` `{preset, adjust}`, `direction`, `rotation`,
  `columns`, `columnSpacing`, `listStyle`…); a `Paragraph` object's `props` register is the
  paragraph without its runs (`Paragraph::without_runs`: `align`, `indentLeft`, `indentFirstLine`,
  `lineSpacing` (a number of lines, `{"points"}` or `{"atLeast"}`), `bullet`, `tabs`, `level`, `endMarks`…), and
  its `text` field holds the characters with each run property as the shared mark of its name
  (`RUN_MARKS`: `fontFamily`, `themeFont`, `fontSize`, `bold`, `underline` (one word), `color` for one colour or
  `fill` for another paint, `effects`, `link`…). Slide adds only structural marks: `inline` (a
  field, an equation or another run kept as one `U+FFFC`) and `anchor` (a paragraph split or
  merge); two neighbouring runs with the same properties are one run. A go-to-slide link names its slide by the slide's object
  id. Slide's own members of a shape's text sit beside the frame in its body's `props`:
  `autofitSaved` (the shrink result is a saved layout result) and `autofitInput` (the digest of the
  layout inputs it was laid out from); in memory they are the shape's (`Shape::autofit_saved`).
- A shape's `kind` register says what it is in `KitDrawing`'s words (`shape`, `textBox`,
  `picture`, `group`, `connector`, `table`, `chart`, `media`, `ink`, `opaque`); its other members
  are fields of the `Shape` object: `name`, `frame`, `geometry`, `fill`, `stroke`,
  `effects`, `style`, `placeholder`… (a chart's fill, outline and shadow are its chart area's, in
  its `Chart` object, and nowhere else) and the values its kind comes with (a picture's `picture`, a group's
  `child`, a connector's `start` and `end` as `{shape, site}`, a clip's `clip`, an object's `xml`,
  `preview`, `label`, `rels`; an ink layer's strokes in `inkStrokes`, one entry each).
- Bytes are never in the KDM state: a `Media` object's `blob` is an asset reference
  (`kition_kdm::asset::AssetRef`, `{"asset": "kition-asset:<sha256>", "mime": …, "name"?: …}`,
  `KitModel` M30); an external link is its own `props.link`.
- The kit's own values (tables, animations, transitions, show settings) follow `KitModel` M28 and
  M29: lower camel case members, no `null`, a tuple of different meanings written as an object (a
  cell's `borders` and `insets` by side, tag lists as `{name, value}`), lengths in points, angles
  in degrees, ratios as fractions; times stay in milliseconds (`duration`, declared `unit: ms`).

The JSON `inspect` answers and commands take for these values is the same form.

## Commands and frontends

Every user-visible action is a `CommandSpec` (id, label, ribbon/menu place, shortcut, params doc,
`enabled`, `run`) in `crates/engine/engine/src/cmd/*`. Both of this engine's frontends — the headless
`kition-slide` executable Kition's agent drives, and `kition-slide-kit`'s `KitDocument::execute` the
web editor's WASM build calls — dispatch through the same `Session::execute`, so they behave
identically. Programmatic calls never open dialogs. Pointer gestures go through `Session::pointer`,
keys through `Session::key`. Ids follow Kition's command naming standard: the namespace is the
object, not the ribbon tab (`slide.new`, `image.insert`, `format.bold`, `arrange.group`,
`theme.set`, `transition.set`, ...); the tab and group a command sits in are its ribbon or menu
place. The web editor is thin: its panels read engine state over the WebAssembly boundary and act
through commands; colours come from the host's theme tokens, and files go only through the host.
The engine always builds to WebAssembly (`cargo xtask wasm`).

## Live editing

Several people edit one slide file at once on a host's ordered log (Kit UI protocol `live-editing`,
data model rules L1 to L9). The editor announces `live-editing` once the engine is open against a
host that offers it; the engine's `startLive`, `exportLive`, `receiveLive`, `acceptLive` and
`touchedObjects` come from the SDK's document export and reach the KDM state through the kit's own
`exportChanges` and `importChanges` (`kdm_bridge::Session::import_live`,
`kdm_model::SlideSession::import_live`). Each screen is the agreed deck plus the person's pending
edits. On receive, each of the writer's rebased transactions is repaired in itself
(`stored::live_numbers`): a slide id or shape number that an agreed creation took is given the
next free one, with the slide's file id and its shapes' addresses, and the writer's view follows,
so every KDM state and every saved file names the slides alike. Enter inside a paragraph keeps the
first half's paragraph object and puts a split anchor where the second half began; Backspace
between two paragraphs keeps both objects, the second behind a merge anchor naming the first
(`crates/kdm/kdm-model/src/pieces.rs`). So text another person types at the end of a paragraph
being split follows its second half, and nothing typed into paragraphs being merged is lost. The person's selection follows by
object, the caret and selected text follow the other writer's typing, and a gesture and a
composition go on; when the shape being typed in is deleted, its editing ends and the editor says
so. Undo takes back only the person's own steps.

Before an edit, the editor takes a lease on what it changes (`web/src/leases.ts`), as the engine
plans it by running the edit on a planning copy (`collaborationScopes`, `bindings/wasm/src/live.rs`).
Scopes are a page-class host's JSON strings of durable object ids: a page and the objects on it
collide, objects collide by id.

| Edit | Lease | Held |
| --- | --- | --- |
| Move, resize, restyle, crop, rotate a shape | `{type: object, page: <slide>, id: <shape>}`, and `{type: object, page: tree:<group>, id: <shape>}` for each group around it | From the press to the release, or for the command |
| Edit a group | The group's object and `{type: page, page: tree:<group>}`: excludes its members, while two members exclude only each other's group when a move refits it | As above |
| Type, format text, set a shape's whole text, a table cell's text, the speaker notes | None: characters merge | |
| Add a shape, a picture, a table, ink | None: a new object | |
| Stacking order, group, ungroup, move between groups | `{type: object, page: <slide>, id: order:<container>}` and the shapes moved | For the command |
| Delete a shape | The shape (and its group page) and its container's order | For the command |
| Add, duplicate, move or delete slides | `{type: object, page: deck, id: order:slides}`; deleting also `{type: page, page: <slide>}` | For the command |
| A slide's background, transition, layout, animations, name or visibility | `{type: object, page: <slide>, id: <slide>#background}` (`#transition`, `#layout`, `#timing`, `#props`) | For the command |
| A master's or layout's own settings (theme, styles, background) | `{type: object, page: <master>, id: <master>#props}`; its shapes as a slide's | For the command |
| An existing comment thread, by any command that names it or a comment in it | `{type: object, page: <slide>, id: <thread>}` with comment permission, whether or not the caller may do it | For the command |
| Any of the edits that take a lease, on slides that have no KDM state yet | The whole document (`*`): their objects have no durable ids | For the command |
| Deck settings, sections | `{type: object, page: deck, id: deck#settings}` (`deck#sections`) | For the command |

A refused edit does nothing: the press still selects, a drag ends where it began, nothing is
written and the undo history stays; the host shows who holds it, in their colour. A drag holds its
leases from the press, and its release reconfirms each of them before it writes
(`kitLeases().reconfirm`, through the same queue as the grants but never answered from them): a
lease that expired while the connection was down and is held by someone else now, or a host that
cannot be reached, drops the drag as Escape does and says so. An edit whose leases cannot be planned
(the planning copy or the engine fails) is refused with a notice; it never runs unleased, and an
agent's step whose leases cannot be planned takes the whole document. A comment, a reply or an edit of
one that is refused so is answered with an error, by which the comments panel keeps the words. The
dispatch is `web/src/leaseDispatch.ts`, tested against a fake host (`leaseDispatch.test.mjs`). Other people's
selections, carets, selected text and held shapes, and on a version from the history what each
author changed, are drawn by the SDK's `CollaborationOverlay` from the engine's
`collaborationPlaces` (`web/src/Collaboration.tsx`), over the canvas and never into the slides,
an export, a print or a thumbnail.

### Media is the host's assets

The KDM state never holds bytes. A picture, sound, video, embedded font or package part kept verbatim
is a `Media { blob, props }` object whose `blob` is an asset reference
(`{"asset": "kition-asset:<sha256>", "mime": …, "name"?: …}`, kition-kdm's `AssetRef`, `KitModel`
M30), so a change carries references only and the SDK's blob bundles (`blobs`, `blobsSince`,
`addBlobs`) are always empty. The engine still needs the bytes to
draw, play and write a `.pptx`: the session keeps them by hash, and a KDM state opened in the same
process finds those another session there holds. The slides and the session share one copy of them
(`MediaBytes`), and each is hashed once: a presentation of several hundred MB is its media. The
editor (`web/src/assets.ts`) keeps every
asset the slides name in the host's store once (`assetsToKeep`, `assetBytes`, then `asset.put`;
media inserted from the ribbon is kept before it is inserted, and refused where the host keeps no
assets). The media of a `.pptx` goes there with the first change: until then nothing but the file
names it. The names are worked out ahead of that change, 32 MB at a time (`hashMedia`). The editor
hands the engine the bytes of those it shows and lacks (`wantedAssets`, `asset.get`,
then `addAsset`). A file brings the bytes of its own media, and a `.pptx` is saved with them in
`ppt/media/`.

### Comments

Comments are threads in the slides (owner decision S5, 2026-12-03): the shared `CommentThread`
and `Comment` objects of the KDM state (`crates/kdm/kdm-model/src/comments.rs`), in a `.kslide`'s
content and written to a `.pptx` as its comment parts (`crates/formats/pptx`). A `.pptx` holds one
form of comments for all its slides (decision D1, 2026-12-14): modern ones ([MS-PPTX]
`modernComment_*.xml`, `authors.xml`, the slide's `p188:commentRel`) when any comment was read
from a modern part or written in Kition in a deck that holds no legacy comment (`comment.add`
marks it so), or when any thread needs what the legacy form cannot say (a resolved or other
status, an anchor on a shape or on text); legacy ones (ISO/IEC 29500 §19.4 `comment*.xml`,
`commentAuthors.xml`, replies through `p15:threadingInfo`) otherwise, so a deck read with legacy
comments is written back with them. A person writes comments as themselves, the session's
identity (`Session::set_identity`, from the host's `document.comments`), whatever a command
names; an agent writes as itself, the agent of the person it works for, and is refused a `name`, an
`author` or a time (KitCommon CM-C5). The seven commands have the one form of every kit (CM-C2a): their
words, parameters and answers are `kition_kit::comments::commands`, and what they do is
`crates/engine/engine/src/cmd/review.rs`, on the view's comments. A comment's text is edited only by its
author, whatever the caller's role (decision D4, revised 2026-12-14; CM-C12): their own by principal
id, or for a person by display name when it was read from a file. An editor, and their agent, resolves,
moves and deletes any thread; a person who may only comment, and their agent, deletes and moves only
their own; only an editor deletes every thread (`all`, the editor's). The comments panel offers what the
SDK's one rule allows; Slide gives it no `canEdit` or `canDelete` of its own.

A thread outlives what it was on (CM-C4). When its shape is deleted it stays on its slide; when its
slide is deleted it stays with the deck (`SlideFile::orphans`). `comment.list` gives both with
`orphaned: true` and what they were on: the shape's or the slide's id, the slide's name, the words. The
KDM state holds this in the thread's `anchor` alone: `ids` names an object that is not there, `label` and
`quote` its words. A `.pptx` keeps comments on slides: a thread whose shape is gone is on its slide
there, and one whose slide is gone has no place in it. A `.pptx`
holds no user id of the host (KitCommon CM-C13): Kition's comments extension keeps no author
principal id, and a mention is written by its name, its name standing for the person when it is
read back; the document's comments part keeps the ids. The editor
shows them in the frame's comments panel and marks them on the
canvas and the thumbnails (`web/src/CommentMarkers.tsx`). The panel has a search field (a thread's
text, quote and authors), the filters Open, Resolved, All and Mine (threads the person wrote or that
mention them; All at first) and a sort (the slides' order or newest first). Typing "@" in a new
comment, a reply or an edit offers the people the host's `people.mention` finds; the comment keeps
each person and the "@Name" range as `mentions` (KDM `kdm.CommentMentions`; in a `.pptx` the text
says "@Name" and the people are in Kition's mentions extension), the panel marks them, and a host
that serves `people.notify` is told about the people each posted comment adds. It does not declare `comment-anchors`
(`web/src/main.tsx`), so a host that keeps comment threads of its own is never sent an anchor and
none of its threads are shown.

A person comments on what they selected (`web/tests/comments-by-hand.mjs` walks it with the mouse
and keyboard). New Comment is in the comments panel, on Cmd+Alt+M (Ctrl+Alt+M elsewhere), in every
context menu (the words, a table's cell, the objects, the empty slide) and on the floating bar over
selected words; a person who may only comment gets that bar with New Comment alone. Its place is
fixed when it is pressed: the editor asks `comment.anchor` (the selected words with their `range`
and `quote`, else the word a caret is in, else the selected shapes, else the point last pressed on
the slide, else the slide; words in a table's cell or the notes are quoted on their table or slide)
and `comment.add` takes that answer as it is, its object ids and `pt:<x>,<y>` included. While the
comment is written the words stay tinted and the field quotes them. A thread on words is marked by
those words tinted, exactly them, with a flag at their start that opens the thread beside it; the
rectangles come from the slide's own text layout (`commentTextPlaces` of the binding) and the tint
lets presses through to the text. A thread on a shape, at a point or on the slide has a pin. The
thread selected in the panel goes to its slide, selects its shape and words, and its mark is
stronger. Once all its words are gone a thread is on its shape; once its shape is deleted its pin is on
the slide at the shape's corner. A person who may only comment selects as anyone does,
and comments on what they selected with every entry an editor has: the editor gives them the
Select tool, a press selects a shape and a drag selects words. In the engine they change comment
threads and nothing else (`Session::edit` refuses any other change, and a drag that would move,
size or draw does nothing for them); the binding refuses their keys and typing. The SDK's engine
worker refuses every pointer call of a read-only document, so the editor sends a commenter's
pointer as the module's own `pointer` method (`web/src/commenterPointer.ts`), which the worker runs
under its read-only backstop.

### The person's view

With a host that keeps view states (capability `view-state`), the slide shown and the zoom
(`{ v: 1, slide, index, zoom }`, `web/src/slideView.ts`) are read once the slides open and put
back: the slide by its id (by its place when the state names no id), the zoom within the canvas's
limits. A remembered slide that is gone leaves the slide the file opens on. The view is written
when the slide changes, a second after the zoom rests, when the page goes away and after each save
(`web/src/viewState.ts`); never into the file, and for a read-only person too. The engine's own
`editorState` (selection, text being edited) is not a view state.

## Rendering and the show

The renderer draws a slide to an RGBA pixmap on the CPU. The web editor shows the slide being
edited in `@kition/base/editor`'s document canvas (`web/src/SlideCanvas.tsx`) and runs the slide show itself
in `web/src/SlideShow.tsx`. The show asks the engine what it goes through (`showPlan`) and what a
slide plays (`slidePlayback`: its transition, its animation steps and triggers); `web/src/slidePlayer.ts`
keeps the clock and draws the frames. An animation's frame is the slide drawn with each shape in its
state at that moment (`playback.rs`, `renderSlidePlayed`). A transition's frame is a list of
textured quads (`transition/`): the browser draws them with WebGL from pictures of the two slides,
and the engine composes the same quads on the CPU for the MP4 and where there is no WebGL. The engine
holds no runtime show or playback state. PDF export renders each slide at print
resolution and overlays an invisible real-text layer with embedded font subsets.

MP4 export builds a temporary timeline from slide timings, main animation steps and embedded
clips. The renderer places each video frame at its shape in the stack. The playback mixer
renders stereo audio at 48 kHz against the same frame boundaries. The SDK's
`kition-media-assembly` encodes H.264 and optional AAC into one MP4 as frames arrive.
The editor and the export tool call `file.export` with the same options.

The movie draws every transition and animation as the show does. A slide with an advance time stays
as long in both: its transition, then that time or its own main steps if they take longer. Both
spread those steps over the time: what the steps leave of it is parted evenly, before each step on a
click and after the last (`Playback::gap_ms`); what starts before any click starts at once. In the
show a step played by a click starts then, and those after it keep that gap. A slide without a time
plays its main steps one after another in the movie. An animation repeated until the next click goes
on until the next step, or the slide's end. Object-click triggers require input and do not run in the
movie.

## File I/O

- **PPTX** (`crates/formats/pptx`): a reader that reads the whole presentation or refuses the file
  (`damaged:` names the part that is missing or cannot be read, `too-large:` the size, depth or
  count that is over; an editor saves what it read over the file, so nothing is left out in
  silence), writer whose packages open without a repair prompt. Unknown
  elements round-trip through `Opaque` and `raw_ext` fields. An object in a form the kit does not
  read (`mc:AlternateContent`: a funnel chart, a 3D model, a zoom) is one `Opaque` shape: every
  form of it is kept with its parts, its picture is what shows, and moving it moves them all. A
  notes page is kept as the file has it (`Slide::notes_page`, `notes_page.rs`), the slide's notes
  written in it. A slide's or layout's own colour mapping is used where its colours are resolved
  (`resolve::Ctx`) and written back. Parts it does not model that the
  package or the presentation names (custom XML, a revision log, a macro project, an add-in's
  part) are kept (`SlideFile::kept_parts`, `kept_parts.rs`) and written back byte for byte under
  their own names with their own relationships, and a smart graphic's diagram parts likewise while
  its group is unedited. A thumbnail and digital signatures are not kept.
- **Saved over its file**: a `.pptx` opened is kept in memory (`opened.rs`), and a save writes what
  nobody changed as that file has it (kition-base `kition_office_core::original`). The kit writes the
  package twice, for the presentation as the file was read and as it is, and takes every part that is
  the same in both from the file, with its relationships and what only those lead to: a slide no one
  touched is the file's very bytes, with what the reader does not know. With nothing changed the
  saved file is the file, its thumbnail and signatures too; where only the title or another property
  changed, that value is. This holds because a part keeps its name and its relationships their ids
  (`Names`, read with the presentation): a slide is the same part when one before it goes, and a new
  one takes a name the file does not use. The file is the one saved last once the host says it was
  written (`mark_saved`), and the one read last when it is read again. It is no part of the document
  or its KDM state. A slide, layout, master or notes page that did change is merged from the three
  (kition-base `kition_office_core::merge`, with what the elements are in `grammar.rs`): only what
  differs between the two writings is the kit's, and the rest of the part, with what the reader does
  not know, is the file's. Where the merged part would not read as the kit's writing does, that
  writing stands.
  A `.pptx` carries no Kition identity (document-data A1): no document id is written, and the part
  an older build wrote (`<kition xmlns="urn:kition:slide:1"><docId>`,
  `crates/formats/pptx/src/doc_id.rs`) is not read and is dropped on save; `file.identity` answers
  none for it.
- **Native** (`.kslide`, owner decision S2 of 2026-12-03): Kition's shared container
  (`KitModel` M25 to M27, read and written by kition-base's `kition-container`; `crates/formats/kslide`
  holds the format's parameters): a ZIP of `mimetype` (stored,
  first), `meta.json` (`format`, `formatVersion`, `kit`, `kdm`, `schemaVersion`, `docId`) and
  `content.json`, the slides' KDM content (the KDM state's state, no history), every entry at the
  fixed 1980 date. Media is an asset reference, never bytes (the host keeps them; above).
  `crates/kdm/kdm-model/src/kslide.rs` opens a file as its KDM state (the same document id and object
  ids) and writes a KDM state's content, so an unchanged document saves to the same bytes; entries
  this build does not know are written back as they were, and media bytes a file packs beside its
  content (`assets/<sha256>`, an AutoRecover entry) are read. A view of the presentation (a PPTX's
  view properties) is not in the file. The earlier layout (`slide.json` and `media/`) is not read,
  and a newer format or schema is refused (`too-new`). `file.identity` answers a `.kslide`'s
  `docId`, and `file.fork` writes its content under a new one.
- **New slides** are a `.pptx` (`kit.json`'s first `creates` entry, owner 2026-12-04), edited,
  autosaved and saved as a `.pptx`, which carries no document id; a `.kslide` is for an explicit choice
  (its own `creates` entry, Save as Kition Presentation) and for Kition One. Opening a `.pptx` asks
  nothing about converting it. With a `.pptx` open, the File menu has a row of the kit's own
  (`web/src/copyRows.ts`): Save as Kition Presentation writes a `.kslide` beside it and asks the host
  to open it in the same tab (`host/open`). A `.pptx` of a `.kslide` is an export: `file.export`
  writes it (media in `ppt/media/`, comments as PowerPoint comments) for `slide_export` and for the
  export dialog, which is the editor's one way to export. The answer's `note` names what a `.pptx`
  does not hold of the presentation (`NotInPowerPoint` in `cmd/file.rs`); the editor tells it to the
  person in their language (`web/src/exportNote.ts`). The slides open stay as they are, and a copy is
  never the file the next save goes over (`Opened::copy`).
- Formats and their gaps: [file-format-parity.md](parity/file-format-parity.md).

## Never crash

People trust Kition Slide with their talks, and a crash loses their work, so a crash is fixed
before feature work.

- No `unwrap()`, `expect()`, `panic!`, `unreachable!`, `todo!` or `unimplemented!` outside tests,
  and no `unsafe` (`unsafe_code = "forbid"`). 21 crate roots carry
  `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]`;
  `kition-slide-pdf`, the test tool `visual`, the headless executable `kition-slide` and `xtask`
  do not. Tests may unwrap (`.clippy.toml`).
- Errors are `Result<T, E>` and `?`. Numbers that come from input (files, commands, protocol
  parameters) are hostile: `get()` instead of `[i]`, checked arithmetic, no NaN casts, capped
  allocations, bounded recursion.
- `Session::execute` runs every command inside a panic guard (`crates/engine/engine/src/guard.rs`)
  that keeps the slides as they were, in the headless kit. The web build does not unwind, so a
  panic there ends the page's engine. It is a safety net, not a licence.
- Every crash fix lands with a regression test.

## Shared with the other Office kits

Doc, Sheet and Slide share their drawing objects (shapes and text boxes) through kition-base's
`kition-office-core` crate, which each of them depends on from kition-base's git repository, pinned
by revision in `Cargo.toml`: the preset shape outlines, the `KitDrawing 1.0` commands
(`drawing.*`) and the gestures, with kit-editor's drawing controls in the ribbon. A kit depends on
them and never copies them. Whatever else all three kits hold (equations, smart graphics, charts,
ink, and later the PDF and picture export) belongs in `kition-office-core` too: it moves there
rather than staying a copy in one kit.

## Quality gates

`cargo xtask ci`: rustfmt check, clippy `-D warnings`, tests, layering, asset attribution
(`cargo xtask assets`), wasm32 check. It runs in the kit's CI run on GitHub: the CI workflow
(`.github/workflows/ci.yml`) calls Kition's reusable `kit-ci.yml`, which also runs clippy,
`cargo test --workspace` and every `test:*` script of `web/`. The repository's other workflow is
the Package workflow (`.github/workflows/package.yml`), which builds the kit's npm packages
([development.md](development.md), Publish) on GitHub and publishes them with Kition's reusable
`kit-package.yml`; only a maintainer starts it.
