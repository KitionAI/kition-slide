// Comments by hand: a person selects something on a slide and comments on exactly that, with the
// real mouse and keyboard (page.mouse, page.keyboard), as the rules H1-H10 of comments-by-hand
// say for a kit whose content is running text. Commands only read the state back for a check
// (`comment.list`, `comment.anchor`, `text.get`, `edit.copy`), run as the host; the person's
// actions are presses, drags and keys.
//
//   node tests/comments-by-hand.mjs <chromium|webkit> [--record <dir>]
//
// Without --record it is a test: every check must pass (exit status 1 otherwise). With --record it
// goes on after a failed check, takes a PNG of the 1440x900 page after each step into <dir>, and
// writes <dir>/result.json ({kit, browser, commit, steps: [{id, rule, title, status, note, shot}]}).
// A step is `missing` when the editor has no way at all to do it (no such entry, no such mark).
//
// On the comments test host (tests/comments/host.html, which keeps the KDM state and reopens the
// document as an editor, a commenter or a viewer), on the sample's first slide, whose title is
// "Northern Lights":
//  1 a drag over "Lights" selects it;
//  2 the selection's own button starts a comment: the words stay marked, the field quotes them;
//  3 a sentence is sent, the panel closed: the words are tinted, exactly them;
//  4 the tint's flag shows the thread beside it;
//  5 from another slide, the thread pressed in the panel brings back the slide, selects the words
//    and marks them stronger;
//  6 typing in the words widens the thread, deleting in them narrows it, typing before them moves
//    it; once all its words are gone it is on its shape (a pin), and once its shape is deleted it is
//    at a point on the slide (the kit's rule for .pptx);
//  7 a person who may only comment selects a shape with a press (a drag from it moves nothing),
//    selects words with a drag and comments on them in the same way;
//  8 saved and opened again, the threads, their places and their marks are the same;
//  9 each entry on its own (the panel's New, the shortcut, the context menu's row, the selection's
//    button) starts a comment quoting the selected words;
// 10 with nothing selected a comment goes where the person pressed on the slide; with a caret in
//    text and nothing selected, on the word at the caret;
// 11 after sending, and after Escape, the next key typed goes into the text;
// 12 a person who may only view sees the marks and opens a thread, and is offered no New Comment.
import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const recordAt = process.argv.indexOf('--record')
const record = recordAt > 0 ? process.argv[recordAt + 1] : null
if (record) mkdirSync(record, { recursive: true })

const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(8000)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))

// ---- steps and checks -------------------------------------------------------------------------

const steps = []
let failures = 0
/** The step under way: its checks' results. */
let current = null

/** A check of the step under way; `missing` says the editor has no way to do this at all. */
function check(name, ok, detail = '', { missing = false } = {}) {
  const passed = ok === true
  console.log(`${passed ? 'PASS' : missing ? 'MISSING' : 'FAIL'} [${current?.id ?? '-'}] ${name}${!passed && detail ? ` - ${detail}` : ''}`)
  if (!passed && current) current.failed.push({ name, missing, detail })
  return passed
}

/**
 * A check that needs what the installed SDK or Tessera does not have yet: said, and not counted
 * (`why` names what is missing).
 */
function skip(name, why) {
  console.log(`SKIP [${current?.id ?? '-'}] ${name} - ${why}`)
  current?.skipped.push(`${name}: ${why}`)
}

/**
 * With --record, a picture of the page now, while what the step claims is on screen, as
 * `<step id>-<what>.png`; `main` makes it the step's picture (else the picture at its end is).
 */
async function snap(what, main = false) {
  if (!record || !current) return
  const file = `${current.id}-${what}.png`
  await page.screenshot({ path: join(record, file) }).catch(() => undefined)
  current.shots.push(file)
  if (main) current.shot = file
}

/** Runs step `id`: `body` does what the person does and checks it; a picture of the page follows. */
async function step(id, rule, title, body) {
  current = { id, failed: [], skipped: [], shots: [], shot: null }
  try {
    await body()
  } catch (error) {
    check('the step ran to its end', false, error instanceof Error ? error.message.split('\n').slice(0, 6).join(' | ') : String(error))
  }
  const missing = current.failed.find((f) => f.missing)
  const shown = current.failed
  const status = shown.length === 0 ? 'pass' : missing ? 'missing' : 'fail'
  const first = missing ?? shown[0]
  const entry = { id, rule, title, status }
  if (first) entry.note = `${first.name}${first.detail ? ` (${String(first.detail).slice(0, 160)})` : ''}`
  else if (current.skipped.length) entry.note = `skipped: ${current.skipped.join('; ')}`
  if (record) {
    if (current.shot) entry.shot = current.shot
    else {
      entry.shot = `${id}.png`
      await page.screenshot({ path: join(record, entry.shot) }).catch(() => undefined)
    }
    if (current.shots.length) entry.shots = current.shots
  }
  if (current.failed.length) failures += 1
  steps.push(entry)
  current = null
}

