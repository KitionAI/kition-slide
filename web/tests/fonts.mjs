// The font files the engine asks for (`packageResources`), with the built engine and no browser:
//   node tests/fonts.mjs
// Every file the engine asks for is in public/resources with its licence; a deck of Latin text asks
// for its theme's font alone, one of Chinese text for the Chinese one too and never for the Korean one; Korean text does, and
// once it has it draws real glyphs, each syllable its own, not the missing-glyph box. Needs
// `pnpm engine`. Prints PASS or FAIL per step.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const web = fileURLToPath(new URL('..', import.meta.url))
const resources = path.join(web, 'public/resources')
const { files: locked } = JSON.parse(fs.readFileSync(path.join(web, '../resources.lock.json'), 'utf8'))
/** Where a file the lock lists is: in the folder of its kind, named by its content. */
const placeOf = (file) => path.join(resources, 'fonts', `${locked.find((entry) => entry.path === file)?.sha256}${path.extname(file)}`)
const engineDir = path.join(web, 'public/engine')
const LATIN = 'inter/Inter-Variable.ttf'
const CHINESE = 'droid-sans-fallback/DroidSansFallbackFull.ttf'
const KOREAN = 'nanum-gothic/NanumGothic-Regular.ttf'
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

/** An engine of its own: a file that could not be read is not asked for again. */
let copies = 0
async function newEngine() {
  const engine = await import(`${pathToFileURL(path.join(engineDir, 'kition_slide_kit.js')).href}?copy=${++copies}`)
  await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_slide_kit_bg.wasm')) })
  return engine
}
/** The font files the engine asks for, each `<group>/<file>`. */
const FONTS = 'fonts/'
const names = (paths) => JSON.parse(paths).map((file) => {
  if (!file.startsWith(FONTS)) throw new Error(`${file} is no font`)
  return file.slice(FONTS.length)
})
const wanted = (doc) => names(doc.packageResources())
/** Gives the engine what `doc` asks for, but `without`, which could not be read; answers what it asked for. */
function give(engine, doc, without = []) {
  const asked = []
  for (let files; (files = wanted(doc)).length; ) {
    for (const file of files) {
      asked.push(file)
      engine.SlideDocument.addPackageResource(FONTS + file, without.includes(file) ? new Uint8Array() : fs.readFileSync(placeOf(FONTS + file)))
    }
  }
  return asked
}

/** A deck whose one text box says `text`, in `fontFamily` when one is given. */
function deck(engine, text, fontFamily) {
  const doc = engine.SlideDocument.create('Fonts.kslide', 0, 0)
  doc.execute('textBox.insert', JSON.stringify({ frame: { x: 80, y: 80, width: 600, height: 160 }, text }))
  if (fontFamily) doc.execute('format.fontName', JSON.stringify({ fontFamily }))
  return doc
}
const picture = (doc) => Buffer.from(doc.renderSlideClean(0, 960, 540))
// The editor's own drawing, which keeps a slide's picture between frames.
const canvas = (doc) => Buffer.from(doc.render(0, 0, 1, 960, 540))
const same = (a, b) => Buffer.compare(a, b) === 0

const engine = await newEngine()
const families = ['Calibri', 'Cambria', 'Arial', 'Times New Roman', 'Courier New']
const served = new Set()
for (const doc of [...families.map((family) => deck(engine, 'Report', family)), deck(engine, '\u4e2d\u6587'), deck(engine, '\u3042', 'MS Gothic'), deck(engine, '\uc548')]) wanted(doc).forEach((file) => served.add(file))
const absent = [...served].filter((file) => !fs.existsSync(placeOf(FONTS + file)))
served.delete(LATIN)
step('every font asked for is there', served.size === families.length + 3 && absent.length === 0, [...served].join(', '))
const licences = [...served, LATIN].map((file) => locked.find((entry) => entry.path === FONTS + file)?.license?.text)
step('... with its licence', licences.every((file) => file && fs.existsSync(placeOf(file))))

const page = await newEngine()
const latin = deck(page, 'Quarterly report')
step("Latin text asks for the theme's font", give(page, latin).join() === LATIN)
picture(latin)
step('... and for no other', wanted(latin).length === 0)
const chinese = deck(page, 'Quarterly report \u4e2d\u6587')
step('Chinese text asks for one', give(page, chinese).join() === CHINESE)

const [an, nyeong] = [deck(page, '\uc548'), deck(page, '\ub155')]
const shown = canvas(an)
step('Korean text asks for the other', wanted(an).join() === KOREAN)
const without = await newEngine()
const boxes = ['\uc548', '\ub155'].map((text) => deck(without, text))
give(without, boxes[0], [KOREAN])
step('without it each syllable is the same box', same(picture(boxes[0]), picture(boxes[1])))

const before = [picture(latin), picture(chinese)]
step('... and no other', give(page, an).join() === KOREAN)
const glyphs = [picture(an), picture(nyeong)]
step('with it each syllable is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], picture(boxes[0])) && !same(glyphs[1], picture(boxes[1])))
step('a slide drawn before is drawn again with it', !same(canvas(an), shown))
step('Latin and Chinese text looks as it did', same(picture(latin), before[0]) && same(picture(chinese), before[1]))
step('nothing is missing any more', [latin, chinese, an, nyeong].every((doc) => wanted(doc).length === 0))

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
