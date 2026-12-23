# Localization parity with PowerPoint

> **Compared with:** Microsoft PowerPoint

The engine's own strings (command labels, model enum display names) are English-only literals,
with no catalog and no language switch. Kition's own web editor, separately, ships a small
`en-US`/`zh-CN` catalog (`web/src/strings.ts`, `web/src/i18n/locales/`) and takes its language from the host (`host.init.locale`); the table below counts only
English for the engine's strings and does not reflect the editor's `zh-CN` catalog.
English is complete; slide-text script support is partly there.

## How the numbers are measured

- **UI strings:** ~1,000 user-visible strings: about 690 distinct capitalized literals in
  `crates/engine/engine/src/cmd` and `crates/engine/model/src` (including the command labels) and
  about 320 keys in the editor's `en-US` catalog (`web/src/strings.ts`,
  `web/src/i18n/locales/en-US/ribbon.json`). A catalog for the engine will refine the count; until
  then percentages are against this figure.
- **Script support** is about slide text (what users type and import), separately from the UI:
  bidi and shaping live in `crates/support/text` (UAX #9, HarfRust, UAX #14 line breaking).

## The twelve key languages

| Language | Code | UI strings translated | Dialogs / tooltips / help | Script support (slide text) | Native review | Status |
|---|---|---|---|---|---|---|
| English | en | ~1,000 / ~1,000 (100%) | yes / yes / no help | full | yes | **full** |
| Simplified Chinese (Mandarin) | zh-Hans | 0 (0%) | no | renders with Droid Sans Fallback, which the editor gives the engine at run time (asset policy excludes Noto CJK from builds); UAX #14 breaking; input methods compose in the SDK editor's text field (`TextSink`); no true vertical layout | no | none |
| Spanish | es | 0 (0%) | no | full (Latin) | no | none |
| Hindi | hi | 0 (0%) | no | Devanagari shaping through HarfRust, untested; no bundled Devanagari font | no | none |
| Arabic | ar | 0 (0%) | no | bidi, contextual shaping, kashida justification, RTL bullets and caret; **UI not mirrored**; browser export shows boxes | no | none |
| French | fr | 0 (0%) | no | full (Latin) | no | none |
| Portuguese | pt | 0 (0%) | no | full (Latin) | no | none |
| Indonesian | id | 0 (0%) | no | full (Latin) | no | none |
| Japanese | ja | 0 (0%) | no | renders with Droid Sans Fallback from kition-fonts (it covers Japanese); input methods compose in the SDK editor's text field; vertical text is rotated, not laid out vertically | no | none |
| German | de | 0 (0%) | no | full (Latin) | no | none |
| Korean | ko | 0 (0%) | no | renders with NanumGothic, Regular only in the editor, which gives it to the engine once a deck has Korean text; input methods compose in the SDK editor's text field | no | none |
| Vietnamese | vi | 0 (0%) | no | stacked diacritics through HarfRust | no | none |

Other languages shipped: **0**. Each language needs, once, a string catalog for the engine, a
language setting that follows the system, plural and number formatting, and an `xtask` check that
every key has a translation.

## Proofing languages

PowerPoint checks spelling in dozens of languages and lets each run carry a proofing language.
Kition Slide keeps `a:rPr/@lang` on round trip but its spelling check is a small English list of
common misspellings (`crates/engine/engine/src/cmd/review.rs`); its feature is `slide.review.proofing` in [gaps.md](../gaps.md).
