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
| L0 | `geom`, `color`, `kslide`; standalone `bitstream`, `matroska`, `ogg`, `opus` | EMU/pt units, transforms, ~150 preset shape generators re-derived from ECMA-376, adjust handles, hit testing; RGB/HSL and DrawingML colour transforms; the `.kslide` container (bytes only); MKV/WebM and Ogg demuxers, the Opus decoder |
| L1 | `model`, `fonts`; `h264`, `hevc`, `vp9`, `av1`, `isobmff` | Presentation, masters, layouts, slides, shapes, text, themes, tables, charts, transitions, animations, placeholder inheritance (`resolve`); font database (kition-fonts + system) with metric-compatible substitutes for Office fonts (Carlito for Calibri, Caladea for Cambria, Liberation for Arial/Times); video decoders and the MP4/MOV demuxer |
| L2 | `text`, `format`, `media` | Shaping (HarfRust), UAX #9 bidi, UAX #14 line breaking, autofit, caret hit testing; outline text; media probing, decoding, mixer and clock |
| L3 | `render`, `pptx` | `vello_cpu` raster of slides, masters and layouts (fills, outlines, effects, pictures, tables, charts); PPTX import/export from ECMA-376 |
| L4 | `pdf`, `kdm-model` | PDF export through krilla; the `kit.slide` KDM bridge (Kition's own: the slide file as a kition-sdk replica) |
| L5 | `engine` | Sessions, documents, selection, undo history on shared slide snapshots, the command registry (in `cmd/*`), pointer tools, keys, AutoRecover, the panic guard (`guard.rs`) |
| L6 | `kition-slide-kit` (TABLE key `kit`) | Kition's in-page editor engine (Apache-2.0): the slides as a `KitDocument`, the pointer tools as `KitTools`. The kit's web editor sits above it, outside this Cargo workspace (`web/`) |
| test tooling | `visual` | Renders slides clean and compares them with reference images (SSIM and pixel metrics); its `reference` test runs only with `KITION_SLIDE_REFERENCE_ROOT` set |
| apps | `kition-slide` (the headless kit executable for Kition's agent), `xtask` | Exempt from layering |

The media codecs and containers are pure Rust, about 60k lines, written from their public specifications
and copied from Kition Film.

## Data model

A `Presentation` holds a theme set, slide masters with their layouts, slides, sections, custom
shows, comments, media and document properties. Shapes are a tree (`ShapeKind`: preset or custom
geometry, picture, table, chart, group, connector, ink, media, smart-graphic-as-group, and `Opaque` for
anything read from PPTX that Kition Slide doesn't model: its XML is kept and written back). Text
bodies hold paragraphs of runs with DrawingML properties; formatting resolves slide → layout →
master → theme at render time. Transitions live on slides; animations are the flat ordered list the
Animation Pane shows, rebuilt into the PPTX timing tree on save.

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
`touchedObjects` come from the SDK's document export and reach the replica through the kit's own
`exportChanges` and `importChanges` (`kdm_bridge::Session::import_live`,
`kdm_model::SlideSession::import_live`). Each screen is the agreed deck plus the person's pending
edits. On receive, each of the writer's rebased transactions is repaired in itself
(`stored::live_numbers`): a slide id or shape number that an agreed creation took is given the
next free one, with the slide's file id and its shapes' addresses, and the writer's view follows,
so every replica and every saved file names the slides alike. Enter inside a paragraph keeps the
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
| An existing comment thread | `{type: object, page: <slide>, id: <thread>}` with comment permission | For the command |
| Deck settings, sections | `{type: object, page: deck, id: deck#settings}` (`deck#sections`) | For the command |

A refused edit does nothing: the press still selects, a drag ends where it began, nothing is
written and the undo history stays; the host shows who holds it, in their colour. A drag holds its
leases from the press, and its release reconfirms each of them before it writes
(`kitLeases().reconfirm`, through the same queue as the grants but never answered from them): a
lease that expired while the connection was down and is held by someone else now, or a host that
cannot be reached, drops the drag as Escape does and says so. An edit whose leases cannot be planned
(the planning copy or the engine fails) is refused with a notice; it never runs unleased. The
dispatch is `web/src/leaseDispatch.ts`, tested against a fake host (`leaseDispatch.test.mjs`). Other people's
selections, carets, selected text and held shapes, and on a version from the history what each
author changed, are drawn by the SDK's `CollaborationOverlay` from the engine's
`collaborationPlaces` (`web/src/Collaboration.tsx`), over the canvas and never into the slides,
an export, a print or a thumbnail.

### Media is the host's assets

The replica never holds bytes. A picture, sound, video, embedded font or package part kept verbatim
is a `Media { blob, props }` object whose `blob` is `kition-asset:<sha256>` (the kit asset standard,
`crates/kdm/kdm-model/src/asset.rs`), so a change carries references only and the SDK's blob
bundles (`blobs`, `blobsSince`, `addBlobs`) are always empty. The engine still needs the bytes to
draw, play and write a `.pptx`: the session keeps them by hash, and a replica opened in the same
process finds those another session there holds. The editor (`web/src/assets.ts`) keeps every
asset the slides name in the host's store once (`assets`, `assetBytes`, then `asset.put`; media
inserted from the ribbon is kept before it is inserted, and refused where the host keeps no
assets), and hands the engine the bytes of those it shows and lacks (`wantedAssets`, `asset.get`,
then `addAsset`). A file brings the bytes of its own media, and a `.pptx` is saved with them in
`ppt/media/`.

### Comments

Comments are threads in the slides (owner decision S5, 2026-12-03): the shared `CommentThread`
and `Comment` objects of the replica (`crates/kdm/kdm-model/src/comments.rs`), in a `.kslide`'s
content and written to a `.pptx` as PowerPoint comments (modern threaded ones when a thread has
replies or a status). The editor shows them in the frame's comments panel and marks them on the
canvas and the thumbnails (`web/src/CommentMarkers.tsx`). It does not declare `comment-anchors`
(`web/src/main.tsx`), so a host that keeps comment threads of its own is never sent an anchor and
none of its threads are shown; `comment.anchor` and `comment.place` stay for agents.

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
edited in `@kition/sdk/editor`'s document canvas (`web/src/SlideCanvas.tsx`) and runs the slide show itself
in `web/src/SlideShow.tsx`, drawing `kition-slide-kit`'s `renderSlide` images into canvases; the
show plays no transitions or animations yet (`pnpm --dir web test:flow` covers starting and ending
it). The engine holds no runtime show or transition-playback state. PDF export renders each slide at print
resolution and overlays an invisible real-text layer with embedded font subsets.

## File I/O

- **PPTX** (`crates/formats/pptx`): lenient reader (malformed parts logged and ignored, sizes and
  depths bounded, zip bombs capped), writer whose packages open without a repair prompt. Unknown
  elements round-trip through `Opaque` and `raw_ext` fields; parts it does not model that the
  package or the presentation names (custom XML, a revision log, a macro project, an add-in's
  part) are kept (`SlideFile::kept_parts`, `kept_parts.rs`) and written back byte for byte under
  their own names with their own relationships, and a smart graphic's diagram parts likewise while
  its group is unedited. A thumbnail and digital signatures are not kept.
  A `.pptx` carries the document's id in Kition's own custom XML part (`customXml/item<N>.xml`,
  `<kition xmlns="urn:kition:slide:1"><docId>`, `crates/formats/pptx/src/doc_id.rs`): read on open
  (`SlideFile::doc_id`, the id of the replica made for it) and written on save; `file.identity`
  answers it (`FileIdentity::Embedded`).
- **Native** (`.kslide`, owner decision S2 of 2026-12-03): Kition's shared container
  (`crates/formats/kslide`, the same layout as `.kboard` and `.kdoc`): a ZIP of `mimetype` (stored,
  first), `meta.json` (`format`, `formatVersion`, `kit`, `kdm`, `schemaVersion`, `docId`) and
  `content.json`, the slides' KDM content (the replica's state, no history), every entry at the
  fixed 1980 date. Media is a `kition-asset:` reference, never bytes (the host keeps them; above).
  `crates/kdm/kdm-model/src/kslide.rs` opens a file as its replica (the same document id and object
  ids) and writes a replica's content, so an unchanged document saves to the same bytes; entries
  this build does not know are written back as they were, and media bytes a file packs beside its
  content (`assets/<sha256>`, an AutoRecover entry) are read. A view of the presentation (a PPTX's
  view properties) is not in the file. The earlier layout (`slide.json` and `media/`) is not read,
  and a newer format or schema is refused (`too-new`). `file.identity` answers a `.kslide`'s
  `docId`, and `file.fork` writes its content under a new one.
- **New slides** are a `.pptx` (`kit.json`'s first `creates` entry, owner 2026-12-04), edited,
  autosaved and saved as a `.pptx` carrying the document id; a `.kslide` is for an explicit choice
  (its own `creates` entry, Save as Kition Presentation) and for Kition One. Opening a `.pptx` asks
  nothing about converting it. The File menu has the other format as rows of
  the kit's own (`web/src/copyRows.ts`): with a `.pptx` open, Save as Kition Presentation writes a
  `.kslide` beside it and asks the host to open it in the same tab (`host/open`); with a `.kslide`
  open, Export › PowerPoint Presentation writes a `.pptx` (media in `ppt/media/`, comments as
  PowerPoint comments, the document id in Kition's part). The slides open stay as they are.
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
  that keeps the slides as they were. It is a safety net, not a licence.
- Every crash fix lands with a regression test.

## Shared with the other Office kits

Doc, Sheet and Slide share their drawing objects (shapes and text boxes) through kition-sdk's
`kition-office-core` crate, which each of them depends on from kition-sdk's git repository, pinned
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
