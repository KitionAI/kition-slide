# Changelog

## Unreleased

- Hosts can opt into a separate review of slides, shapes and points. Review markers appear
  on the canvas and thumbnails and follow slides when reordered. Host discussions stay with
  the host and do not travel with a saved or exported file. The presentation's own comments
  stay readable and unchanged. Slides with protected comments can be moved but cannot be
  cut or deleted.
- In the interactive editor, restoring the view after an agent or host reorders slides
  keeps the person on the same slide. The engine can still read snapshots saved without
  `slideId`. The headless kit keeps its current part by position.
- `kit.json` adds `extras.protectFileComments` to make file comments read-only for the session.

- Check inherited typography for editor formatting and enforce agent restrictions.
- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.

- `font.embed` embeds a TrueType or OpenType font from a workspace file or base64 data in the
  presentation: its text is drawn with it (also where the kit reads no system fonts), and a .pptx
  saved from it carries the font as an uncompressed Embedded OpenType part. Fonts a .pptx embeds
  uncompressed are drawn when it opens.

- Card type increases preserve title line counts and avoid short CJK endings in labels and bodies. Text layout keeps filename extensions together across cards, titles and table cells.

- Inserting text at the start of a title paragraph keeps its run formatting. Cards, flows and comparisons center measured rows between the heading and footer. Slide checks flag sparse cards and underfilled handmade layouts.

- Compose editable pages with Soundings and Linen themes, measured cards, native tables and connected flows. Slide checks report card fit, body alignment, footer placement and background consistency.

- Slide checks report readability, content density and repeated layouts. The agent guide includes a complete editable comparison slide.

- The open editor accepts guarded multi-step writes, preserves the inspected revision on handoff, and exposes command targeting annotations.
- Slide opens in Classic. Menus remains available from the display mode menu.

## 0.1.0

First public version.
