# The slide file format

What a Kition Slide file holds. The sections outside the generated part are written by hand; see
kition-sdk's `docs/platform/kit-format-page.md` for what each holds, and
`docs/platform/data-architecture.md` for the layers they build on.

## The file and its entries

Kition Slide edits two kinds of file:

- **`.kslide`**, Kition's own presentation file, media type `application/vnd.kition.slide+zip`.
  It is the Kition document file of `KitModel` M25 to M27, read and written by kition-sdk's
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
  and `damaged` (a missing entry, an unsafe or repeated entry name, encryption, ZIP64, a size or
  count over the limits, a `meta.json` whose `docId` is not the content's).
- **`.pptx`**, the Office Open XML presentation, is the other editable file and what new slides
  are made as. It carries the document's id in Kition's own custom XML part
  (`customXml/item<N>.xml`, `<kition xmlns="urn:kition:slide:1"><docId>…</docId></kition>`), so a
  `.pptx` opens as the same document every time. What it keeps is under "Round trip".

## The kit's own value types

The values that are not shared types, with an example of each. Every member is lower camel case
and every word value lower camel case (`KitModel` M28); a member that is not set is left out.

A slide's **transition** (`Slide.transition`):

```json
{ "kind": "push", "option": "l", "durationMs": 750, "advanceOnClick": false, "advanceAfterMs": 5000 }
```

An **animation** (`Animation.props`), one entry of the slide's animation list in play order; the
shape it animates and the shape a click on which starts it are named by their object ids:

```json
{ "shape": "<object id>", "class": "entrance", "effect": "fade", "option": "", "start": "onClick",
  "durationMs": 500, "delayMs": 0, "repeat": 1, "rewind": false, "textBuild": "asOne",
  "smoothStart": 0, "smoothEnd": 0, "bounceEnd": 0, "autoReverse": false }
```

A **background** (`Slide.background`, a layout's or master's `props.background`): a fill, or one of
the theme's background styles drawn in a colour:

```json
{ "kind": "fill", "fill": { "color": { "theme": "bg2" } } }
{ "kind": "ref", "idx": 1001, "color": { "theme": "bg1" } }
```

A **shape** is an object of its own: its `kind` (`shape`, `textBox`, `picture`, `group`,
`connector`, `table`, `chart`, `media`, `ink`, `opaque`), `name` and `xfrm` are fields, its text is
a `TextBody` object, a group's members a list, a table a `Table` object and a chart a `Chart`
object; every other member is one entry of its `look` map, so two people changing different
members of one shape both keep their change. A placeholder's entry `ph`, a connector's ends and a
clip:

```json
"ph":    { "kind": "body", "idx": 1, "vertical": false, "hasCustomPrompt": false }
"start": { "shape": "<object id>", "site": 1 }
"clip":  { "media": "<Media object id>", "video": true, "trimStartMs": 0, "trimEndMs": 0, "fadeInMs": 0,
           "fadeOutMs": 0, "volume": 1, "autoplay": false, "loopPlay": false, "rewind": false,
           "playAcrossSlides": false, "hideWhileNotPlaying": false, "fullScreen": false,
           "durationMs": 0, "width": 0, "height": 0 }
```

An ink layer's strokes are entries of their own, `stroke:<digest>:<n>`, each
`{ "n": <order>, "stroke": <office.InkStroke> }`, so strokes two people draw on one slide both stay.

A **table cell** (an entry of `Table.cells`, keyed `<row object id>:<column object id>`); its text
is the `TextBody` its `body` names, and a border or margin left out is the table style's:

```json
{ "body": "<TextBody object id>", "fill": { "color": { "theme": "accent5" } },
  "borders": { "bottom": { "color": { "rgb": "#000000" }, "width": 1 } },
  "margins": { "left": 7.2, "right": 7.2, "top": 3.6, "bottom": 3.6 },
  "gridSpan": 1, "rowSpan": 1, "hMerge": false, "vMerge": false }
```

**Sections and custom shows** (`Section.slides`, `CustomShow.slides`): one entry per member slide,
keyed by the slide's object id (`<id>#2` for a custom show's second listing of one slide), holding
its place; members read in order of place, then key.

**Text.** A `Paragraph`'s `props` is the shared paragraph (`office.Paragraph`) without its runs;
its `text` field holds the runs, each run property a mark of the shared run marks (`size`,
`bold`, `color`, `link`, …). The kit adds three marks: `inline` on a U+FFFC that stands for a run
that is not plain text (a field, an equation, a break that has text, an empty run), holding that
run without its properties; `seg`, `1` on a text run whose marks are the same as the run before
it, so a file's runs stay apart; and `anchor`, `{ "splitTo": "<paragraph>" }` (with
`"merge": true` for a merge) on a U+FFFC that a paragraph split or merge leaves, so text typed by
someone else meanwhile stays next to the text it was typed beside. A line break without text of its
own is one U+000B.