// ---- the host, reads, and the person's input --------------------------------------------------

const until = async (test, tries = 50, gap = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await test().catch(() => false)) return true
    await page.waitForTimeout(gap)
  }
  return false
}
const wait = (ms) => page.waitForTimeout(ms)
/** Reads the editor's state through one of its commands, run as the host (no action of the person). */
const read = (name, params = {}) => page.evaluate(async ([c, p]) => (await window.commentsHost.connection.ai.run([{ command: c, params: p }], false, { origin: 'system' })).completed[0]?.result ?? null, [name, params])
const threads = async () => (await read('comment.list'))?.threads ?? []
const threadOf = async (id) => (await threads()).find((t) => t.id === id) ?? null
/** What the selection is as a comment's place: `{ids, page, range?, quote?}`. */
const selectionAnchor = () => read('comment.anchor')
const selectedText = async () => (await read('edit.copy'))?.text ?? ''
const inspected = async () => {
  const info = await page.evaluate(async () => window.commentsHost.connection.ai.inspect({ origin: 'system' }))
  return info.details ?? info.inspected ?? info
}
const editing = async () => (await inspected()).editingText === true
const currentSlide = async () => (await inspected()).slide

let kit = page.frameLocator('#kit')
const frame = () => page.frames().find((item) => item !== page.mainFrame())

async function open(role) {
  await page.evaluate((r) => window.commentsHost.reopen(r), role)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(1500)
  kit = page.frameLocator('#kit')
  await until(() => kit.getByTestId('kit-canvas-surface').isVisible())
  await page.waitForTimeout(500)
}

/** Slide point (x, y) on the page: the 960 x 540 slide is centred in the canvas. */
async function toScreen(x, y) {
  const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
  const zoom = Number(await kit.locator('.slides-canvas-view').getAttribute('data-zoom'))
  return { x: box.x + box.width / 2 + (x - 480) * zoom, y: box.y + box.height / 2 + (y - 270) * zoom }
}
async function click(x, y, options = {}) {
  const at = await toScreen(x, y)
  await page.mouse.click(at.x, at.y, options)
  await wait(300)
}
/** Presses at slide point `from`, moves to `to` in steps, lets go. */
async function drag(from, to) {
  const a = await toScreen(...from)
  const b = await toScreen(...to)
  await page.mouse.move(a.x, a.y)
  await page.mouse.down()
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 6 })
  await page.mouse.move(b.x, b.y, { steps: 6 })
  await wait(100)
  await page.mouse.up()
  await wait(400)
}
const press = async (key, ms = 200) => {
  await page.keyboard.press(key)
  await wait(ms)
}
/** Goes to slide `index` (from 0) by its thumbnail. */
async function goto(index) {
  await kit.getByTestId(`slides-slide-${index}`).click()
  await until(async () => (await currentSlide()) === index)
  await wait(300)
}
/** Leaves text and selection by a press on the slide's empty space (a commenter's keys reach no tool). */
async function deselectByClick() {
  await click(...EMPTY)
}
/** Leaves text and selection: Escape until nothing is selected. */
async function deselect() {
  for (let i = 0; i < 3; i += 1) await press('Escape', 120)
}

// The title of the sample's first slide is "Northern Lights", in one line across its box (slide
// points 120..840 by 88..276); "Lights" is its second word, from about x 530.
const TITLE_LINE = 215
const LIGHTS = [[532, TITLE_LINE], [760, TITLE_LINE]]
/** A place on the slide's empty space, away from its shapes. */
const EMPTY = [880, 500]

// ---- the comments' parts on the page ------------------------------------------------------------

