# The slide file format

What a Kition Slide file holds. The sections outside the generated part are written by hand; see
kition-base's `docs/platform/kit-format-page.md` for what each holds, and
`docs/platform/data-architecture.md` for the layers they build on.

## The file and its entries

Kition Slide edits two kinds of file:

- **`.kslide`**, Kition's own presentation file, media type `application/vnd.kition.slide+zip`.
  It is the Kition document file of `KitModel` M25 to M27, read and written by kition-base's
  `kition-container` (`crates/formats/kslide` holds this format's parameters). A ZIP whose
  entries are, in this order:

  | Entry | Compression | Content |
  | --- | --- | --- |
  | `mimetype` | stored, first, no extra field | `application/vnd.kition.slide+zip` |
  | `meta.json` | DEFLATE | `format` (`kition.slide`), `formatVersion` (1), `kit` (`kit.slide`), `kdm` (1), `schemaVersion` (the document's minimum schema version), `docId` |
  | `content.json` | DEFLATE, level 6 | the slides' content in the KDM content encoding: the objects below, their state and nothing else |

  Every entry carries the ZIP's fixed date, so the same content is the same bytes. The file holds
  no history, no view of the presentation (the slide shown, the zoom) and no media bytes: a
  picture, sound, video, embedded font or kept package part is an asset reference
  (`{"asset": "kition-asset:<sha256>", "mime": …}`, `KitModel` M30) in a `Media` object's `blob`,
  and the host keeps the bytes. A **package**, a copy that carries its own assets (an
  AutoRecover copy, or one a host packs to send), adds an entry `assets/<sha256>` for each asset,
  holding its bytes; the reader takes an entry whose bytes are not its name's hash as no asset.
  Any other entry with a safe name is kept byte for byte and written back after these.

  A reader refuses a file, opening nothing, with one of three codes: `not-a-slide` (no stored
  `mimetype` first entry naming the slides' media type, or a `meta.json` that names another
  format), `too-new` (a newer `formatVersion`, or a minimum schema version newer than the kit's)
  and `damaged` (a missing entry, a `content.json` with a `version`, which is a host's snapshot,
  an unsafe or repeated entry name, encryption, ZIP64, a size or count over the limits, a
  `meta.json` whose `docId` is not the content's).
- **`.pptx`**, the Office Open XML presentation, is the other editable file and what new slides
  are made as. It carries no Kition identity and no user id of the host (document-data A1, KitCommon
  CM-C13). What it keeps is under "Round trip".

## The kit's own value types

The values that are not shared types, with an example of each. Every member is lower camel case
and every word value lower camel case (`KitModel` M28); a member that is not set is left out.

A slide's **transition** (`Slide.transition`):

```json
{ "kind": "push", "option": "left", "duration": 750, "advanceOnClick": false, "advanceAfter": 5000 }
```

An **animation** (`Animation.props`), one entry of the slide's animation list in play order; the
shape it animates and the shape a click on which starts it are named by their object ids:

```json
{ "shape": "<object id>", "category": "entrance", "effect": "fade", "option": "", "start": "onClick",
  "duration": 500, "delay": 0, "repeat": 1, "rewind": false, "textBuild": "asOne",
  "smoothStart": 0, "smoothEnd": 0, "bounceEnd": 0, "autoReverse": false }
```

An animation that plays until the next click has `"repeat": "untilNextClick"`; a motion path is
SVG path syntax (`"path": "M 0 0 L 0.25 0"`). The file's preset numbers of an effect are the
`.pptx` codec's, not stored.

A **background** (`Slide.background`, a layout's or master's `props.background`): a fill, or one of
the theme's background styles drawn in a colour:

```json
{ "kind": "fill", "fill": { "color": { "theme": "background2" } } }
{ "kind": "themeStyle", "index": 1, "color": { "theme": "background1" } }
```

A **shape** is an object of its own: its `kind` (`shape`, `textBox`, `picture`, `group`,
`connector`, `table`, `chart`, `media`, `ink`, `opaque`), `name` and `frame` are fields, its `text`
is a `TextBody` object, a group's members a list, a table a `Table` object and a chart a `Chart`
object; every other member (`geometry`, `fill`, `stroke`, `effects`, …) is a field of its own,
written only where it changed, so two people changing different members of one shape both keep
their change. The names are the ones `drawing.describe` reads and the commands take. A
slide's shape's `id` is its persistent id (its tool id `shape:<id>`); a layout's or master's
shape has no tool id and keeps its persistent id in `identity`. A text box is the `kind`
`textBox`. A placeholder's `placeholder`, a connector's ends and a clip:

```json
"placeholder": { "kind": "body", "index": 1, "vertical": false, "hasCustomPrompt": false }
"start": { "shape": "<object id>", "site": 1 }
"clip":  { "media": "<Media object id>", "video": true, "trimStart": 0, "trimEnd": 0, "fadeIn": 0,
           "fadeOut": 0, "volume": 1, "autoplay": false, "loop": false, "rewind": false,
           "playAcrossSlides": false, "hideWhileNotPlaying": false, "fullScreen": false,
           "duration": 0, "pixelWidth": 0, "pixelHeight": 0 }
```

An ink layer's strokes are entries of its `inkStrokes` map, keyed `<digest>:<n>`, each
`{ "n": <order>, "stroke": <office.InkStroke> }`, so strokes two people draw on one slide both stay.

A **table cell** (an entry of `Table.cells`, keyed `<row object id>:<column object id>`); its text
is the `TextBody` its `text` names, and a border or margin left out is the table style's. A merge
is held by its first cell alone, `columnSpan` and `rowSpan` (left out: 1); the cells it covers hold
nothing of it:

```json
{ "text": "<TextBody object id>", "fill": { "color": { "theme": "accent5" } },
  "borders": { "bottom": { "color": { "rgb": "#000000" }, "width": 1 } },
  "insets": { "left": 7.2, "right": 7.2, "top": 3.6, "bottom": 3.6 },
  "columnSpan": 2, "textDirection": "vertical" }
```

**Sections and custom shows** (`Section.slides`, `CustomShow.slides`): one entry per member slide,
keyed by the slide's object id (`<id>#2` for a custom show's second listing of one slide), holding
its place; members read in order of place, then key.

**Text.** A `Paragraph`'s `props` is the shared paragraph (`office.Paragraph`) without its runs;
its `text` field holds the runs, each run property a mark of the shared run marks (`fontSize`,
`bold`, `color`, `link`, …). The kit adds two marks: `inline` on a U+FFFC that stands for a run
that is not plain text (a field, an equation, a break that has text, an empty run), holding that
run without its properties; and `anchor`, `{ "splitTo": "<paragraph>" }` (with
`"merge": true` for a merge) on a U+FFFC that a paragraph split or merge leaves, so text typed by
someone else meanwhile stays next to the text it was typed beside. A line break without text of its
own is one U+000B. Two neighbouring runs with the same properties are one run.

The slide file's embedded fonts and kept package parts are lists (`SlideFile.embeddedFonts`,
`SlideFile.kept.parts`, described under "Definitions" and the object types below):

```json
"embeddedFonts": [{ "name": "Test Sans", "media": "<Media object id>" }]
"kept": { "parts": [{ "name": "customXml/item1.xml", "contentType": "application/xml", "media": "<Media object id>",
                      "from": "package", "relationshipType": "…", "rels": "<the part's relationships part>" }] }
```

A reply placed on the slide (`Comment.anchor`) holds its own `point`, `{ "x": 120, "y": 80 }`;
a thread's place is its `CommentThread.anchor`.

A reference to a media item, a shape or a slide inside a value is the object id it names; one that
named no object when it was written (a file's dangling reference) is kept as the number it was.

## Units

The `KitModel` M29 units: a length, a position and a size are in points (a slide is 960 × 540
points unless the file says otherwise), an angle in degrees clockwise, a ratio (an opacity, a
volume, a crop, a scale) a fraction with 1 for 100%, and a duration or a time in whole
milliseconds (a transition's and an animation's `duration`, `delay` and `advanceAfter`, a clip's
trims and fades). The kit's own other units:

- a video's `pixelWidth` and `pixelHeight` (`clip`) are pixels, as probed; 0 when not known;
- a motion path (`Animation.props.path`) is in fractions of the slide's width and height;
- an animation's `amount` is in the effect's own unit: degrees for a spin, a scale for a grow or
  shrink, a fraction for a transparency;
- a slide's `id` is its number, written as a string (its tool id is `slide:<id>`); a shape's
  `address` is its slide's number and its own number there, kept so every KDM state numbers a shape
  alike;
- a preset shape's `adjust` values are the geometry's guide values, as the shared `office.Geometry`
  says.

## Kept members

Members the kit keeps from a `.pptx` and writes back unchanged; an editor or an agent never reads
or writes them, and the object model refuses writes to the read-only ones:

| Where | What |
| --- | --- |
| `rawExt` of the slide file, a master, a slide (fields), and of a layout and a shape (`props.rawExt`, `rawExt`) | the element's extension XML, after a slide's or a layout's own colour mapping (`a:overrideClrMapping`) when it has one: its colours are drawn by it |
| `SlideFile.props.presProps`, `SlideFile.props.customProps` | the presentation properties other than the show settings, and the custom document properties part |
| `SlideFile.embeddedFontList`, `SlideFile.embeddedFontRels` | the embedded font list and its font parts |
| `SlideFile.kept.parts` | package parts Kition does not model (custom XML, a macro project, an add-in's part), and those a kept notes page names (a picture on it) |
| `SlideFile.notesMaster`, `SlideFile.handoutMaster` | the notes and handout masters, whole |
| `tags` (slide file, master, layout, slide, shape) | customer data tag lists |
| `SlideFile.props.fontFaces` | the face attributes each typeface was named with |
| a master's and a layout's `hf` | their header and footer switches |
| `Slide.props.notesPage` | the notes page without its notes, which are the slide's `notes`: they are written in it |
| `Slide.props.fileId` | the slide's id in the file, when a shape of the file had that number too |
| `Slide.props.timing` | the timing tree as read, written back while the animations are unchanged; once some are, the others keep their parts of it |
| `Slide.transition.raw` | what the transition says that Kition does not model: an effect, more spokes, a sound that loops |
| a shape's `diagram`, `prompts` | a smart graphic's diagram parts, written back while its group's shapes are unchanged, and its prompt texts |
| a shape's `fallback` | what a text box with an equation gives readers without equations (a picture of it), written back while the shape is unchanged |
| a shape's `xml`, `rels`, `preview` | an object Kition does not model (`kind` `opaque`, read-only; a newer chart, a 3D model, a zoom: all the forms the file gives it) and the parts it names |
| `Comment.props.kept` | what a comment's part held beyond the comment |
| shared types' kept members | a chart's `kept` part, a text body's `rawScene3d` and `rawText3d`, a picture's `ext`, a custom geometry's `source` |

## What can be linked to

A link's `view` (`KitLinks`) names a slide by its number counted from 1 (`slide`) or by its id
(`slideId`, the `Slide.id` its tool id `slide:<id>` is made of), as the kit's tools name
slides. A shape is named by its tool id, `shape:<id>`.

## Round trip

**`.pptx`.** Read into the model: slide size, masters, layouts and slides, themes and colour maps,
placeholders, shapes with their geometry, fills, lines, effects and styles, text with its
paragraph and run properties and list styles, tables, charts (with their data and formatting),
pictures and their crops and corrections, audio and video, ink, groups, connectors, hyperlinks,
transitions, animations, notes, comments (both comment parts), sections, custom shows, header and
footer settings, show settings, document properties and embedded fonts. Kept and written back
unchanged: everything in "Kept members". Not kept: a thumbnail, digital signatures, and the view
properties (the last view and zoom), which stay with the person who opened the file. A chart
member the chart description does not name is kept and shown, but an edited chart is written from
the description.

**`.kslide`.** Everything above, as the content the generated part describes; a `.kslide` saved
unchanged is the same bytes.

<!-- kition-format:begin (generated by kition-base tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.slide`, schema version 1). The root type is `SlideFile`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `SlideFile`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `customShows` | list | `CustomShow` |  |
| `defaultTextStyle` | json | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) | optional |
| `embeddedFontList` | string |  | optional, read-only |
| `embeddedFontRels` | json | array of [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel) | optional, read-only, The font parts the kept embedded font list (`embeddedFontList`) names, by relationship id. |
| `embeddedFonts` | json | array of object: `name`, `media` | optional, The fonts embedded in the file, in order; left out: none. |
| `handoutMaster` | json | [`WholeMaster`](#wholemaster) | optional, The handout master, written whole. |
| `headerFooter` | json | members `date`, `slideNumber`, `footer`, `header`, `footerText`, `dateText`, `dateFormat`, `hideOnTitle` | optional |
| `kept` | json | members `parts` | optional, read-only, What a file holds that Kition does not model, kept as read. |
| `masters` | list | `Master` |  |
| `media` | list | `Media` |  |
| `notesMaster` | json | [`WholeMaster`](#wholemaster) | optional, The notes master, written whole. |
| `properties` | json | [`office.DocProps`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officedocprops) | optional |
| `props` | json | members `slideSize`, `notesSize`, `firstSlideNumber`, `tags`, `fontFaces`, `presProps`, `customProps` | optional |
| `rawExt` | string |  | optional, read-only |
| `sections` | list | `Section` |  |
| `show` | json | members `kind`, `loop`, `withoutNarration`, `withoutAnimation`, `useTimings`, `range`, `customShow`, `penColor` and 2 more | optional |
| `slides` | list | `Slide` |  |

`SlideFile.embeddedFonts[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required | The font family. |
| `media` | [`ObjectRef`](#objectref) |  | required | The `Media` object of the font's data, by its object id. |

`SlideFile.headerFooter` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `date` | boolean |  | required | Slides show the date. |
| `slideNumber` | boolean |  | required | Slides show their number. |
| `footer` | boolean |  | required | Slides show the footer. |
| `header` | boolean |  | required | Notes and handouts show the header. |
| `footerText` | string |  | required |  |
| `dateText` | string |  | required | A fixed date; empty: the date is updated. |
| `dateFormat` | string |  | required | The Unicode date pattern of an updated date (`MMMM d, yyyy`); empty: the short date. |
| `hideOnTitle` | boolean |  | required | Not shown on title slides. |

`SlideFile.kept` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `parts` | array of [`KeptPart`](#keptpart) |  | required | The package parts Kition does not model. |

`SlideFile.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `slideSize` | object: `width`, `height` |  | required | The slide size. |
| `notesSize` | object: `width`, `height` |  | required | The notes page size. |
| `firstSlideNumber` | integer (≥ 0, ≤ 4294967295, multiple of 1) |  | required | The number of the first slide. |
| `tags` | [`Tags`](#tags) |  |  |  |
| `fontFaces` | array of object: `slot`, `fontFamily`, `panose`, `charset`, `pitchFamily` |  |  | The face attributes (PANOSE number, character set, pitch and family) the file gave each typeface it names, so a saved file names the same faces. |
| `presProps` | string |  |  | The presentation properties other than the show settings (`p:presentationPr`) as read from a .pptx, written back unchanged. |
| `customProps` | string |  |  | The custom document properties part (`docProps/custom.xml`) as read from a .pptx, written back unchanged. |

`SlideFile.props.slideSize` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | points | required |  |
| `height` | number | points | required |  |

`SlideFile.props.notesSize` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `width` | number | points | required |  |
| `height` | number | points | required |  |

`SlideFile.props.fontFaces[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `slot` | string |  | required | Where the file named the font: `latin`, `eastAsian`, `complexScript`, `symbol` or `bullet`. |
| `fontFamily` | string |  | required |  |
| `panose` | string |  |  |  |
| `charset` | string |  |  |  |
| `pitchFamily` | string |  |  |  |

`SlideFile.show` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `speaker`, `browsed`, `kiosk` |  | required | How the show is presented. |
| `loop` | boolean |  | required | The show starts again after its last slide until it is ended. |
| `withoutNarration` | boolean |  | required |  |
| `withoutAnimation` | boolean |  | required |  |
| `useTimings` | boolean |  | required | Slides advance on their saved timings. |
| `range` | object: `first`, `last` |  |  | The slides shown; left out: all. |
| `customShow` | string |  |  | The custom show shown, by name. |
| `penColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `laserColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  | required |  |
| `showMediaControls` | boolean |  | required |  |

`SlideFile.show.range` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `first` | integer (≥ 1, ≤ 4294967295, multiple of 1) |  | required | The first slide shown, numbered from 1. |
| `last` | integer (≥ 1, ≤ 4294967295, multiple of 1) |  | required | The last slide shown, numbered from 1. |

### `Animation`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `props` | json | members `shape`, `category`, `effect`, `option`, `start`, `duration`, `delay`, `repeat` and 15 more | optional |

`Animation.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `shape` | string |  | required | The animated shape, by its object id. |
| `category` | one of `entrance`, `emphasis`, `exit`, `path`, `media` |  | required |  |
| `effect` | one of `appear`, `fade`, `fly`, `float`, `split`, `wipe`, `shape`, `wheel`, `randomBars`, `grow`, `zoom`, `swivel` and 66 more |  | required | The effect (`animation.list`). |
| `option` | string |  | required | The effect's option, a word from the effect's list (`animation.list`), such as a direction (`left`, `bottomRight`). |
| `start` | one of `onClick`, `withPrevious`, `afterPrevious` |  | required |  |
| `duration` | integer (≥ 0, ≤ 4294967295, multiple of 1) | milliseconds | required |  |
| `delay` | integer (≥ 0, ≤ 4294967295, multiple of 1) | milliseconds | required |  |
| `repeat` | integer (≥ 0, ≤ 4294967294, multiple of 1), or one of `untilNextClick` |  | required | How many times it plays (0 or 1: once), or `untilNextClick`. |
| `rewind` | boolean |  | required |  |
| `textBuild` | one of `asOne`, `byParagraph`, `byWord`, `byLetter` |  | required |  |
| `paragraph` | integer |  |  | The paragraph animated, by index. |
| `path` | string |  |  | A motion path in SVG path syntax, in fractions of the slide (`M 0 0 L 0.25 0`). |
| `trigger` | string |  |  | The shape a click on which starts it, by its object id. |
| `amount` | number |  |  | An emphasis amount: degrees of a spin, a scale (1.5), a transparency. |
| `spokes` | integer (≥ 1, ≤ 8, multiple of 1) |  |  | The Wheel effect's number of spokes: 1, 2, 3, 4 or 8. |
| `color` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | An emphasis colour. |
| `after` | one of `dim`, `hide`, `hideOnNextClick` |  |  | What happens after the animation: `hide` at once, `hideOnNextClick`, or `dim`, which takes `afterColor` on the next click; left out: nothing. |
| `afterColor` | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |  | The colour `dim` goes to. |
| `sound` | [`ObjectRef`](#objectref) |  |  | The `Media` object of the sound, by its object id. |
| `smoothStart` | number | fraction | required |  |
| `smoothEnd` | number | fraction | required |  |
| `bounceEnd` | number | fraction | required |  |
| `autoReverse` | boolean |  | required |  |

### `Chart`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `parts` | map | entries are the members of [`office.Chart`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officechart) | The chart, one entry per member of the shared chart. |

### `Column`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | string |  | optional, read-only |
| `width` | number |  | "column width", ≥ 0, ≤ 2147483647 |

### `Comment`

tool id `comment:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor) | optional, A reply's own place: its `point` on the slide. |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  | optional |
| `initials` | string |  | optional |
| `mentions` | json | [`kdm.CommentMentions`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentmentions) | optional, The people the comment mentions, each where its body says "@" + their name; left out: none. |
| `name` | string |  | optional |
| `props` | json | members `kept`, `kept.tz` | optional |

`Comment.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kept` | object: `modern`, `guid`, `authorGuid`, `userId`, `providerId`, `status`, `anchorXml`, `bodyXml` and 4 more |  |  | What a .pptx kept of the comment, written back unchanged. |
| `kept.tz` | integer (≥ -2147483648, ≤ 2147483647, multiple of 1) |  |  |  |

`Comment.props.kept` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `modern` | boolean |  | `false` | Written as a modern comment: read from a modern comment part, or made in a deck that held no legacy comment. |
| `guid` | string |  | `""` |  |
| `authorGuid` | string |  | `""` |  |
| `userId` | string |  | `""` |  |
| `providerId` | string |  | `""` |  |
| `status` | string |  | `""` | A threaded comment's status when it is neither active nor resolved. |
| `anchorXml` | string |  |  |  |
| `bodyXml` | string |  |  |  |
| `bodyText` | string |  |  | The text `bodyXml` was read with: `bodyXml` is written back while the text is unchanged. |
| `extXml` | string |  |  |  |
| `tz` | integer |  |  | A reply's time zone bias. |
| `anchorDigest` | string |  |  | The digest of the shape's text a text anchor was read on: the anchor is written as read while the text is unchanged. |

### `CommentThread`

tool id `thread:` + `$id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor) |  |
| `comments` | list | `Comment` |  |
| `resolved` | boolean |  | optional |

### `CustomShow`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `name` | string |  |  |
| `slides` | map | entries `*` |  |

`CustomShow.slides` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | integer |  | required | A member slide, keyed by its object id (`<id>#<n>` for its n-th listing): its place in the show, members read in order of place, then key. |

### `Layout`

tool id `layout:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | string |  | optional, read-only |
| `props` | json | members `name`, `kind`, `background`, `showMasterShapes`, `preserve`, `userDrawn`, `rawExt`, `tags` and 1 more | optional |
| `shapes` | list | `Shape` |  |

`Layout.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `kind` | one of `title`, `titleAndContent`, `sectionHeader`, `twoContent`, `comparison`, `titleOnly`, `blank`, `contentWithCaption`, `pictureWithCaption`, `titleAndVerticalText`, `verticalTitleAndText`, `custom` |  | required | The layout's type. |
| `background` | [`Background`](#background) |  |  |  |
| `showMasterShapes` | boolean |  | required | The master's shapes show on it. |
| `preserve` | boolean |  | required | Kept in the file when no slide uses it. |
| `userDrawn` | boolean |  | `false` | Drawn by a person rather than generated. |
| `rawExt` | string |  |  | The layout's extension XML as read from a .pptx, written back unchanged. |
| `tags` | [`Tags`](#tags) |  |  |  |
| `hf` | string |  |  | The layout's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

### `Master`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `colorMap` | json | [`office.ColorMap`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officecolormap) | optional |
| `layouts` | list | `Layout` |  |
| `listStyles` | json | members `title`, `body`, `other` | optional |
| `props` | json | members `name`, `background`, `preserve`, `tags`, `hf` | optional |
| `rawExt` | string |  | optional, read-only |
| `shapes` | list | `Shape` |  |
| `theme` | json | [`office.Theme`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetheme) | optional |

`Master.listStyles` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `title` | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | The title placeholders' text. |
| `body` | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | The body placeholders' text. |
| `other` | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | Every other shape's text. |

`Master.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `background` | [`Background`](#background) |  |  |  |
| `preserve` | boolean |  | required | Kept in the file when no slide uses it. |
| `tags` | [`Tags`](#tags) |  |  |  |
| `hf` | string |  |  | The master's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

### `Media`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `blob` | blob | [`kdm.AssetRef`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmassetref) | optional |
| `props` | json | members `link`, `name`, `mime` | optional |

`Media.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `link` | string |  |  | The address a linked clip plays from. |
| `name` | string |  |  | The name of an item whose bytes the document does not hold. |
| `mime` | string |  |  | The media type of an item whose bytes the document does not hold. |

### `Paragraph`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `props` | json | [`office.Paragraph`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeparagraph); members `level` | optional |
| `text` | text | rich text (marks below) |  |

`Paragraph.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `level` | integer (≥ 0, ≤ 8, multiple of 1) |  | `0` |  |

`Paragraph.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `anchor` | none | object: `splitTo`, `merge` |  |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `caps` | after | one of `none`, `small`, `all` |  |
| `color` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |
| `effects` | after | [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects) |  |
| `fill` | after | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) |  |
| `fontFamily` | after | string |  |
| `fontFamilyComplexScript` | after | string |  |
| `fontFamilyEastAsian` | after | string |  |
| `fontFamilySymbol` | after | string |  |
| `fontSize` | after | number | points |
| `highlight` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |
| `inline` | none | [`office.Run`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officerun) |  |
| `italic` | after | boolean |  |
| `kerningFrom` | after | number | points |
| `language` | after | string |  |
| `link` | none | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) |  |
| `proofing` | after | boolean |  |
| `spacing` | after | number | points |
| `strikethrough` | after | one of `none`, `single`, `double` |  |
| `stroke` | after | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) |  |
| `themeFont` | after | one of `major`, `minor`, `majorEastAsian`, `minorEastAsian`, `majorComplexScript`, `minorComplexScript` |  |
| `themeFontComplexScript` | after | one of `major`, `minor`, `majorLatin`, `minorLatin`, `majorEastAsian`, `minorEastAsian` |  |
| `themeFontEastAsian` | after | one of `major`, `minor`, `majorLatin`, `minorLatin`, `majorComplexScript`, `minorComplexScript` |  |
| `underline` | after | one of `none`, `single`, `words`, `double`, `thick`, `dotted`, `dottedThick`, `dashed`, `dashedThick`, `longDashed`, `longDashedThick`, `dotDash` and 6 more |  |
| `underlineColor` | after | [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor) |  |

### `Row`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `height` | number |  | "row height", ≥ 0, ≤ 2147483647 |
| `id` | string |  | optional, read-only |

### `Section`

tool id `section:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `id` | string |  | optional, read-only |
| `name` | string |  |  |
| `slides` | map | entries `*` |  |

`Section.slides` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | integer |  | required | A member slide, keyed by its object id: its place in the section, members read in order of place, then key. |

### `Shape`

tool id `shape:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | json | members `slide`, `number` | optional, read-only, position |
| `altText` | json | string | optional, Its alternative text. Left out: none. |
| `chart` | ref | `Chart` | optional, owns |
| `child` | json | [`office.Frame`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeframe) | optional, A group's child space. |
| `children` | list | `Shape` |  |
| `click` | json | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) | optional, What a click on the shape does in a slide show. |
| `clip` | json | [`MediaClip`](#mediaclip) | optional |
| `decorative` | json | boolean | optional, Decorative: it needs no alternative text. Left out: false. |
| `diagram` | json | [`SmartGraphic`](#smartgraphic) | optional |
| `effects` | json | [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects) | optional, Left out: inherited. |
| `end` | json | [`Connection`](#connection) | optional, Where a connector ends. |
| `fallback` | json | [`EquationFallback`](#equationfallback) | optional |
| `fill` | json | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) | optional, Left out: inherited. |
| `frame` | json | [`office.Frame`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeframe); members `x`, `y`, `width`, `height` | optional |
| `geometry` | json | [`office.Geometry`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officegeometry) | optional, Its outline. Left out: a rectangle. |
| `hidden` | json | boolean | optional, Hidden in a slide show. Left out: false. |
| `hover` | json | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) | optional, What hovering over the shape does in a slide show. |
| `id` | string |  | optional, read-only, A slide's shape's persistent id, its tool id. |
| `identity` | string |  | optional, read-only, A layout's or master's shape's persistent id (it has no tool id). |
| `inkStrokes` | map | entries `*` | optional |
| `kind` | enum | one of `shape`, `textBox`, `picture`, `group`, `connector`, `table`, `chart`, `media`, `ink`, `opaque` | optional |
| `label` | json | string | optional, What an opaque object is, as the editor names it. |
| `locked` | json | boolean | optional, Locked against selection and edits. Left out: false. |
| `media` | ref | `Media` | optional |
| `name` | string |  |  |
| `picture` | json | [`office.Picture`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicture) | optional, A picture's fill. |
| `placeholder` | json | [`Placeholder`](#placeholder) | optional |
| `preview` | json | [`ObjectRef`](#objectref) | optional, The `Media` object of an opaque object's preview picture, by its object id. |
| `previewAdjust` | json | [`office.Picture.Adjust`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepictureadjust) | optional, Corrections of the preview picture. |
| `prompts` | json | members `*` | optional, A smart graphic node's prompt texts, by paragraph index (`"0"`), shown in its empty paragraphs. |
| `rawExt` | json | string | optional, The shape's extension XML as read from a .pptx, written back unchanged. |
| `rels` | json | array of [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel) | optional, The relationships an opaque object's XML names. |
| `start` | json | [`Connection`](#connection) | optional, Where a connector starts. |
| `stroke` | json | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) | optional, Left out: inherited. |
| `style` | json | [`office.ShapeStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeshapestyle) | optional |
| `table` | ref | `Table` | optional, owns |
| `tags` | json | [`Tags`](#tags) | optional |
| `text` | ref | `TextBody` | optional, owns |
| `xml` | json | string | optional, An object Kition does not model, its XML as read. |

`Shape.address` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `slide` | integer |  | required | The id of the slide the shape is on, as a .pptx numbers it. |
| `number` | integer |  | required | The shape's number on that slide, as a .pptx numbers it. |

`Shape.frame` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number (≥ -2147483647, ≤ 2147483647) | points | `0` |  |
| `y` | number (≥ -2147483647, ≤ 2147483647) | points | `0` |  |
| `width` | number (≥ 0, ≤ 2147483647) | points | `0` |  |
| `height` | number (≥ 0, ≤ 2147483647) | points | `0` |  |

`Shape.inkStrokes` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `n`, `stroke` |  | required | An ink layer's stroke, keyed `<digest>:<n>` (16 hexadecimal digits of its content's digest, then the number of the copy), so strokes two people draw on one slide both stay. |

`Shape.inkStrokes.*` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `n` | number |  | required | Its place in the order the strokes were drawn, given once and never renumbered. |
| `stroke` | [`office.InkStroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeinkstroke) |  | required |  |

`Shape.prompts` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required |  |

### `Slide`

tool id `slide:` + `id`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `animations` | list | `Animation` |  |
| `background` | json | [`Background`](#background) | optional, The slide's own background; left out: its layout's. |
| `id` | string |  | optional, read-only, The slide's id, a number written as a string. |
| `layout` | ref | `Layout` | optional |
| `notesBody` | ref | `TextBody` | optional, owns |
| `props` | json | members `name`, `hidden`, `showMasterShapes`, `tags`, `timing`, `notesPage`, `fileId` | optional |
| `rawExt` | string |  | optional, read-only |
| `shapes` | list | `Shape` |  |
| `transition` | json | members `kind`, `option`, `duration`, `advanceOnClick`, `advanceAfter`, `sound`, `raw` | optional |

`Slide.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `hidden` | boolean |  | required | Skipped in a slide show. |
| `showMasterShapes` | boolean |  | required | The layout's and master's shapes show on it. |
| `tags` | [`Tags`](#tags) |  |  |  |
| `timing` | object: `xml`, `targets`, `digest` |  |  | The timing tree as read, written back while the animations are unchanged; once some are, the others keep their parts of it. |
| `notesPage` | string |  |  | The notes page as read from a .pptx, without the notes (they are the slide's own `notes`, written in it). |
| `fileId` | integer (≥ 256, ≤ 2147483647, multiple of 1) |  |  | The id a .pptx gave the slide when a shape of the file had that number too: the slide is written with it again. |

`Slide.props.timing` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `xml` | string |  | required | The timing XML (`p:timing`), naming shapes by their ids in the file it was read from. |
| `targets` | array of object: `spid`, `shape` |  | required | Every shape `xml` names. |
| `digest` | string |  | required | A digest of the animations as read: while they digest the same, `xml` is written back whole. |

`Slide.transition` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `none`, `morph`, `fade`, `push`, `wipe`, `split`, `reveal`, `cut`, `randomBar`, `shape`, `uncover`, `cover` and 38 more |  | required | The effect; `other`: one Kition does not model, its XML in `raw`. |
| `option` | string |  | required | The effect's option, a word from the transition's list (`transition.list`), such as a direction (`left`, `right`, `up`, `down`). |
| `duration` | integer (≥ 0, ≤ 4294967295, multiple of 1) | milliseconds | required |  |
| `advanceOnClick` | boolean |  | required |  |
| `advanceAfter` | integer | milliseconds |  | Advances after this time. |
| `sound` | [`ObjectRef`](#objectref) |  |  | The `Media` object of the sound, by its object id. |
| `raw` | string |  |  | What a .pptx says of the transition that the other members do not (an effect Kition does not model, a sound that loops), written back while it fits them. |

### `Table`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `cells` | map | entries `*` | owns |
| `columns` | list | `Column` |  |
| `props` | json | members `style`, `headerRow`, `firstColumn`, `totalRow`, `lastColumn`, `bandedRows`, `bandedColumns` | optional |
| `rows` | list | `Row` |  |

`Table.cells` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `text`, `fill`, `borders`, `diagonalDown`, `diagonalUp`, `insets`, `verticalAlign`, `columnSpan` and 2 more |  | required | A cell, keyed `<row object id>:<column object id>`. |

`Table.cells.*` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `text` | string |  |  | The cell's `TextBody`, by its object id. |
| `fill` | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) |  |  |  |
| `borders` | object: `left`, `right`, `top`, `bottom` |  |  | The borders set; one left out: the table style's. |
| `diagonalDown` | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) |  |  | A line from the top left corner to the bottom right. |
| `diagonalUp` | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) |  |  | A line from the bottom left corner to the top right. |
| `insets` | object: `left`, `right`, `top`, `bottom` |  |  | The text's distance from the cell's edges; left out: 7.2 left and right, 3.6 top and bottom. |
| `verticalAlign` | one of `top`, `center`, `bottom`, `justified`, `distributed` |  |  |  |
| `columnSpan` | integer (≥ 2, ≤ 1000, multiple of 1) |  |  | The columns a merged cell spans, on the merge's first cell only; left out: 1. |
| `rowSpan` | integer (≥ 2, ≤ 1000, multiple of 1) |  |  | The rows a merged cell spans, on the merge's first cell only; left out: 1. |
| `textDirection` | one of `horizontal`, `vertical`, `vertical270`, `stacked`, `stackedRightToLeft`, `eastAsianVertical`, `mongolianVertical` |  |  | The way the cell's lines run; left out: horizontal. |

`Table.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The table style: a built-in style name or a .pptx style id. |
| `headerRow` | boolean |  | required |  |
| `firstColumn` | boolean |  | required |  |
| `totalRow` | boolean |  | required |  |
| `lastColumn` | boolean |  | required |  |
| `bandedRows` | boolean |  | required |  |
| `bandedColumns` | boolean |  | required |  |

### `TextBody`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `paragraphs` | list | `Paragraph` |  |
| `props` | json | [`office.TextBody`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbody); members `autofitSaved`, `autofitInput` | optional |

`TextBody.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `autofitSaved` | boolean |  |  | The shrink result (`fontScale`, `lineSpacingReduction`) is a saved layout result, valid until the text or the box is edited. |
| `autofitInput` | string |  |  | A digest of the layout inputs a shrink result was computed from; left out for one read from a file. |

## Definitions

The value shapes the schema defines once and names by `type` (KitModel M31):

### `Background`

A background: a fill, or one of the theme's background styles.

Value: object tagged by `kind`: `fill`, `themeStyle`.

Told apart by `kind`:

- `fill`: `fill`: [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill)
- `themeStyle`: `index`: integer (≥ 1, ≤ 3, multiple of 1); `color`: [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor)

### `Connection`

A connector end glued to a shape.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `shape` | [`ObjectRef`](#objectref) |  | required | The shape the end is glued to, by its object id. |
| `site` | integer |  | required | The shape's connection site, by index. |

### `EquationFallback`

What a text box with an equation was read with for readers without equations (a picture of the equation), kept as read.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `xml` | string |  | required | The fallback's shape XML (a `p:sp`, its id left 0), naming `parts` by relationship id. |
| `parts` | array of [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel) |  | required | The parts it names: its picture. |
| `fingerprint` | string |  | required | A digest of the shape as read, 16 hexadecimal digits: while the shape still digests the same, the fallback is written back. |

### `KeptPart`

A package part Kition does not model (custom XML, a macro project, an add-in's part), kept as read and written back byte for byte.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required | The part's name in the package (`customXml/item1.xml`). |
| `contentType` | string |  | required |  |
| `media` | [`ObjectRef`](#objectref) |  | required | The `Media` object of the part's bytes, by its object id. |
| `from` | string |  | required | What names it: `package` (the package's own relationships), `presentation`, or empty when only a kept notes page or another kept part names it. |
| `relationshipType` | string |  |  | The type of the relationship `from`, or a kept notes page, names it by. |
| `rels` | string |  |  | The part's own relationships part (`_rels/<name>.rels`), as read. |

### `MediaClip`

An audio or video clip.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `media` | [`ObjectRef`](#objectref) |  | required | The `Media` object of the clip, by its object id. |
| `video` | boolean |  | required | A video (else a sound). |
| `poster` | [`ObjectRef`](#objectref) |  |  | The `Media` object of the poster frame picture, by its object id. |
| `trimStart` | integer | milliseconds | required |  |
| `trimEnd` | integer | milliseconds | required |  |
| `fadeIn` | integer | milliseconds | required |  |
| `fadeOut` | integer | milliseconds | required |  |
| `volume` | number | fraction | required | 0 to 1. |
| `autoplay` | boolean |  | required |  |
| `loop` | boolean |  | required | Plays again until stopped. |
| `rewind` | boolean |  | required | Goes back to the start when it ends. |
| `playAcrossSlides` | boolean |  | required |  |
| `hideWhileNotPlaying` | boolean |  | required |  |
| `fullScreen` | boolean |  | required |  |
| `bookmarks` | array of object: `name`, `time` |  |  | Named points in the clip. |
| `duration` | integer | milliseconds | required | The clip's length as probed; 0: not known. |
| `pixelWidth` | integer | pixels | required | The video's width in pixels as probed; 0: not known. |
| `pixelHeight` | integer | pixels | required | The video's height in pixels as probed; 0: not known. |

`MediaClip.bookmarks[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `time` | integer | milliseconds | required | From the clip's start. |

### `ObjectRef`

An object's id; an id that named no object when it was written (a file's dangling reference) is kept as the number it was.

Value: string, or integer.

### `Placeholder`

The placeholder the shape is: it inherits its frame and formatting from the layout and master.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `title`, `centerTitle`, `subtitle`, `body`, `object`, `chart`, `table`, `clipArt`, `diagram`, `media`, `picture`, `date` and 4 more |  | required | What the placeholder holds. |
| `index` | integer |  | required | Its index, matched against the layout's and master's placeholders. |
| `vertical` | boolean |  | required | Its text runs vertically. |
| `size` | one of `quarter`, `half`, `full` |  |  | Its size hint. |
| `hasCustomPrompt` | boolean |  | required | It has a prompt text of its own. |

### `SmartGraphic`

The smart graphic a group was read from, kept as read.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `frame` | string |  | required | The graphic frame XML, naming `parts` by relationship id. |
| `parts` | array of [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel) |  | required | The data, layout, quick style and colours parts. |
| `drawing` | [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel) |  |  | The drawing part, the diagram's shapes as last laid out. |
| `drawingRef` | string |  | required | The relationship id the data part names the drawing by. |
| `fingerprint` | string |  | required | A digest of the group's shapes as read, 16 hexadecimal digits: while the shapes still digest the same, the diagram is written back in place of the group. |

### `Tags`

Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them.

Value: array of array of object: `name`, `value`.

### `WholeMaster`

A notes or handout master, written whole: its theme, shapes, text styles and layouts in one value.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required |  |
| `name` | string |  | required |  |
| `theme` | [`office.Theme`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetheme) |  | required |  |
| `shapes` | array of [`WholeShape`](#wholeshape) |  | required |  |
| `background` | [`Background`](#background) |  |  |  |
| `listStyles` | object: `title`, `body`, `other` |  | required |  |
| `layouts` | array of object: `id`, `identity`, `shapes`, `name`, `kind`, `background`, `showMasterShapes`, `preserve` and 4 more |  | required |  |
| `colorMap` | [`office.ColorMap`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officecolormap) |  |  | Left out: the default map. |
| `preserve` | boolean |  | required |  |
| `tags` | [`Tags`](#tags) |  |  |  |
| `rawExt` | string |  |  | The master's extension XML as read from a .pptx, written back unchanged. |
| `hf` | string |  |  | The master's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

`WholeMaster.listStyles` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `title` | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | The title placeholders' text. |
| `body` | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | The body placeholders' text. |
| `other` | [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | Every other shape's text. |

`WholeMaster.layouts[]` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required |  |
| `identity` | string |  |  |  |
| `shapes` | array of [`WholeShape`](#wholeshape) |  | required |  |
| `name` | string |  | required |  |
| `kind` | one of `title`, `titleAndContent`, `sectionHeader`, `twoContent`, `comparison`, `titleOnly`, `blank`, `contentWithCaption`, `pictureWithCaption`, `titleAndVerticalText`, `verticalTitleAndText`, `custom` |  | required | The layout's type. |
| `background` | [`Background`](#background) |  |  |  |
| `showMasterShapes` | boolean |  | required | The master's shapes show on it. |
| `preserve` | boolean |  | required | Kept in the file when no slide uses it. |
| `userDrawn` | boolean |  | `false` | Drawn by a person rather than generated. |
| `rawExt` | string |  |  | The layout's extension XML as read from a .pptx, written back unchanged. |
| `tags` | [`Tags`](#tags) |  |  |  |
| `hf` | string |  |  | The layout's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

### `WholeShape`

A shape of a notes or handout master, written whole: its frame, kind and text beside the members a slide shape keeps as fields of their own.

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required | Its id in the master. |
| `identity` | string |  |  | Its persistent id. |
| `name` | string |  | required |  |
| `frame` | [`office.Frame`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeframe) |  |  | Left out: a placeholder takes its frame from the master. |
| `kind` | one of `shape`, `textBox`, `picture`, `group`, `connector`, `table`, `chart`, `media`, `ink`, `opaque` |  | required |  |
| `geometry` | [`office.Geometry`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officegeometry) |  | required | Its outline. |
| `placeholder` | [`Placeholder`](#placeholder) |  |  |  |
| `fill` | [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill) |  |  | Left out: inherited. |
| `stroke` | [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke) |  |  | Left out: inherited. |
| `effects` | [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects) |  |  | Left out: inherited. |
| `style` | [`office.ShapeStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeshapestyle) |  |  |  |
| `hidden` | boolean |  | `false` |  |
| `locked` | boolean |  | `false` |  |
| `altText` | string |  | `""` | Its alternative text. |
| `decorative` | boolean |  | `false` | Decorative: it needs no alternative text. |
| `click` | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) |  |  | What a click on the shape does in a slide show. |
| `hover` | [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink) |  |  | What hovering over the shape does in a slide show. |
| `tags` | [`Tags`](#tags) |  |  |  |
| `rawExt` | string |  |  | The shape's extension XML as read from a .pptx, written back unchanged. |
| `diagram` | [`SmartGraphic`](#smartgraphic) |  |  |  |
| `fallback` | [`EquationFallback`](#equationfallback) |  |  |  |
| `prompts` | object of string |  |  | A smart graphic node's prompt texts, by paragraph index (`"0"`), shown in its empty paragraphs. |
| `picture` | [`office.Picture`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicture) |  |  | A picture's fill. |
| `child` | [`office.Frame`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeframe) |  |  | A group's child space. |
| `start` | [`Connection`](#connection) |  |  | Where a connector starts. |
| `end` | [`Connection`](#connection) |  |  | Where a connector ends. |
| `clip` | [`MediaClip`](#mediaclip) |  |  |  |
| `xml` | string |  |  | An object Kition does not model, its XML as read. |
| `preview` | [`ObjectRef`](#objectref) |  |  | The `Media` object of an opaque object's preview picture, by its object id. |
| `previewAdjust` | [`office.Picture.Adjust`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepictureadjust) |  |  | Corrections of the preview picture. |
| `label` | string |  |  | What an opaque object is, as the editor names it. |
| `rels` | array of [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel) |  |  | The relationships an opaque object's XML names. |
| `text` | [`office.TextBody`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbody) |  |  |  |
| `autofitSaved` | boolean |  |  | The shrink result in its text body is a saved layout result. |
| `autofitInput` | string |  |  | A digest of the layout inputs its shrink result was computed from. |
| `children` | array of [`WholeShape`](#wholeshape) |  |  | A group's shapes, each in this same form. |
| `table` | object: `columns`, `columnIds`, `rows`, `style`, `headerRow`, `firstColumn`, `totalRow`, `lastColumn` and 2 more |  |  | A table. |
| `chart` | [`office.Chart`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officechart) |  |  |  |
| `strokes` | array of [`office.InkStroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeinkstroke) |  |  | An ink layer's strokes. |

`WholeShape.prompts` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | string |  | required |  |

`WholeShape.table` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `columns` | array of number |  | required | The column widths. |
| `columnIds` | array of string |  |  | The columns' persistent ids, in the order of `columns`. |
| `rows` | array of object: `id`, `height`, `cells` |  | required |  |
| `style` | string |  | required | The table style: a built-in style name or a .pptx style id. |
| `headerRow` | boolean |  | required |  |
| `firstColumn` | boolean |  | required |  |
| `totalRow` | boolean |  | required |  |
| `lastColumn` | boolean |  | required |  |
| `bandedRows` | boolean |  | required |  |
| `bandedColumns` | boolean |  | required |  |

## Shared types

The shared types this format stores, defined in kition-base:

- [`kdm.Color`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcolor)
- [`kdm.CommentAnchor`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`kdm.CommentMentions`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#kdmcommentmentions)
- [`office.Chart`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officechart)
- [`office.ColorMap`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officecolormap)
- [`office.DocProps`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officedocprops)
- [`office.Effects`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeeffects)
- [`office.Fill`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officefill)
- [`office.Frame`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeframe)
- [`office.Geometry`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officegeometry)
- [`office.Hyperlink`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officehyperlink)
- [`office.InkStroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeinkstroke)
- [`office.Paragraph`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeparagraph)
- [`office.Picture`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicture)
- [`office.Picture.Adjust`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepictureadjust)
- [`office.Picture.KeptRel`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officepicturekeptrel)
- [`office.Run`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officerun)
- [`office.ShapeStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officeshapestyle)
- [`office.Stroke`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officestroke)
- [`office.TextBody`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbody)
- [`office.TextBody.ListStyle`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetextbodyliststyle)
- [`office.Theme`](https://github.com/KitionPkg/kition-base/blob/main/docs/platform/shared-types.md#officetheme)

## Not yet described

The schema describes every value.

<!-- kition-format:end -->

## A minimal file

A `content.json` with one slide holding one text box, trimmed: a real file's slide file also holds
its default text style, its master its theme, list styles and placeholder shapes, and the master
lists every layout.

```json
{
  "kdm": 1,
  "kit": "kit.slide",
  "docId": "01a2492e-0443-73a9-a4ff-e6ee6144bee6",
  "schemaVersion": 1,
  "objects": {
    "slide-file": {
      "$type": "SlideFile",
      "props": { "firstSlideNumber": 1, "slideSize": { "width": 960, "height": 540 }, "notesSize": { "width": 540, "height": 720 } },
      "masters": ["m1"],
      "slides": ["s1"]
    },
    "m1": { "$type": "Master", "props": { "name": "Kition Slide", "preserve": false }, "layouts": ["l1"] },
    "l1": { "$type": "Layout", "id": "977d5e14f08a5388b011e67a4915a1ce", "props": { "kind": "blank", "name": "Blank", "preserve": true, "showMasterShapes": true } },
    "s1": {
      "$type": "Slide",
      "layout": "l1",
      "props": { "hidden": false, "name": "", "showMasterShapes": true },
      "id": "257",
      "notesBody": "n1",
      "shapes": ["t1"]
    },
    "n1": { "$type": "TextBody", "props": {} },
    "t1": {
      "$type": "Shape",
      "kind": "textBox",
      "name": "TextBox 1",
      "id": "01a2492e18af71f489aad4e2c5cb53ed",
      "address": { "slide": 257, "number": 260 },
      "frame": { "x": 60, "y": 60, "width": 600, "height": 28.8 },
      "geometry": { "preset": "rect", "adjust": {} },
      "text": "b1"
    },
    "b1": { "$type": "TextBody", "props": { "verticalAlign": "top", "autofit": { "kind": "resize" }, "wrap": true }, "paragraphs": ["p1"] },
    "p1": { "$type": "Paragraph", "props": { "endMarks": { "fontFamily": "Inter" } }, "text": [{ "insert": "Quarterly review", "attributes": { "fontFamily": "Inter" } }] }
  }
}
```

- `kdm`, `kit`, `docId`, `schemaVersion`: the KDM version, the kit, the document's id (the one
  `meta.json` names) and its minimum schema version.
- `objects`: every object by its id; `slide-file` is the root.
- The slide file's `props`: the slide and notes page sizes in points and the first slide's number;
  `masters` and `slides` list their objects in order.
- The master and its layout: names and switches; the slide names its layout by object id.
- The slide: `id` is its number (its tool id is `slide:257`), `notesBody` its notes, `shapes` its
  shapes from back to front.
- The text box: its `kind`, `name` and `frame` (points) are fields, its outline the field
  `geometry`, `id` its persistent id (its tool id `shape:<id>`), `address` its slide's number and
  its number there, `text` its text.
- The text body's `props` is its frame (`office.TextBody` without the paragraphs); the paragraph's
  `props` is the paragraph's properties (`endMarks`: the properties of its end mark) and `text` its
  runs, the font a mark.
