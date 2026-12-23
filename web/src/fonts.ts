/**
 * The font files the editor gives the engine, in this order. `scripts/build-engine.sh` copies them
 * from kition-fonts into the package's `fonts/`: the web build of the engine embeds only a Japanese
 * CJK face and Inter.
 */

/** Before a deck opens: Chinese, and the metric-compatible stand-ins for the fonts slides ask for. */
export const FONTS = [
  'DroidSansFallbackFull.ttf',
  'Carlito-Regular.ttf',
  'Carlito-Bold.ttf',
  'Carlito-Italic.ttf',
  'Carlito-BoldItalic.ttf',
  'Caladea-Regular.ttf',
  'Caladea-Bold.ttf',
  'Arimo-Variable.ttf',
  'Arimo-Italic-Variable.ttf',
  'Tinos-Regular.ttf',
  'Tinos-Bold.ttf',
  'Cousine-Regular.ttf',
  'Cousine-Bold.ttf',
]

/**
 * Once a deck's text has a character none of the engine's faces covers (the engine's `wantsFonts`):
 * Korean. After Droid Sans Fallback, so what that one draws stays as it is.
 */
export const LAZY_FONTS = ['NanumGothic-Regular.ttf']
