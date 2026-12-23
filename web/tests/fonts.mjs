// The fonts the editor serves its engine (src/fonts.ts), with the built engine and no browser:
//   node tests/fonts.mjs
// Every listed file is in the package with its licence; a deck of Latin and Chinese text never asks
// for the lazy ones; Korean text does, and once it has them it draws real glyphs, each syllable its
// own, not the missing-glyph box. Needs `pnpm engine`. Prints PASS or FAIL per step.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { FONTS, LAZY_FONTS } from '../src/fonts.ts'

const web = fileURLToPath(new URL('..', import.meta.url))
const fonts = path.join(web, 'public/fonts')
const engineDir = path.join(web, 'public/engine')
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

const absent = [...FONTS, ...LAZY_FONTS].filter((file) => !fs.existsSync(path.join(fonts, file)))
step('every served font is in the package', absent.length === 0, absent.join(', '))
step('Nanum Gothic is served lazily, with its licence', LAZY_FONTS.includes('NanumGothic-Regular.ttf') && fs.existsSync(path.join(fonts, 'nanum-gothic-OFL.txt')))

const engine = await import(pathToFileURL(path.join(engineDir, 'kition_slide_kit.js')).href)
await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_slide_kit_bg.wasm')) })
const give = (files) => files.reduce((faces, file) => faces + engine.addFont(fs.readFileSync(path.join(fonts, file))), 0)
give(FONTS)

/** A deck whose one text box says `text`. */
function deck(text) {
  const doc = engine.SlideDocument.create('Fonts.kslide', 0, 0)
  doc.execute('textBox.insert', JSON.stringify({ frame: { x: 80, y: 80, width: 600, height: 160 }, text }))
  return doc
}
const picture = (doc) => Buffer.from(doc.renderSlideClean(0, 960, 540))
// The editor's own drawing, which keeps a slide's picture between frames.
const canvas = (doc) => Buffer.from(doc.render(0, 0, 1, 960, 540))
const same = (a, b) => Buffer.compare(a, b) === 0

const latin = deck('Quarterly report \u4e2d\u6587')
picture(latin)
step('Latin and Chinese text asks for no more fonts', engine.wantsFonts() === false)

const [an, nyeong] = [deck('\uc548'), deck('\ub155')]
const boxes = [picture(an), picture(nyeong)]
const shown = canvas(an)
step('Korean text asks for them', engine.wantsFonts() === true)
step('... once', engine.wantsFonts() === false)
step('without them each syllable is the same box', same(boxes[0], boxes[1]))

const before = picture(latin)
step('the lazy fonts add faces', give(LAZY_FONTS) > 0)
const glyphs = [picture(an), picture(nyeong)]
step('with them each syllable is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], boxes[0]) && !same(glyphs[1], boxes[1]))
step('a slide drawn before is drawn again with them', !same(canvas(an), shown))
step('Latin and Chinese text looks as it did', same(picture(latin), before))
step('nothing is missing any more', engine.wantsFonts() === false)

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