const panel = () => kit.getByTestId('slides-comments-panel')
const composer = () => kit.getByTestId('slides-comments-panel-composer-input')
const composerOpen = () => composer().isVisible().catch(() => false)
/** The text of the new thread's place above its field (its label and its quote). */
const composerQuote = async () => (await kit.getByTestId('slides-comments-panel-new-thread').locator('.kui-comment-quote').textContent().catch(() => null)) ?? null
const marker = (id) => kit.getByTestId(`slides-comment-marker-${id}`)
const markerRects = (id) => kit.locator(`[data-testid^="slides-comment-marker-${id}-rect-"]`)
const markerFlag = (id) => kit.getByTestId(`slides-comment-marker-${id}-flag`)
const pending = () => kit.locator('[data-testid^="slides-comment-pending-rect-"]')
/** The comments panel shows or not, by the top bar's Comments button. */
async function showPanel(shown) {
  if ((await panel().isVisible().catch(() => false)) === shown) return
  await kit.getByTestId('slides-comments').click()
  await until(async () => (await panel().isVisible().catch(() => false)) === shown)
  await wait(200)
}
/** The rectangles of `locator`'s elements on the page. */
const boxes = (locator) => locator.evaluateAll((all) => all.map((each) => { const r = each.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height } }))
/** The page rectangle of slide points (x0, y0)..(x1, y1). */
async function pageRect(x0, y0, x1, y1) {
  const a = await toScreen(x0, y0)
  const b = await toScreen(x1, y1)
  return { x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y }
}
const within = (inner, outer, slack = 2) =>
  inner.x >= outer.x - slack && inner.y >= outer.y - slack && inner.x + inner.width <= outer.x + outer.width + slack && inner.y + inner.height <= outer.y + outer.height + slack
/** The frame's own offset on the page: the kit's elements are in its coordinates. */
async function frameOffset() {
  const box = await page.locator('#kit').boundingBox()
  return { x: box?.x ?? 0, y: box?.y ?? 0 }
}
/** `locator`'s element rectangles on the page (not in the frame's coordinates). */
async function pageBoxes(locator) {
  const offset = await frameOffset()
  return (await boxes(locator)).map((b) => ({ ...b, x: b.x + offset.x, y: b.y + offset.y }))
}

/** Whether the thread shown beside a mark (`popover`) leaves the words of thread `id` in view. */
async function clearOfWords(id, popover) {
  const thread = await popover.boundingBox()
  const words = await markerRects(id).evaluateAll((all) => all.map((each) => { const r = each.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height } }))
  if (!thread || !words.length) return true
  const offset = await frameOffset()
  return words.every((w) => {
    const x = w.x + offset.x, y = w.y + offset.y
    return x + w.width <= thread.x + 1 || x >= thread.x + thread.width - 1 || y + w.height <= thread.y + 1 || y >= thread.y + thread.height - 1
  })
}

/** Where a person presses a flag: inside its triangle (its top-left corner), not on the triangle's edge at its middle. */
const FLAG_SPOT = { x: 2, y: 3 }

/** The shortcut New Comment has in this kit (Cmd+Alt+M; Ctrl+Alt+M outside the Mac). */
async function newCommentKey() {
  const mac = await frame().evaluate(() => /Mac/.test(navigator.platform))
  await press(mac ? 'Meta+Alt+KeyM' : 'Control+Alt+KeyM', 400)
}
/** The selection's own comment button, when it has one. */
const miniComment = () => kit.getByTestId('slides-mini-comment')
/** Starts a comment from beside the selection: its button, else the context menu; answers how, or null. */
async function startBesideSelection(at) {
  if (await until(() => miniComment().isVisible(), 15)) {
    await miniComment().click()
    return 'button'
  }
  const where = await toScreen(...at)
  await page.mouse.click(where.x, where.y, { button: 'right' })
  await until(() => kit.getByTestId('slides-context-menu').isVisible(), 20)
  const row = kit.getByTestId('slides-cm-newComment')
  if (await row.isVisible().catch(() => false)) {
    await row.click()
    return 'menu'
  }
  await press('Escape')
  return null
}

/** Types `text` in the open composer and sends it; answers the new thread. */
async function send(text) {
  const before = new Set((await threads()).map((t) => t.id))
  await composer().click()
  await page.keyboard.type(text, { delay: 10 })
  await kit.getByTestId('slides-comments-panel-composer-send').click()
  let made = null
  await until(async () => (made = (await threads()).find((t) => !before.has(t.id))) != null)
  return made
}

// ---- the person's walk --------------------------------------------------------------------------