Three members of the slide file are lists, which a schema description cannot say (see "Not yet
described"):

| Field | Holds |
| --- | --- |
| `SlideFile.embeddedFonts` | the embedded fonts: `[{ "name": "<family>", "media": "<Media object id>" }]` |
| `SlideFile.embeddedFontRels` | the font parts the kept font list names: `[office.Picture.KeptRel]` |
| `SlideFile.keptParts` | the package parts Kition does not model: `[{ "name": "customXml/item1.xml", "contentType": "application/xml", "media": "<Media object id>", "from": "package", "relType": "…", "rels": "<the part's relationships part>" }]`; `from` is `package`, `presentation`, or empty when only another kept part names it |

A reference to a media item, a shape or a slide inside a value is the object id it names; one that
named no object when it was written (a file's dangling reference) is kept as the number it was.

## Units

The `KitModel` M29 units: a length, a position and a size are in points (a slide is 960 × 540
points unless the file says otherwise), an angle in degrees clockwise, a ratio (an opacity, a
volume, a crop, a scale) a fraction with 1 for 100%, and a duration or a time in whole
milliseconds (the members ending in `Ms`). The kit's own other units:

- a video's `width` and `height` (`clip`) are pixels, as probed; 0 when not known;
- a motion path (`Animation.props.path`) is in fractions of the slide's width and height;
- an animation's `amount` is in the effect's own unit: degrees for a spin, a scale for a grow or
  shrink, a fraction for a transparency;
- `Slide.slideId`, `Slide.props.fileId` and a shape's `address` are the ids a `.pptx` numbers
  slides and shapes with, kept so a saved file numbers them the same;
- a preset shape's `adjust` values are the geometry's guide values, as the shared `office.Geom`
  says.

## Kept members

Members the kit keeps from a `.pptx` and writes back unchanged; an editor or an agent never reads
or writes them, and the object model refuses writes to the read-only ones:

| Where | What |
| --- | --- |
| `rawExt` of the slide file, a master, a slide (fields), and of a layout and a shape (`props.rawExt`, `look.rawExt`) | the element's extension XML |
| `SlideFile.props.presProps`, `SlideFile.props.customProps` | the presentation properties other than the show settings, and the custom document properties part |
| `SlideFile.embeddedFontList`, `SlideFile.embeddedFontRels` | the embedded font list and its font parts |
| `SlideFile.keptParts` | package parts Kition does not model (custom XML, a macro project, an add-in's part) |
| `SlideFile.notesMaster`, `SlideFile.handoutMaster` | the notes and handout masters, whole |
| `tags` (slide file, master, layout, slide, shape) | customer data tag lists |
| `SlideFile.props.fontFaces` | the face attributes each typeface was named with |
| a master's and a layout's `hf` | their header and footer switches |
| `Slide.props.notesPage` | the notes page while the notes are empty |
| `Slide.props.timing` | the timing tree as read, written back while the animations are unchanged |
| `Slide.transition.raw` | transition XML Kition does not model |
| `look.diagram`, `look.prompts` | a smart graphic's diagram parts, written back while its group's shapes are unchanged, and its prompt texts |
| `look.xml`, `look.rels`, `look.preview` | an object Kition does not model (`kind` `opaque`, read-only) and the parts it names |
| `Comment.props.kept` | what a comment's part held beyond the comment |
| shared types' kept members | a chart's `kept` part, a text body's `rawScene3d` and `rawText3d`, a picture's `ext`, a custom geometry's `source` |

## What can be linked to

A link's `view` (`KitLinks`) names a slide by its number counted from 1 (`slide`) or by its id
(`slideId`, the `Slide.slideId` its tool id `slide:<id>` is made of), as the kit's tools name
slides. A shape is named by its tool id, `shape:<key>`.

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

<!-- kition-format:begin (generated by kition-sdk tools/format-page.mjs from the schema; edit the schema, not this text) -->

## Object types

Generated from the kit's `model/schema.json` (`kit.slide`, schema version 1). The root type is `SlideFile`. A field left out of an object is empty (KitModel M5); a value's kinds are KitModel's field kinds, and a described value has the shape given here (KitModel M31).

### `SlideFile`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `customShows` | list | `CustomShow` |  |
| `defaultTextStyle` | json | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) | optional |
| `embeddedFontList` | string |  | optional, read-only |
| `embeddedFontRels` | json | **not described** | optional, read-only |
| `embeddedFonts` | json | **not described** | optional |
| `handoutMaster` | json | members `id`, `name`, `theme`, `shapes`, `background`, `titleStyle`, `bodyStyle`, `otherStyle` and 6 more | optional |
| `headerFooter` | json | members `date`, `slideNumber`, `footer`, `header`, `footerText`, `dateText`, `dateFormat`, `hideOnTitle` | optional |
| `keptParts` | json | **not described** | optional, read-only |
| `masters` | list | `Master` |  |
| `media` | list | `Media` |  |
| `notesMaster` | json | members `id`, `name`, `theme`, `shapes`, `background`, `titleStyle`, `bodyStyle`, `otherStyle` and 6 more | optional |
| `properties` | json | [`office.DocProps`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officedocprops) | optional |
| `props` | json | members `slideSize`, `notesSize`, `firstSlideNumber`, `tags`, `fontFaces`, `presProps`, `customProps` | optional |
| `rawExt` | string |  | optional, read-only |
| `sections` | list | `Section` |  |
| `show` | json | members `showType`, `loopUntilEsc`, `withoutNarration`, `withoutAnimation`, `useTimings`, `range`, `customShow`, `penColor` and 2 more | optional |
| `slides` | list | `Slide` |  |

`SlideFile.handoutMaster` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required |  |
| `name` | string |  | required |  |
| `theme` | [`office.Theme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetheme) |  | required |  |
| `shapes` | array of object: `id`, `identity`, `name`, `xfrm`, `kind`, `geom`, `ph`, `fill` and 32 more |  | required |  |
| `background` | object tagged by `kind`: `fill`, `ref` |  |  | A background: a fill, or a reference to one of the theme's background styles. |
| `titleStyle` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required |  |
| `bodyStyle` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required |  |
| `otherStyle` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required |  |
| `layouts` | array of object: `id`, `identity`, `shapes`, `name`, `kind`, `background`, `showMasterShapes`, `preserve` and 4 more |  | required |  |
| `colorMap` | [`office.ColorMap`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolormap) |  |  | Left out: the default map. |
| `preserve` | boolean |  | required |  |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `rawExt` | string |  |  | The master's extension XML as read from a .pptx, written back unchanged. |
| `hf` | string |  |  | The master's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

`SlideFile.headerFooter` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `date` | boolean |  | required | Slides show the date. |
| `slideNumber` | boolean |  | required | Slides show their number. |
| `footer` | boolean |  | required | Slides show the footer. |
| `header` | boolean |  | required | Notes and handouts show the header. |
| `footerText` | string |  | required |  |
| `dateText` | string |  | required | A fixed date; empty: the date is updated. |
| `dateFormat` | string |  | required | The format of an updated date, `datetime1` to `datetime13`. |
| `hideOnTitle` | boolean |  | required | Not shown on title slides. |

`SlideFile.notesMaster` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `id` | integer |  | required |  |
| `name` | string |  | required |  |
| `theme` | [`office.Theme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetheme) |  | required |  |
| `shapes` | array of object: `id`, `identity`, `name`, `xfrm`, `kind`, `geom`, `ph`, `fill` and 32 more |  | required |  |
| `background` | object tagged by `kind`: `fill`, `ref` |  |  | A background: a fill, or a reference to one of the theme's background styles. |
| `titleStyle` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required |  |
| `bodyStyle` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required |  |
| `otherStyle` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required |  |
| `layouts` | array of object: `id`, `identity`, `shapes`, `name`, `kind`, `background`, `showMasterShapes`, `preserve` and 4 more |  | required |  |
| `colorMap` | [`office.ColorMap`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolormap) |  |  | Left out: the default map. |
| `preserve` | boolean |  | required |  |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `rawExt` | string |  |  | The master's extension XML as read from a .pptx, written back unchanged. |
| `hf` | string |  |  | The master's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

`SlideFile.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `slideSize` | object: `width`, `height` |  | required | The slide size. |
| `notesSize` | object: `width`, `height` |  | required | The notes page size. |
| `firstSlideNumber` | integer (≥ 0, ≤ 4294967295, multiple of 1) |  | required | The number of the first slide. |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `fontFaces` | array of object: `slot`, `typeface`, `panose`, `charset`, `pitchFamily` |  |  | The face attributes (PANOSE number, character set, pitch and family) the file gave each typeface it names, so a saved file names the same faces. |
| `presProps` | string |  |  | The presentation properties other than the show settings (`p:presentationPr`) as read from a .pptx, written back unchanged. |
| `customProps` | string |  |  | The custom document properties part (`docProps/custom.xml`) as read from a .pptx, written back unchanged. |

`SlideFile.show` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `showType` | one of `speaker`, `browsed`, `kiosk` |  | required | How the show is presented. |
| `loopUntilEsc` | boolean |  | required |  |
| `withoutNarration` | boolean |  | required |  |
| `withoutAnimation` | boolean |  | required |  |
| `useTimings` | boolean |  | required | Slides advance on their saved timings. |
| `range` | [integer, integer] |  |  | The slides shown, `[first, last]`, numbered from 1; left out: all. |
| `customShow` | string |  |  | The custom show shown, by name. |
| `penColor` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  | required |  |
| `laserColor` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  | required |  |
| `showMediaControls` | boolean |  | required |  |

### `Animation`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `props` | json | members `shape`, `class`, `effect`, `option`, `start`, `durationMs`, `delayMs`, `repeat` and 15 more | optional |

`Animation.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `shape` | string |  | required | The animated shape, by its object id. |
| `class` | one of `entrance`, `emphasis`, `exit`, `path`, `media` |  | required |  |
| `effect` | string |  | required | The effect (`fade`, `fly`, `zoom`, `spin`, `pulse`, …). |
| `option` | string |  | required | The effect's option, such as a direction. |
| `start` | one of `onClick`, `withPrevious`, `afterPrevious` |  | required |  |
| `durationMs` | integer (≥ 0, ≤ 4294967295, multiple of 1) | milliseconds | required |  |
| `delayMs` | integer (≥ 0, ≤ 4294967295, multiple of 1) | milliseconds | required |  |
| `repeat` | integer (≥ 0, ≤ 4294967295, multiple of 1) |  | required | How many times it plays (0 or 1: once; 4294967295: until the next click). |
| `rewind` | boolean |  | required |  |
| `textBuild` | one of `asOne`, `byParagraph`, `byWord`, `byLetter` |  | required |  |
| `paragraph` | integer |  |  | The paragraph animated, by index. |
| `path` | string |  |  | A motion path, in fractions of the slide (`M 0 0 L 0.25 0 E`). |
| `trigger` | string |  |  | The shape a click on which starts it, by its object id. |
| `amount` | number |  |  | An emphasis amount: degrees of a spin, a scale (1.5), a transparency. |
| `color` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |  | An emphasis colour. |
| `presetId` | integer |  |  |  |
| `presetSubtype` | integer |  |  |  |
| `after` | string |  |  | What happens after the animation. |
| `sound` | string, or integer |  |  | The `Media` object of the sound, by its object id. |
| `smoothStart` | number | fraction | required |  |
| `smoothEnd` | number | fraction | required |  |
| `bounceEnd` | number | fraction | required |  |
| `autoReverse` | boolean |  | required |  |

### `Chart`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `parts` | map | members `axes`, `blanksAs`, `bubbleScale`, `byRows`, `categories`, `categoryFormat`, `chartArea`, `colorScheme` and 41 more |  |

`Chart.parts` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `axes` | array of [`office.Chart.Axis`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxis) |  |  | Every axis, in full, when the file gives them. |
| `blanksAs` | string |  |  | How missing points are drawn: `gap`, `span` or `zero`. |
| `bubbleScale` | number | fraction |  |  |
| `byRows` | boolean |  | `false` | Its series are the source's rows. |
| `categories` | array of string |  | `[]` | The categories of a chart with inline data; always written. |
| `categoryFormat` | string |  |  | The number format of numeric categories. |
| `chartArea` | [`office.Chart.Area`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartarea) |  |  |  |
| `colorScheme` | [`office.Theme.ColorScheme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officethemecolorscheme) |  |  | The colours a theme override gives the chart. |
| `dataLabelPosition` | one of `bestFit`, `b`, `ctr`, `inBase`, `inEnd`, `l`, `outEnd`, `r`, `t` |  |  |  |
| `dataLabels` | boolean |  | `false` | The data labels show the values; always written. |
| `dataTable` | [`office.Chart.DataTable`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartdatatable) |  |  |  |
| `dropLines` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `firstSliceAngle` | number | degrees | `0` | Where a pie starts. |
| `gapWidth` | number | fraction |  | The gap between bars, a fraction of a bar's width. |
| `gridlines` | boolean |  | `false` | The value axis has major gridlines; always written. |
| `hiLowLines` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `holeSize` | number | fraction |  | A doughnut's hole. |
| `kept` | [`office.Chart.Kept`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkept) |  |  | The chart part as read; an editor or an agent never reads it. |
| `kind` | [`office.Chart.Kind`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkind) |  | `"column"` | The chart's type; always written. |
| `labels` | [`office.Chart.LabelFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartlabelformat) |  |  |  |
| `legend` | one of `top`, `bottom`, `left`, `right`, `topRight` |  |  | Where the legend is; left out: no legend. |
| `legendDeleted` | array of integer (≥ 0) |  |  | Legend entries deleted, by index. |
| `legendFormat` | [`office.Chart.ElementFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartelementformat) |  |  |  |
| `ofPie` | string |  |  | `pie` or `bar`: a pie of a pie or a bar of a pie. |
| `overlap` | number | fraction |  | Bar overlap, a fraction of a bar's width. |
| `palette` | string |  |  | The colour palette (`colorful1`). |
| `percentStacked` | boolean |  | `false` | Its stacked line and stacked area plots are stacked to 100%. |
| `plotArea` | [`office.Chart.Area`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartarea) |  |  |  |
| `radarStyle` | string |  |  | `standard`, `marker` or `filled`. |
| `roundedCorners` | boolean |  | `false` | The chart area has rounded corners. |
| `scatterStyle` | string |  |  | `marker`, `lineMarker`, `line`, `smooth`, `smoothMarker` or `none`. |
| `secondPieSize` | number | fraction |  |  |
| `series` | array of [`office.Chart.Series`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartseries) |  | `[]` | The series, in order; always written. |
| `seriesLines` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  |  |
| `source` | [`office.Chart.CellRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartcellref) |  |  | The range a chart made from cells came from. |
| `splitPos` | number |  |  |  |
| `splitType` | string |  |  | `auto`, `cust`, `percent`, `pos` or `val`. |
| `style` | integer (≥ 0, ≤ 4294967295) |  |  | The chart style, 1 to 48. |
| `text` | [`office.Chart.Text`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecharttext) |  |  | Every text's defaults. |
| `threeD` | boolean |  | `false` | Drawn in 3-D. |
| `title` | string |  |  | The title's text. |
| `titleFormat` | [`office.Chart.ElementFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartelementformat) |  |  |  |
| `upDownBars` | [`office.Chart.UpDownBars`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartupdownbars) |  |  |  |
| `varyColors` | boolean |  | `false` | Each point of a one-series chart takes its own colour. |
| `view3d` | [`office.Chart.View3d`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartview3d) |  |  |  |
| `xAxis` | [`office.Chart.AxisScale`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxisscale) |  |  |  |
| `xTitle` | string |  |  | The category axis title. |
| `yAxis` | [`office.Chart.AxisScale`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxisscale) |  |  |  |
| `yTitle` | string |  |  | The value axis title. |

### `Col`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `identity` | string |  | optional, read-only |
| `width` | number |  | "column width", ≥ 0, ≤ 2147483647 |

### `Comment`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `author` | string |  |  |
| `body` | text | plain text |  |
| `created` | string |  |  |
| `initials` | string |  | optional |
| `name` | string |  | optional |
| `props` | json | members `kept`, `kept.tz`, `x`, `y` | optional |

`Comment.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kept` | object: `modern`, `guid`, `authorGuid`, `userId`, `providerId`, `status`, `anchorXml`, `bodyXml` and 3 more |  |  | What a .pptx kept of the comment, written back unchanged. |
| `kept.tz` | integer (≥ -2147483648, ≤ 2147483647, multiple of 1) |  |  |  |
| `x` | number | points |  | A reply's position on the slide. |
| `y` | number | points |  | A reply's position on the slide. |

### `CommentThread`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `anchor` | json | [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor) |  |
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

tool id `layout:` + `identity`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `identity` | string |  | optional, read-only |
| `props` | json | members `name`, `kind`, `background`, `showMasterShapes`, `preserve`, `userDrawn`, `rawExt`, `tags` and 1 more | optional |
| `shapes` | list | `Shape` |  |

`Layout.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `kind` | one of `title`, `titleAndContent`, `sectionHeader`, `twoContent`, `comparison`, `titleOnly`, `blank`, `contentWithCaption`, `pictureWithCaption`, `titleAndVerticalText`, `verticalTitleAndText`, `custom` |  | required | The layout's type. |
| `background` | object tagged by `kind`: `fill`, `ref` |  |  | A background: a fill, or a reference to one of the theme's background styles. |
| `showMasterShapes` | boolean |  | required | The master's shapes show on it. |
| `preserve` | boolean |  | required | Kept in the file when no slide uses it. |
| `userDrawn` | boolean |  | `false` | Drawn by a person rather than generated. |
| `rawExt` | string |  |  | The layout's extension XML as read from a .pptx, written back unchanged. |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `hf` | string |  |  | The layout's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

### `Master`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `colorMap` | json | [`office.ColorMap`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolormap) | optional |
| `layouts` | list | `Layout` |  |
| `listStyles` | json | members `title`, `body`, `other` | optional |
| `props` | json | members `name`, `background`, `preserve`, `tags`, `hf` | optional |
| `rawExt` | string |  | optional, read-only |
| `shapes` | list | `Shape` |  |
| `theme` | json | [`office.Theme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetheme) | optional |

`Master.listStyles` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `title` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | The title placeholders' text. |
| `body` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | The body placeholders' text. |
| `other` | [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle) |  | required | Every other shape's text. |

`Master.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `background` | object tagged by `kind`: `fill`, `ref` |  |  | A background: a fill, or a reference to one of the theme's background styles. |
| `preserve` | boolean |  | required | Kept in the file when no slide uses it. |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `hf` | string |  |  | The master's header and footer switches (`p:hf`) as read from a .pptx, written back unchanged. |

### `Media`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `blob` | blob | [`kdm.AssetRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmassetref) | optional |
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
| `props` | json | [`office.Paragraph`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeparagraph); members `level` | optional |
| `text` | text | rich text (marks below) |  |

`Paragraph.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `level` | integer (≥ 0, ≤ 8, multiple of 1) |  | `0` |  |

`Paragraph.text` marks:

| Mark | Grows | Value | Unit |
| --- | --- | --- | --- |
| `altLang` | after | string |  |
| `anchor` | none | object: `splitTo`, `merge` |  |
| `baseline` | after | number | fraction |
| `bold` | after | boolean |  |
| `caps` | after | one of `none`, `small`, `all` |  |
| `color` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `dirty` | after | boolean |  |
| `effects` | after | [`office.Effects`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeeffects) |  |
| `fill` | after | [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill) |  |
| `font` | after | string |  |
| `fontCs` | after | string |  |
| `fontEa` | after | string |  |
| `fontSym` | after | string |  |
| `highlight` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `inline` | none | [`office.Paragraph.Run`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeparagraphrun) |  |
| `italic` | after | boolean |  |
| `kern` | after | number | points |
| `lang` | after | string |  |
| `link` | none | [`office.Hyperlink`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officehyperlink) |  |
| `noProof` | after | boolean |  |
| `outline` | after | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |
| `seg` | after | `1` |  |
| `size` | after | number | points |
| `smtClean` | after | boolean |  |
| `spacing` | after | number | points |
| `strike` | after | one of `none`, `single`, `double` |  |
| `underline` | after | boolean |  |
| `underlineColor` | after | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |
| `underlineStyle` | after | one of `words`, `dbl`, `heavy`, `dotted`, `dottedHeavy`, `dash`, `dashHeavy`, `dashLong`, `dashLongHeavy`, `dotDash`, `dotDashHeavy`, `dotDotDash` and 4 more |  |

### `Row`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `height` | number |  | "row height", ≥ 0, ≤ 2147483647 |
| `identity` | string |  | optional, read-only |

### `Section`

tool id `section:` + `identity`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `identity` | string |  | optional, read-only |
| `name` | string |  |  |
| `slides` | map | entries `*` |  |

`Section.slides` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | integer |  | required | A member slide, keyed by its object id: its place in the section, members read in order of place, then key. |

### `Shape`

tool id `shape:` + `key`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `address` | json | members `slide`, `number` | optional, read-only, position |
| `body` | ref | `TextBody` | optional, owns |
| `chart` | ref | `Chart` | optional, owns |
| `children` | list | `Shape` |  |
| `identity` | string |  | optional, read-only |
| `key` | string |  | optional, read-only |
| `kind` | enum | one of `shape`, `textBox`, `picture`, `group`, `connector`, `table`, `chart`, `media`, `ink`, `opaque` | optional |
| `look` | map | entries `geom`, `ph`, `fill`, `line`, `effects`, `style`, `hidden`, `locked` and 21 more |  |
| `media` | ref | `Media` | optional |
| `name` | string |  |  |
| `table` | ref | `Table` | optional, owns |
| `xfrm` | json | [`office.Xfrm`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officexfrm); members `x`, `y`, `w`, `h` | optional |

`Shape.address` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `slide` | integer |  | required | The id of the slide the shape is on, as a .pptx numbers it. |
| `number` | integer |  | required | The shape's number on that slide, as a .pptx numbers it. |

`Shape.look` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `geom` | [`office.Geom`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officegeom) |  | required | Its outline. |
| `ph` | object: `kind`, `idx`, `vertical`, `size`, `hasCustomPrompt` |  |  | The placeholder the shape is: it inherits its frame and formatting from the layout and master. |
| `fill` | [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill) |  |  | Left out: inherited. |
| `line` | [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline) |  |  | Left out: inherited. |
| `effects` | [`office.Effects`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeeffects) |  |  | Left out: inherited. |
| `style` | [`office.ShapeStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeshapestyle) |  |  |  |
| `hidden` | boolean |  | `false` |  |
| `locked` | boolean |  | `false` |  |
| `textBox` | boolean |  | `false` | Read as a text box though it is not a plain shape. |
| `descr` | string |  | `""` | Its alternative text. |
| `title` | string |  | `""` | Its alternative text's title. |
| `decorative` | boolean |  | `false` | Decorative: it needs no alternative text. |
| `click` | [`office.Hyperlink`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officehyperlink) |  |  | What a click on the shape does in a slide show. |
| `hover` | [`office.Hyperlink`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officehyperlink) |  |  | What hovering over the shape does in a slide show. |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `rawExt` | string |  |  | The shape's extension XML as read from a .pptx, written back unchanged. |
| `diagram` | object: `frame`, `parts`, `drawing`, `drawingRef`, `fingerprint` |  |  | The smart graphic a group was read from, kept as read. |
| `prompts` | object of string |  |  | A smart graphic node's prompt texts, by paragraph index (`"0"`), shown in its empty paragraphs. |
| `picture` | [`office.Picture`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepicture) |  |  | A picture's fill. |
| `child` | [`office.Xfrm`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officexfrm) |  |  | A group's child space. |
| `start` | object: `shape`, `site` |  |  | Where a connector starts. |
| `end` | object: `shape`, `site` |  |  | Where a connector ends. |
| `clip` | object: `media`, `video`, `poster`, `trimStartMs`, `trimEndMs`, `fadeInMs`, `fadeOutMs`, `volume` and 10 more |  |  | An audio or video clip. |
| `xml` | string |  |  | An object Kition does not model, its XML as read. |
| `preview` | string, or integer |  |  | The `Media` object of an opaque object's preview picture, by its object id. |
| `previewAdjust` | [`office.PictureAdjust`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepictureadjust) |  |  | Corrections of the preview picture. |
| `label` | string |  |  | What an opaque object is, as the editor names it. |
| `rels` | array of [`office.Picture.KeptRel`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepicturekeptrel) |  |  | The relationships an opaque object's XML names. |
| `*` |  |  | required | An ink layer's strokes are entries `stroke:<digest>:<n>`, each `{ "n": <order>, "stroke": <office.InkStroke> }`. |

`Shape.xfrm` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `x` | number (≥ -2147483647, ≤ 2147483647) | points | `0` |  |
| `y` | number (≥ -2147483647, ≤ 2147483647) | points | `0` |  |
| `w` | number (≥ 0, ≤ 2147483647) | points | `0` |  |
| `h` | number (≥ 0, ≤ 2147483647) | points | `0` |  |

### `Slide`

tool id `slide:` + `slideId`.

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `animations` | list | `Animation` |  |
| `background` | json | members `kind`, `fill`, `idx`, `color` | optional |
| `layout` | ref | `Layout` | optional |
| `notesBody` | ref | `TextBody` | optional, owns |
| `props` | json | members `name`, `hidden`, `showMasterShapes`, `tags`, `timing`, `notesPage`, `fileId` | optional |
| `rawExt` | string |  | optional, read-only |
| `shapes` | list | `Shape` |  |
| `slideId` | integer |  | optional, read-only, ≥ 256, ≤ 2147483647 |
| `transition` | json | members `kind`, `option`, `durationMs`, `advanceOnClick`, `advanceAfterMs`, `sound`, `raw` | optional |

`Slide.background` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | one of `fill`, `ref` |  | required | A fill, or a reference to one of the theme's background styles. |
| `fill` | [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill) |  |  | With `fill`. |
| `idx` | integer |  |  | With `ref`: the theme background style, 1001 to 1003. |
| `color` | [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor) |  |  | With `ref`: the colour the style is drawn with. |

`Slide.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `name` | string |  | required |  |
| `hidden` | boolean |  | required | Skipped in a slide show. |
| `showMasterShapes` | boolean |  | required | The layout's and master's shapes show on it. |
| `tags` | array of array of object: `name`, `value` |  |  | Customer data tag lists, each a list of name and value pairs in order, kept for the add-ins that wrote them. |
| `timing` | object: `xml`, `targets`, `digest` |  |  | The timing tree as read, written back while the animations are unchanged. |
| `notesPage` | string |  |  | The notes page while the notes are empty as read from a .pptx, written back unchanged. |
| `fileId` | integer (≥ 256, ≤ 2147483647, multiple of 1) |  |  | The slide's id in its file. |

`Slide.transition` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `kind` | string |  | required | The effect: `none`, `fade`, `push`, `wipe`, `morph`, …. |
| `option` | string |  | required | The effect's option, such as a direction (`l`, `r`, `u`, `d`). |
| `durationMs` | integer (≥ 0, ≤ 4294967295, multiple of 1) | milliseconds | required |  |
| `advanceOnClick` | boolean |  | required |  |
| `advanceAfterMs` | integer | milliseconds |  | Advances after this time. |
| `sound` | string, or integer |  |  | The `Media` object of the sound, by its object id. |
| `raw` | string |  |  | Transition XML Kition does not model as read from a .pptx, written back unchanged. |

### `Table`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `cells` | map | entries `*` | owns |
| `cols` | list | `Col` |  |
| `props` | json | members `style`, `firstRow`, `firstCol`, `lastRow`, `lastCol`, `bandRow`, `bandCol` | optional |
| `rows` | list | `Row` |  |

`Table.cells` entries:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `*` | object: `body`, `fill`, `borders`, `diagDown`, `diagUp`, `margins`, `anchor`, `gridSpan` and 4 more |  | required | A cell, keyed `<row object id>:<column object id>`. |

`Table.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `style` | string |  | required | The table style: a built-in style name or a .pptx style id. |
| `firstRow` | boolean |  | required |  |
| `firstCol` | boolean |  | required |  |
| `lastRow` | boolean |  | required |  |
| `lastCol` | boolean |  | required |  |
| `bandRow` | boolean |  | required |  |
| `bandCol` | boolean |  | required |  |

### `TextBody`

| Field | Kind | Value | Notes |
| --- | --- | --- | --- |
| `paragraphs` | list | `Paragraph` |  |
| `props` | json | [`office.TextBody`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbody); members `autofitSaved`, `autofitInput` | optional |

`TextBody.props` members:

| Member | Value | Unit | Default | Meaning |
| --- | --- | --- | --- | --- |
| `autofitSaved` | boolean |  |  | The shrink result (`fontScale`, `lineReduction`) is a saved layout result, valid until the text or the box is edited. |
| `autofitInput` | string |  |  | A digest of the layout inputs a shrink result was computed from; left out for one read from a file. |

## Shared types

The shared types this format stores, defined in kition-sdk:

- [`kdm.CommentAnchor`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#kdmcommentanchor)
- [`office.Chart`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechart)
- [`office.Chart.Area`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartarea)
- [`office.Chart.Axis`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxis)
- [`office.Chart.AxisScale`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartaxisscale)
- [`office.Chart.CellRef`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartcellref)
- [`office.Chart.DataTable`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartdatatable)
- [`office.Chart.ElementFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartelementformat)
- [`office.Chart.Kept`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkept)
- [`office.Chart.Kind`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartkind)
- [`office.Chart.LabelFormat`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartlabelformat)
- [`office.Chart.Series`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartseries)
- [`office.Chart.Text`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecharttext)
- [`office.Chart.UpDownBars`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartupdownbars)
- [`office.Chart.View3d`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officechartview3d)
- [`office.Color`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolor)
- [`office.ColorMap`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officecolormap)
- [`office.DocProps`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officedocprops)
- [`office.Effects`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeeffects)
- [`office.Fill`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officefill)
- [`office.Geom`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officegeom)
- [`office.Hyperlink`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officehyperlink)
- [`office.InkStroke`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeinkstroke)
- [`office.Line`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeline)
- [`office.Paragraph`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeparagraph)
- [`office.Paragraph.Run`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeparagraphrun)
- [`office.Picture`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepicture)
- [`office.Picture.KeptRel`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepicturekeptrel)
- [`office.PictureAdjust`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officepictureadjust)
- [`office.ShapeStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officeshapestyle)
- [`office.TextBody`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbody)
- [`office.TextBody.ListStyle`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetextbodyliststyle)
- [`office.Theme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officetheme)
- [`office.Theme.ColorScheme`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officethemecolorscheme)
- [`office.Xfrm`](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/shared-types.md#officexfrm)

## Not yet described

The schema does not yet describe 3 values (KitModel M31); their shape is the kit's code:

- `SlideFile.embeddedFontRels`
- `SlideFile.embeddedFonts`
- `SlideFile.keptParts`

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
    "l1": { "$type": "Layout", "identity": "977d5e14f08a5388b011e67a4915a1ce", "props": { "kind": "blank", "name": "Blank", "preserve": true, "showMasterShapes": true } },
    "s1": {
      "$type": "Slide",
      "layout": "l1",
      "props": { "fileId": 257, "hidden": false, "name": "", "showMasterShapes": true },
      "slideId": 257,
      "notesBody": "n1",
      "shapes": ["t1"]
    },
    "n1": { "$type": "TextBody", "props": {} },
    "t1": {
      "$type": "Shape",
      "kind": "textBox",
      "name": "TextBox 1",
      "key": "01a2492e18af71f489aad4e2c5cb53ed",
      "address": { "slide": 257, "number": 260 },
      "xfrm": { "x": 60, "y": 60, "w": 600, "h": 28.8 },
      "look": { "geom": { "preset": "rect", "adjust": {} } },
      "body": "b1"
    },
    "b1": { "$type": "TextBody", "props": { "anchor": "top", "autofit": "resize", "wrap": true }, "paragraphs": ["p1"] },
    "p1": { "$type": "Paragraph", "props": { "endProps": { "font": "Inter" } }, "text": [{ "insert": "Quarterly review", "attributes": { "font": "Inter" } }] }
  }
}
```

- `kdm`, `kit`, `docId`, `schemaVersion`: the KDM version, the kit, the document's id (the one
  `meta.json` names) and its minimum schema version.
- `objects`: every object by its id; `slide-file` is the root.
- The slide file's `props`: the slide and notes page sizes in points and the first slide's number;
  `masters` and `slides` list their objects in order.
- The master and its layout: names and switches; the slide names its layout by object id.
- The slide: `slideId` and `fileId` are its `.pptx` id (its tool id is `slide:257`), `notesBody`
  its notes, `shapes` its shapes from back to front.
- The text box: its `kind`, `name` and frame (points) are fields, its outline the `look` entry
  `geom`, `key` its persistent id (its tool id `shape:<key>`), `address` its `.pptx` number on the
  slide, `body` its text.
- The text body's `props` is its frame (`office.TextBody` without the paragraphs); the paragraph's
  `props` is the paragraph's properties (`endProps`: the properties of its end mark) and `text` its
  runs, the font a mark.