// The commit tested: KIT_COMMIT when the tree was copied without its history, else git's HEAD.
let commit = process.env.KIT_COMMIT ?? ''
if (!commit) {
  try {
    commit = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {}
}

/** What step 1 selected, step 3's thread, and the commenter's thread of step 7. */
let selected = null
let first = null
let theirs = null
/** The host's count of stored KDM states before the commenter sent their thread. */
let writesBefore = null
/** Step 10's thread on the word at the caret. */
let onWord = null

try {
  await page.goto(`${origin}/tests/comments/host.html?modes=classic`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await wait(1500)
  await until(() => kit.getByTestId('kit-canvas-surface').isVisible())
  await goto(0)

  await step('1-select', ['H1'], 'Drag over the word "Lights" of the first slide\'s title', async () => {
    await drag(...LIGHTS)
    selected = await selectionAnchor()
    check('the drag selects words of the title', (await editing()) && typeof selected?.quote === 'string' && selected.quote.trim() === 'Lights', JSON.stringify(selected))
    check('and only them', (await selectedText()).trim() === 'Lights', await selectedText())
  })

  await step('2-start', ['H3', 'H4'], 'Start a comment from beside the selected words (their button, else the context menu)', async () => {
    const how = await startBesideSelection(LIGHTS[0])
    check('the selection has a comment button or a New Comment row in its context menu', how !== null, '', { missing: true })
    if (!how) await newCommentKey()
    check('the comment field opens', await until(composerOpen))
    check('the field has the keyboard', await until(() => composer().evaluate((el) => el === document.activeElement)))
    const quote = await composerQuote()
    check('the field quotes the selected words', quote?.trim() === selected?.quote?.trim(), JSON.stringify(quote))
    const marks = await pageBoxes(pending())
    check('the words stay marked while the comment is written', marks.length > 0, '', { missing: true })
    if (marks.length) {
      const title = await pageRect(120, 88, 840, 276)
      check('the mark is on the title', marks.every((m) => within(m, title)), JSON.stringify(marks))
    }
  })

  await step('3-posted', ['H1', 'H5'], 'Type a sentence, send it, close the panel', async () => {
    if (!(await composerOpen())) await newCommentKey()
    first = await send('Is it Lights or lights?')
    check('the thread is made', first != null)
    check('on exactly the selected words', first?.anchor?.range != null && JSON.stringify(first.anchor.range) === JSON.stringify(selected?.range) && first.anchor.quote === selected?.quote, JSON.stringify(first?.anchor))
    await showPanel(false)
    await deselect()
    const rects = await pageBoxes(markerRects(first?.id))
    check('the words are tinted with the panel closed', rects.length > 0, '', { missing: true })
    if (rects.length) {
      const title = await pageRect(120, 88, 840, 276)
      const left = await toScreen(LIGHTS[0][0] - 12, TITLE_LINE)
      check('the tint covers those words only', rects.every((r) => within(r, title)) && rects[0].x >= left.x, JSON.stringify(rects))
    }
  })

  await step('4-mark-press', ['H6'], 'Press the mark of the thread', async () => {
    const flag = markerFlag(first?.id)
    const pin = marker(first?.id)
    const hasFlag = await flag.isVisible().catch(() => false)
    check('the commented words have a mark to press (a flag at their start)', hasFlag, '', { missing: true })
    await (hasFlag ? flag.click({ position: FLAG_SPOT }) : pin.click())
    const popover = kit.getByTestId(`slides-comment-marker-${first?.id}-popover`)
    check('the thread shows beside the mark', await until(() => popover.isVisible()))
    check('with its comment', ((await popover.textContent().catch(() => '')) ?? '').includes('Is it Lights or lights?'))
    await wait(600)
    check('and stays open, clear of the words', await popover.isVisible().catch(() => false) && await clearOfWords(first?.id, popover), JSON.stringify(await popover.boundingBox().catch(() => null)))
    await snap('thread', true)
    await press('Escape')
    await until(async () => !(await popover.isVisible().catch(() => false)), 20)
  })

  await step('5-panel-to-place', ['H7', 'H5'], 'Go to the second slide, then press the thread in the comments panel', async () => {
    await deselect()
    await goto(1)
    await showPanel(true)
    const card = panel().locator(`[data-testid="slides-comments-panel-thread"][data-thread="${first?.id}"]`)
    await card.getByTestId('slides-comments-panel-thread-body').first().click()
    check('the first slide is shown again', await until(async () => (await currentSlide()) === 0))
    const anchor = await until(async () => (await selectionAnchor())?.quote === first?.anchor?.quote)
    check('the commented words are selected', anchor, JSON.stringify(await selectionAnchor()))
    const selectedMark = await marker(first?.id).getAttribute('data-selected').catch(() => null)
    check('the mark is stronger', selectedMark != null, '', { missing: !(await markerRects(first?.id).count()) })
    await snap('place', true)
  })

  await step('6-edit-follows', ['H8'], 'Type inside the commented word, delete part of it, type before it; then replace all of it, then delete its shape', async () => {
    await showPanel(false)
    await deselect()
    const range = async () => (await threadOf(first?.id))?.anchor?.range ?? null
    const was = await range()
    const width = async () => (await pageBoxes(markerRects(first?.id))).reduce((sum, r) => sum + r.width, 0)
    const wasWidth = await width()
    // Into the word: a click on its middle ("Lig|hts" or near), then typing.
    await click(600, TITLE_LINE)
    check('a click in the commented word puts the caret there', await editing())
    await page.keyboard.type('XY', { delay: 20 })
    await wait(400)
    const widened = await range()
    check('typing in it widens the thread', widened && was && widened.start === was.start && widened.end === was.end + 2, JSON.stringify({ was, widened }))
    if (wasWidth > 0) check('and its mark', await until(async () => (await width()) > wasWidth + 4), String(await width()))
    const widenedWidth = await width()
    await snap('widened', true)
    for (let i = 0; i < 3; i += 1) await press('Backspace', 120)
    await wait(300)
    const narrowed = await range()
    check('deleting in it narrows the thread', narrowed && was && narrowed.start === was.start && narrowed.end === was.end - 1, JSON.stringify({ was, narrowed }))
    check('and its mark', await until(async () => (await width()) > 0 && (await width()) < widenedWidth - 4), String(await width()))
    await snap('narrowed')
    await press('Home')
    await page.keyboard.type('The ', { delay: 20 })
    await wait(400)
    const moved = await range()
    check('typing before it moves the thread', moved && narrowed && moved.start === narrowed.start + 4 && moved.end === narrowed.end + 4, JSON.stringify({ narrowed, moved }))
    await snap('moved')
    // All of its words go: the thread is on the title's shape, marked by a pin at its corner.
    const all = (await frame().evaluate(() => /Mac/.test(navigator.platform))) ? 'Meta+KeyA' : 'Control+KeyA'
    await press(all)
    await page.keyboard.type('Aurora borealis', { delay: 20 })
    await wait(500)
    const onShape = (await threadOf(first?.id))?.anchor
    check('once its words are gone the thread stays, on its shape', onShape != null && onShape.range == null && (onShape.ids?.length ?? 0) === 1, JSON.stringify(onShape))
    await deselect()
    check('marked by a pin on the shape', await until(async () => (await marker(first?.id).getAttribute('data-variant').catch(() => null)) === 'pin'))
    await snap('on-shape')
    // Its shape deleted: the thread stays on the slide at a point; undo brings the shape back.
    // A click in the title edits its text; Escape leaves the text with the title selected.
    await click(480, TITLE_LINE)
    await press('Escape', 300)
    await press('Delete', 500)
    const kept = await threadOf(first?.id)
    const onSlide = kept?.anchor
    const [slide1] = (await read('file.inspect')).slides.map((slide) => slide.id)
    check('once its shape is deleted the thread stays on the slide, at a point', onSlide?.point != null && onSlide.page === slide1, JSON.stringify(onSlide))
    check('and says that its shape is gone', kept?.orphaned === true && JSON.stringify(onSlide?.ids) === JSON.stringify(onShape?.ids), JSON.stringify(kept))
    check('still marked', await until(() => marker(first?.id).isVisible()))
    await snap('on-slide')
    const undo = (await frame().evaluate(() => /Mac/.test(navigator.platform))) ? 'Meta+KeyZ' : 'Control+KeyZ'
    await press(undo, 500)
    check('undo puts the shape and the thread back', ((await threadOf(first?.id))?.anchor?.ids?.length ?? 0) === 1, JSON.stringify((await threadOf(first?.id))?.anchor))
    await deselect()
  })

  await step('7-commenter', ['H9', 'H1', 'H3', 'H4', 'H5'], 'Reopen as a person who may only comment; press a shape and drag it, select words, start a comment beside them, send it', async () => {
    const saved = await page.evaluate(() => window.commentsHost.connection.save())
    check('the editor\'s work is saved', saved?.saved === true, JSON.stringify(saved))
    await open('commenter')
    await goto(0)
    // A press on a shape selects it, as anyone's does; a drag from it moves nothing.
    const shapes = (await read('slide.inspect', { index: 0, select: false }))?.shapes ?? []
    const box = shapes.find((shape) => shape.frame && !shape.text)?.frame ?? shapes[0]?.frame
    const target = shapes.find((shape) => shape.frame === box)
    if (box) {
      const edge = [box.x + Math.min(30, box.width / 2), box.y + Math.min(30, box.height / 2)]
      await click(...edge)
      const on = await selectionAnchor()
      check('a commenter\'s press selects a shape', (on?.ids ?? []).includes(target?.ref ?? String(target?.id)), JSON.stringify({ on, target: target?.ref ?? target?.id }))
      await drag(edge, [edge[0] + 60, edge[1] + 40])
      const after = (await read('slide.inspect', { index: 0, select: false }))?.shapes?.find((shape) => shape.id === target?.id)?.frame
      check('a commenter\'s drag moves nothing', JSON.stringify(after) === JSON.stringify(box), JSON.stringify({ box, after }))
    } else check('the first slide has a shape to press', false)
    await drag([380, TITLE_LINE], [200, TITLE_LINE])
    const anchor = await selectionAnchor()
    check('a commenter selects words by dragging over them', typeof anchor?.quote === 'string' && anchor.quote.length > 0, JSON.stringify(anchor))
    await snap('selected')
    // Every entry an editor has, the commenter has: the panel's New, the shortcut, the context
    // menu's row, each opening the field on the words; then the selection's button, to send.
    const words = [[380, TITLE_LINE], [200, TITLE_LINE]]
    const opens = async (how) => {
      const open = await until(composerOpen, 30)
      const quote = open ? await composerQuote() : null
      check(`${how}: the commenter's field opens quoting the words`, open && quote?.trim() === anchor?.quote?.trim(), JSON.stringify(quote))
      await press('Escape', 300)
      await showPanel(false)
      await deselectByClick()
      await drag(...words)
    }
    await showPanel(true)
    const newButton = kit.getByTestId('slides-comments-panel-new')
    if (check('the panel has New for a commenter', await newButton.isVisible().catch(() => false), '', { missing: true })) {
      await newButton.click()
      await opens('the panel\'s New')
    }
    await showPanel(false)
    await newCommentKey()
    await opens('the shortcut')
    const at = await toScreen(300, TITLE_LINE)
    await page.mouse.click(at.x, at.y, { button: 'right' })
    await until(() => kit.getByTestId('slides-context-menu').isVisible(), 20)
    await snap('menu')
    const row = kit.getByTestId('slides-cm-newComment')
    if (check('the context menu has New Comment for a commenter', await row.isVisible().catch(() => false), '', { missing: true })) {
      await row.click()
      await opens('the context menu')
    } else await press('Escape')
    const how = await startBesideSelection([300, TITLE_LINE])
    check('the selected words have a comment button for a commenter', how === 'button', String(how), { missing: true })
    if (!how) await newCommentKey()
    check('the comment field opens', await until(composerOpen))
    check('the field quotes the selected words', anchor?.quote != null && (await composerQuote())?.trim() === anchor.quote.trim(), JSON.stringify(await composerQuote()))
    await snap('field', true)
    writesBefore = await page.evaluate(() => window.commentsHost.kdmStateWrites)
    theirs = await composerOpen() ? await send('A commenter asks about this') : null
    check('the commenter\'s thread is made', theirs != null)
    check('the commenter\'s thread is on those words', theirs?.anchor?.quote != null && theirs.anchor.quote === anchor?.quote, JSON.stringify(theirs?.anchor))
    await showPanel(false)
    await deselectByClick()
    check('and they are tinted', await until(async () => (await markerRects(theirs?.id).count()) > 0), '', { missing: true })
    // Nothing else changed: the title is as the editor left it.
    check('a commenter changes nothing else', (await read('slide.inspect', { index: 0, select: false }))?.shapes?.[0]?.text === 'Aurora borealis')
  })

  await step('8-reopen', ['H5', 'H8'], 'Save, open again: the threads, their places and their marks', async () => {
    let before = (await threads()).map((t) => ({ id: t.id, anchor: t.anchor }))
    // The commenter saves: the document is read-only for them, so their comment lives in the
    // KDM state alone (UI-R7). An SDK that writes a commenter's KDM state (0.2.6 and later) has stored
    // it by now, under the file's stamp, and the reopening below takes it with the file unchanged;
    // one that keeps the KDM state only with a save of its file has not, and then the comment
    // cannot be kept.
    const saved = await page.evaluate(() => window.commentsHost.connection.save().catch((error) => ({ error: String(error?.message ?? error) })))
    const refused = saved?.saved !== true && /read-only/.test(saved?.error ?? '')
    const kdmStateKept = writesBefore != null && (await page.evaluate(() => window.commentsHost.kdmStateWrites)) > writesBefore
    if (refused && !kdmStateKept) {
      skip('the commenter\'s comment is kept', 'the installed SDK writes the KDM state only with a save of the file, which a commenter may not make')
      before = before.filter((t) => t.id !== theirs?.id)
      theirs = null
    } else if (!refused) check('the commenter\'s comment is saved', saved?.saved === true, JSON.stringify(saved))
    await open(null)
    await goto(0)
    const after = (await threads()).map((t) => ({ id: t.id, anchor: t.anchor }))
    check('the same threads in the same places', JSON.stringify(after) === JSON.stringify(before), JSON.stringify({ before, after }))
    check('the thread on the shape has its pin', await until(async () => (await marker(first?.id).getAttribute('data-variant').catch(() => null)) === 'pin'))
    if (theirs) check('the thread on words has its tint', await until(async () => (await markerRects(theirs?.id).count()) > 0), '', { missing: true })
  })

  await step('9-entries', ['H3', 'H4'], 'Each entry on its own: the panel\'s New, the shortcut, the context menu, the selection\'s button', async () => {
    const count = (await threads()).length
    const quoted = async (how, what) => {
      const open = await until(composerOpen, 30)
      const quote = open ? await composerQuote() : null
      const ok = check(`${how}: the field opens quoting the words`, open && quote?.trim() === 'Aurora', JSON.stringify(quote))
      await snap(what)
      await press('Escape', 300)
      await showPanel(false)
      return ok
    }
    const selectAurora = async () => {
      await deselect()
      await drag([200, TITLE_LINE], [440, TITLE_LINE])
      const anchor = await selectionAnchor()
      if (anchor?.quote !== 'Aurora') {
        // Where the drag ended in the word: Shift+Home from its end keeps the selection to the word.
        await press('Home')
        await page.keyboard.down('Shift')
        for (let i = 0; i < 6; i += 1) await press('ArrowRight', 30)
        await page.keyboard.up('Shift')
      }
    }
    // The panel's New.
    await selectAurora()
    await showPanel(true)
    const newButton = kit.getByTestId('slides-comments-panel-new')
    check('the panel has New', await newButton.isVisible().catch(() => false), '', { missing: true })
    if (await newButton.isVisible().catch(() => false)) {
      await newButton.click()
      await quoted('the panel\'s New', 'panel-new')
    }
    // The shortcut.
    await showPanel(false)
    await selectAurora()
    await newCommentKey()
    await quoted('the shortcut', 'shortcut')
    // The context menu's row.
    await selectAurora()
    const at = await toScreen(300, TITLE_LINE)
    await page.mouse.click(at.x, at.y, { button: 'right' })
    await until(() => kit.getByTestId('slides-context-menu').isVisible(), 20)
    await snap('menu', true)
    const row = kit.getByTestId('slides-cm-newComment')
    const hasRow = await row.isVisible().catch(() => false)
    check('the text\'s context menu has New Comment', hasRow, '', { missing: true })
    if (hasRow) {
      await row.click()
      await quoted('the context menu', 'menu-field')
    } else await press('Escape')
    // The selection's button.
    await selectAurora()
    const hasButton = await until(() => miniComment().isVisible(), 15)
    if (hasButton) await snap('bar')
    check('the selected words have a comment button', hasButton, '', { missing: true })
    if (hasButton) {
      await miniComment().click()
      await quoted('the selection\'s button', 'button')
    }
    check('no thread was made', (await threads()).length === count, JSON.stringify((await threads()).map((t) => t.id)))
  })

  await step('10-nothing', ['H2', 'H1'], 'Nothing selected: New Comment after pressing the empty slide, then with a caret in a word', async () => {
    await deselect()
    await click(...EMPTY)
    await newCommentKey()
    check('the field opens', await until(composerOpen))
    const atPoint = await send('Here on the slide')
    const point = atPoint?.anchor?.point
    check('the thread is where the person pressed', point != null && Math.abs(point.x - EMPTY[0]) < 4 && Math.abs(point.y - EMPTY[1]) < 4 && atPoint.anchor.ids == null, JSON.stringify(atPoint?.anchor))
    await showPanel(false)
    check('marked by a pin there', await until(() => marker(atPoint?.id).isVisible()))
    // A pin that can be dragged to another point still opens its thread when pressed.
    await marker(atPoint?.id).click()
    const pinThread = kit.getByTestId(`slides-comment-marker-${atPoint?.id}-popover`)
    check('pressing the pin shows its thread beside it', await until(() => pinThread.isVisible()))
    await wait(600)
    await snap('point')
    await press('Escape', 300)
    // A caret in "borealis", nothing selected: the word at the caret.
    await click(560, TITLE_LINE)
    await newCommentKey()
    check('the field quotes the word at the caret', ((await composerQuote()) ?? '').trim() === 'borealis', JSON.stringify(await composerQuote()))
    await snap('word', true)
    onWord = (await composerOpen()) ? await send('On the word') : null
    check('the thread is on the word at the caret', onWord?.anchor?.quote === 'borealis', JSON.stringify(onWord?.anchor))
    await showPanel(false)
    await deselect()
  })

  await step('11-keyboard', ['H10'], 'After sending, and after Escape, type on: the keys go into the text', async () => {
    const title = async () => (await read('slide.inspect', { index: 0, select: false }))?.shapes?.[0]?.text ?? ''
    await click(420, TITLE_LINE)
    await press('End')
    await newCommentKey()
    await send('Typed after')
    await page.keyboard.type('1', { delay: 20 })
    check('after sending, the next key goes into the text', await until(async () => (await title()).endsWith('1'), 20), await title())
    await snap('after-send')
    await newCommentKey()
    await until(composerOpen, 20)
    await press('Escape', 300)
    await page.keyboard.type('2', { delay: 20 })
    check('after Escape, the next key goes into the text', await until(async () => (await title()).endsWith('2'), 20), await title())
    await snap('after-escape', true)
    await showPanel(false)
    await deselect()
  })

  await step('12-viewer', ['H9', 'H6'], 'Reopen as a person who may only view: the marks, a thread opened, no New Comment', async () => {
    const saved = await page.evaluate(() => window.commentsHost.connection.save())
    check('saved', saved?.saved === true, JSON.stringify(saved))
    await open('viewer')
    await goto(0)
    // The thread on the word at the caret (step 10), else the one on the title's shape.
    const shown = onWord?.id ?? first?.id
    check('the viewer sees the marks', await until(async () => (await markerRects(shown).count()) > 0 || (await marker(shown).count()) > 0))
    const flag = markerFlag(shown)
    await ((await flag.isVisible().catch(() => false)) ? flag.click({ position: FLAG_SPOT }) : marker(shown).click())
    const opened = kit.getByTestId(`slides-comment-marker-${shown}-popover`)
    check('and opens a thread beside its mark', await until(() => opened.isVisible()))
    await wait(600)
    check('which stays open, clear of the words', await opened.isVisible().catch(() => false) && await clearOfWords(shown, opened), JSON.stringify(await opened.boundingBox().catch(() => null)))
    await snap('thread', true)
    await press('Escape')
    await kit.getByTestId('ribbon-tab-review').click().catch(() => undefined)
    check('the ribbon offers no New Comment', !(await kit.getByTestId('slides-new-comment').isEnabled().catch(() => false)))
    await newCommentKey()
    check('the shortcut opens no field', !(await composerOpen()))
    const where = await toScreen(300, TITLE_LINE)
    await page.mouse.click(where.x, where.y, { button: 'right' })
    await until(() => kit.getByTestId('slides-context-menu').isVisible(), 20)
    check('the context menu has no New Comment', (await kit.getByTestId('slides-cm-newComment').count()) === 0)
    await snap('menu')
    await press('Escape')
  })
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  if (record) writeFileSync(join(record, 'result.json'), `${JSON.stringify({ kit: 'slide', browser: which, commit, steps }, null, 2)}\n`)
  await browser.close()
  await server.close()
}
console.log(steps.map((s) => `${s.status.toUpperCase().padEnd(7)} ${s.id}${s.note ? ` - ${s.note}` : ''}`).join('\n'))
process.exit(failures ? 1 : 0)
