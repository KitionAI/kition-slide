// The first ten minutes: one segment per thing a person used to another slide editor does after
// opening the editor, in that order, with a
// person's mouse and keys only. The deck opened in the first segment is the one the others work in,
// and the last one saves it. What changed is read back from the engine; setup that is no person's
// action (a fresh slide, shapes to work on) goes through the development host's connection, run as the host.
// node tests/hand/first-ten-minutes.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { open, segments } from './harness.mjs'

const near = (a, b, within) => Math.abs(a - b) <= within
const press = async (e, key, ms = 300) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
const undo = (e) => press(e, 'ControlOrMeta+z', 400)
/** The deck the person opens in the first segment and saves in the last. */
const DECK = 'Valley.pptx'

/** A new slide of `layout` at 1 (made current) with `shapes` on it, nothing selected; answers their ids. */
async function fresh(e, shapes = [], layout = 'blank') {
  await e.setUp([{ command: 'slide.new', params: { layout, at: 2 } }])
  await e.goto(1)
  const ids = []
  for (const { textBox, table, ...shape } of shapes) ids.push((await e.ask(table ? 'table.insert' : textBox ? 'textBox.insert' : 'shape.insert', shape))?.id)
  await e.click(930, 20)
  await e.until(async () => (await e.state()).selected === 0)
  return ids
}
const shapesOn = async (e) => (await e.ask('slide.inspect', { index: (await e.state()).slide, select: false }))?.shapes ?? []
const added = async (e, before) => (await shapesOn(e)).filter((shape) => !before.some((old) => old.id === shape.id))
const boxOf = async (e, id) => {
  const frame = (await e.ask('shape.inspect', { id }))?.shape?.frame
  return frame ? { ...frame, rotation: frame.rotation ?? 0 } : frame
}
const textOf = async (e, id) => (await e.ask('text.get', { id }))?.text
const textBecomes = async (e, id, want) => (await e.until(async () => (await textOf(e, id)) === want, 40)) && want
const scale = async (e) => (await e.zoom()) / 100
const titles = async (e) => ((await e.ask('file.inspect'))?.slides ?? []).map((slide) => slide.title)

/** Presses at slide point `from`, moves to slide point `to` in steps with `keys` held, releases. */
async function drag(e, from, to, { keys = [], during } = {}) {
  const [a, b] = [await e.toScreen(...from), await e.toScreen(...to)]
  await e.page.mouse.move(a.x, a.y)
  for (const key of keys) await e.page.keyboard.down(key)
  await e.page.mouse.down()
  for (let step = 1; step <= 10; step += 1) await e.page.mouse.move(a.x + ((b.x - a.x) * step) / 10, a.y + ((b.y - a.y) * step) / 10)
  await e.wait(150)
  if (during) await during()
  await e.page.mouse.up()
  for (const key of keys) await e.page.keyboard.up(key)
  await e.wait(400)
}
/** Presses at page point `a`, moves to page point `b` in steps, releases. */
async function dragPage(e, a, b, { keys = [] } = {}) {
  await e.page.mouse.move(a.x, a.y)
  for (const key of keys) await e.page.keyboard.down(key)
  await e.page.mouse.down()
  for (let step = 1; step <= 10; step += 1) await e.page.mouse.move(a.x + ((b.x - a.x) * step) / 10, a.y + ((b.y - a.y) * step) / 10)
  await e.wait(150)
  await e.page.mouse.up()
  for (const key of keys) await e.page.keyboard.up(key)
  await e.wait(400)
}
async function shiftClick(e, x, y) {
  await e.page.keyboard.down('Shift')
  await e.click(x, y)
  await e.page.keyboard.up('Shift')
}
async function select(e, x, y, count = 1) {
  await e.click(x, y)
  assert(await e.until(async () => (await e.state()).selected === count), `selected by a click at ${x}, ${y}`)
  await e.wait(200)
}

/** The resize handles (white circles) and the rotation handle (a grey circle) drawn, in page points. */
async function handlesDrawn(e) {
  const box = await e.surface()
  const resize = []
  let rotate = null
  let path = null
  for (const op of await e.drawn()) {
    if (op.op === 'begin') path = { arcs: [], fill: null }
    else if (!path) continue
    else if (op.op === 'arc') path.arcs.push(op)
    else if (op.op === 'fill') path.fill = op.style
    else if (op.op === 'stroke') {
      const arc = path.arcs.length === 1 ? path.arcs[0] : null
      if (arc && near(arc.r, 4.5, 0.01) && path.fill === '#ffffff') resize.push({ x: box.x + arc.at[0], y: box.y + arc.at[1] })
      else if (arc && arc.r > 5 && path.fill && path.fill !== '#ffffff') rotate = { x: box.x + arc.at[0], y: box.y + arc.at[1] }
      path = null
    }
  }
  return { resize, rotate }
}

/** Opens the Shapes gallery on the tab shown (after `tab`, when given); answers it. */
async function gallery(e, tab = null) {
  if (tab) {
    await e.kit.getByTestId(`ribbon-tab-${tab}`).click()
    await e.wait(250)
  }
  await e.kit.locator('[data-testid="slides-shapes"]:visible').first().click()
  const menu = e.kit.getByTestId('slides-shape-gallery')
  await menu.waitFor()
  return menu
}
const activeTab = (e) => e.kit.locator('.kui-ribbon-tab[aria-selected="true"]').getAttribute('data-tab')
const statusText = (e) => e.kit.locator('.kui-status-bar').innerText()
const showing = (e) => e.kit.getByTestId('slides-show').isVisible().catch(() => false)
const shown = async (e) => ((await showing(e)) ? e.kit.getByTestId('slides-show').getAttribute('data-slide') : null)

/** A picture the test draws (an 8 × 6 px PNG), as base64. */
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAgAAAAGCAIAAABxZ0isAAAAEUlEQVR4nGM4EaCBFTEMpAQAs5U8AfXQ54MAAAAASUVORK5CYII='

const list = [
  // 1. Open a .pptx: the host's chooser opens it on its first slide, fitted, with the keyboard on the slide.
  ['s01-open-pptx', async (e) => {
    const bytes = (await e.ask('file.saveBytes', { format: 'pptx' }))?.data
    assert(bytes, 'the engine wrote a .pptx to open')
    const path = join(mkdtempSync(join(tmpdir(), 'slide-hand-')), DECK)
    writeFileSync(path, Buffer.from(bytes, 'base64'))
    await e.page.evaluate(() => { document.getElementById('status').textContent = 'opening…' })
    await e.page.setInputFiles('#file', path)
    await e.page.waitForFunction((name) => document.getElementById('status')?.textContent?.includes(`${name} open in `), DECK, { timeout: 60_000 })
    assert(await e.until(() => e.kit.getByTestId('slides-cmd-slide.new').isEnabled(), 100), 'the editor is ready')
    await e.wait(800)
    assert.deepEqual(await e.state(), { slide: 0, slides: 2, selected: 0, editing: false }, 'on the first of its two slides')
    const opened = await e.zoom()
    await e.fitButton()
    await e.wait(300)
    assert.equal(await e.zoom(), opened, 'it opens fitted (the Fit button changes nothing)')
    await press(e, 'PageDown')
    assert(await e.until(async () => (await e.state()).slide === 1), 'the keyboard is on the slide from the start')
    await press(e, 'PageUp')
  }],
  // 2. See where one is: the thumbnails and the status bar's slide counter.
  ['s02-where-am-i', async (e) => {
    assert.equal(await e.kit.locator('.slides-slide').count(), 2, 'a thumbnail per slide')
    assert.equal(await e.kit.locator('.slides-slide[data-selected="true"]').count(), 1, 'the current one marked')
    assert.match(await statusText(e), /Slide 1 of 2/, 'the status bar counts the slides')
  }],
  // 3. A click on a thumbnail, a wheel notch on the fitted slide, Page Down and the arrows change slides (W-L, A8).
  ['s03-change-slides', async (e) => {
    await e.kit.getByTestId('slides-slide-1').click()
    assert(await e.until(async () => (await e.state()).slide === 1), 'a thumbnail click')
    const box = await e.surface()
    await e.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await e.page.mouse.wheel(0, -100)
    assert(await e.until(async () => (await e.state()).slide === 0), 'one wheel notch up: the slide before')
    // A notch turns one page at most every 350 ms (useSlideWheel.ts), so a fast wheel turns one page.
    await e.wait(500)
    await e.page.mouse.wheel(0, 100)
    assert(await e.until(async () => (await e.state()).slide === 1), 'one notch down: the next')
    await e.click(930, 20)
    await press(e, 'ArrowLeft')
    assert(await e.until(async () => (await e.state()).slide === 0), 'with nothing selected the arrows change slides')
  }],
  // 4. A click in a title placeholder puts the caret there; typing fills it.
  ['s04-title-placeholder', async (e) => {
    await fresh(e, [], 'titleAndContent')
    const title = (await shapesOn(e)).find((shape) => shape.placeholder === 'title')
    assert(title, 'an empty title placeholder')
    await e.click(title.frame.x + title.frame.width / 2, title.frame.y + title.frame.height / 2)
    assert((await e.state()).editing, 'one click: the caret')
    await e.page.keyboard.type('Valley Walk')
    assert.equal(await textBecomes(e, title.id, 'Valley Walk'), 'Valley Walk')
  }],
  // 5. A shape's words: one click puts the caret where it was clicked; Enter selects all;
  // typing on the selected shape goes on where its caret last was, the words kept.
  ['s05-shape-text', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 200, y: 150, width: 400, height: 160 }, text: 'Back' }])
    await e.click(400, 230)
    await e.wait(300)
    assert((await e.state()).editing, 'one click on the words edits them')
    await press(e, 'End')
    await e.page.keyboard.type('er')
    assert.equal(await textBecomes(e, id, 'Backer'), 'Backer')
    await press(e, 'Escape')
    assert.equal((await e.state()).selected, 1, 'Escape keeps the shape selected')
    await e.page.keyboard.type('s')
    assert.equal(await textBecomes(e, id, 'Backers'), 'Backers', 'typing on the selected shape goes on at its caret')
    await press(e, 'Escape')
    await press(e, 'Enter')
    assert.equal((await e.inspected()).textSelected, true, 'Enter edits with all the text selected')
    await e.page.keyboard.type('Front')
    assert.equal(await textBecomes(e, id, 'Front'), 'Front')
  }],
  // 6. Escape leaves the text with the shape selected, Escape again lets it go; a click on the empty slide too.
  ['s06-leave-text', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 200, y: 150, width: 400, height: 160 }, text: 'Words' }])
    await e.click(400, 230)
    assert((await e.state()).editing)
    await press(e, 'Escape')
    assert.deepEqual([(await e.state()).editing, (await e.state()).selected], [false, 1], 'the first Escape: out of the text, the shape selected')
    await press(e, 'Escape')
    assert.equal((await e.state()).selected, 0, 'the second: nothing selected')
    await e.click(400, 230)
    await e.click(850, 480)
    assert.deepEqual([(await e.state()).editing, (await e.state()).selected], [false, 0], 'a click on the empty slide leaves the text and the shape')
    assert.equal(await textOf(e, id), 'Words')
  }],
  // 7. A text box where it is wanted: the Text Box tool's click makes a 320 pt box there, typed in at once.
  ['s07-text-box', async (e) => {
    await fresh(e)
    const before = await shapesOn(e)
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.kit.getByTestId('slides-insert-textBox').click()
    await e.click(120, 380)
    assert((await e.state()).editing, 'typing at once')
    await e.page.keyboard.type('Meet at the bridge')
    await e.wait(300)
    const [box] = await added(e, before)
    assert(box && box.kind === 'textBox', 'a text box')
    // The slide point is found from the zoom shown (a whole percent): within 1.5 pt.
    assert(near(box.frame.x, 120, 1.5) && near(box.frame.y, 380, 1.5) && box.frame.width === 320, `at the click, exactly 320 pt wide (${JSON.stringify(box.frame)})`)
    await press(e, 'Escape')
    await press(e, 'Escape')
  }],
  // 8. A rectangle from the gallery is dragged out; Shift makes a square; then the tool is Select.
  ['s08-draw-rectangle', async (e) => {
    await fresh(e)
    let before = await shapesOn(e)
    await (await gallery(e, 'insert')).getByTestId('slides-shape-rect').click()
    await drag(e, [100, 100], [300, 220])
    const [rect] = await added(e, before)
    assert(rect && [100, 100, 200, 120].every((want, index) => near([rect.frame.x, rect.frame.y, rect.frame.width, rect.frame.height][index], want, 1.5)), `as large as the drag (${JSON.stringify(rect?.frame)})`)
    assert.equal((await e.state()).selected, 1, 'the new rectangle selected')
    before = await shapesOn(e)
    await (await gallery(e)).getByTestId('slides-shape-rect').click()
    await drag(e, [400, 100], [560, 200], { keys: ['Shift'] })
    const [square] = await added(e, before)
    assert(square && near(square.frame.width, square.frame.height, 0.5), `Shift: a square (${JSON.stringify(square?.frame)})`)
    before = await shapesOn(e)
    await drag(e, [700, 380], [800, 460])
    assert.equal((await added(e, before)).length, 0, 'the tool is Select again')
  }],
  // 9. Several of the same shape: Lock Drawing Mode from the gallery's right-click, Escape ends it.
  ['s09-lock-drawing', async (e) => {
    await fresh(e)
    let before = await shapesOn(e)
    const menu = await gallery(e, 'insert')
    await menu.getByTestId('slides-shape-rect').click({ button: 'right' })
    await e.kit.getByTestId('slides-shape-lock').click()
    await e.wait(250)
    for (const x of [100, 300, 500]) await drag(e, [x, 120], [x + 120, 200])
    assert.equal((await added(e, before)).length, 3, 'three rectangles, one after another')
    await press(e, 'Escape')
    before = await shapesOn(e)
    await e.click(930, 20)
    await drag(e, [100, 380], [200, 450])
    assert.equal((await added(e, before)).length, 0, 'Escape put the tool down')
  }],
  // 10. Press and drag an object away: it follows the pointer, one undo step.
  ['s10-drag-object', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 200, y: 150, width: 200, height: 120 } }])
    const before = await boxOf(e, id)
    await drag(e, [300, 210], [450, 300])
    const after = await boxOf(e, id)
    assert(near(after.x - before.x, 150, 6) && near(after.y - before.y, 90, 6), `it went with the pointer (${after.x - before.x}, ${after.y - before.y})`)
    assert.equal((await e.state()).selected, 1, 'and is selected')
    await undo(e)
    assert.deepEqual(await boxOf(e, id), before, 'one Cmd+Z puts it back')
  }],
  // 11. A dragged object snaps to another's centre and the smart guide is drawn while it is near.
  ['s11-smart-guides', async (e) => {
    const [a, b] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 80, height: 60 } }, { preset: 'rect', frame: { x: 400, y: 320, width: 100, height: 50 } }])
    const s = await scale(e)
    let guide = false
    await drag(e, [120, 110], [120 + 308, 110], {
      during: async () => {
        const box = await e.surface()
        const want = (await e.toScreen(450, 0)).x - box.x
        const ops = await e.drawn()
        guide = ops.some((op, index) => op.op === 'move' && ops[index + 1]?.op === 'line' && near(op.at[0], want, 1.5) && near(ops[index + 1].at[0], want, 1.5) && Math.abs(ops[index + 1].at[1] - op.at[1]) > 20 * s)
      },
    })
    assert(guide, 'the centre guide is drawn during the drag')
    const moved = await boxOf(e, a)
    assert(near(moved.x + moved.width / 2, 450, 0.01), `the centres line up (${moved.x + moved.width / 2})`)
    assert.equal((await boxOf(e, b)).x, 400)
  }],
  // 12. A corner handle resizes; Shift keeps the proportions; one undo step.
  ['s12-resize-keep-ratio', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 330, y: 200, width: 200, height: 100 } }])
    await select(e, 430, 250)
    const before = await boxOf(e, id)
    const { resize } = await handlesDrawn(e)
    assert.equal(resize.length, 8, 'eight round handles drawn')
    const corner = resize.reduce((a, b) => (b.x + b.y > a.x + a.y ? b : a))
    await dragPage(e, corner, { x: corner.x + 80, y: corner.y + 12 }, { keys: ['Shift'] })
    const after = await boxOf(e, id)
    assert(after.width > before.width + 30 && near(after.width / after.height, 2, 0.05), `Shift keeps 2 : 1 (${after.width} × ${after.height})`)
    await undo(e)
    assert.deepEqual(await boxOf(e, id), before, 'one undo step')
  }],
  // 13. The rotation handle above the shape turns it; Shift in 15° steps.
  ['s13-rotate', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 330, y: 200, width: 300, height: 140 } }])
    await select(e, 480, 270)
    const middle = await e.toScreen(480, 270)
    const { rotate } = await handlesDrawn(e)
    assert(rotate, 'a rotation handle drawn')
    const r = middle.y - rotate.y
    const turn = (deg) => ({ x: middle.x + r * Math.sin((deg * Math.PI) / 180), y: middle.y - r * Math.cos((deg * Math.PI) / 180) })
    await dragPage(e, rotate, turn(37), { keys: ['Shift'] })
    assert.equal((await boxOf(e, id)).rotation, 30, 'Shift: a 15° step')
    await undo(e)
    await e.wait(200)
    await dragPage(e, rotate, turn(23.4))
    const free = (await boxOf(e, id)).rotation
    assert(Number.isInteger(free) && near(free, 23, 2), `a free turn lands on a whole degree (${free}°)`)
  }],
  // 14. Arrow keys nudge: one grid step (6 pt), Cmd+arrow 10 pt; a held key is one undo step.
  ['s14-nudge', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 102, y: 102, width: 160, height: 100 } }])
    await select(e, 120, 120)
    const x0 = (await boxOf(e, id)).x
    await press(e, 'ArrowRight')
    assert.equal((await boxOf(e, id)).x - x0, 6, 'an arrow: one grid step')
    await press(e, 'ControlOrMeta+ArrowRight')
    assert.equal((await boxOf(e, id)).x - x0, 16, 'Cmd+arrow: 10 pt more')
    for (let index = 0; index < 4; index += 1) await press(e, 'ArrowDown', 120)
    const y = (await boxOf(e, id)).y
    await undo(e)
    assert.equal((await boxOf(e, id)).y, y - 24, 'the arrows pressed in a row are one step')
  }],
  // 15. Several objects: Shift+click and Cmd+click add, a marquee, Cmd+A.
  ['s15-select-several', async (e) => {
    await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 150, width: 120, height: 100 } }, { preset: 'ellipse', frame: { x: 400, y: 150, width: 120, height: 100 } }, { preset: 'rect', frame: { x: 700, y: 150, width: 120, height: 100 } }])
    await select(e, 160, 200)
    await shiftClick(e, 460, 200)
    assert.equal((await e.state()).selected, 2, 'Shift+click adds')
    // Cmd+click, the Mac's key: Meta on every platform the test runs on. Ctrl+click on
    // Windows and Linux is not taken as Cmd in pointer gestures yet (docs/gaps.md).
    await e.page.keyboard.down('Meta')
    await e.click(760, 200)
    await e.page.keyboard.up('Meta')
    assert.equal((await e.state()).selected, 3, 'Cmd+click adds')
    await e.click(930, 20)
    await drag(e, [60, 100], [560, 300])
    assert.equal((await e.state()).selected, 2, 'a marquee takes the two it covers')
    await e.click(930, 20)
    await press(e, 'ControlOrMeta+a')
    assert.equal((await e.state()).selected, 3, 'Cmd+A takes them all')
  }],
  // 16. Align, distribute, group: the align bar over several objects, Home › Arrange, Cmd+G.
  ['s16-align-group', async (e) => {
    const ids = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 120, height: 80 } }, { preset: 'rect', frame: { x: 300, y: 160, width: 120, height: 80 } }, { preset: 'rect', frame: { x: 620, y: 220, width: 120, height: 80 } }])
    await press(e, 'ControlOrMeta+a')
    const bar = e.kit.getByTestId('slides-align-bar')
    assert(await e.until(() => bar.isVisible()), 'the align bar comes up over them')
    await e.kit.getByTestId('slides-align-bar-top').click()
    assert(await e.until(async () => new Set((await Promise.all(ids.map((id) => boxOf(e, id)))).map((box) => box.y)).size === 1), 'Align Top: one click')
    await e.kit.getByTestId('slides-align-bar-distribute-horizontal').click()
    await e.wait(400)
    const xs = (await Promise.all(ids.map((id) => boxOf(e, id)))).map((box) => box.x)
    assert(near(xs[1] - (xs[0] + 120), xs[2] - (xs[1] + 120), 0.5), `Distribute: equal gaps (${xs})`)
    await press(e, 'ControlOrMeta+g', 500)
    assert(await e.until(async () => (await shapesOn(e)).length === 1), 'Cmd+G groups them')
    await press(e, 'ControlOrMeta+Shift+g', 500)
    assert(await e.until(async () => (await shapesOn(e)).length === 3), 'Cmd+Shift+G ungroups')
  }],
  // 17. A copy: Cmd+D 10 pt across and down, Alt+drag a copy to the pointer.
  ['s17-duplicate', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 102, y: 102, width: 160, height: 100 } }])
    await select(e, 120, 120)
    await press(e, 'ControlOrMeta+d', 500)
    let shapes = await shapesOn(e)
    assert.equal(shapes.length, 2, 'Cmd+D: a copy')
    assert.deepEqual([shapes[1].frame.x, shapes[1].frame.y], [112, 112], '10 pt across and down')
    await e.click(930, 20)
    await drag(e, [130, 190], [530, 190], { keys: ['Alt'] })
    shapes = await shapesOn(e)
    assert.equal(shapes.length, 3, 'Alt+drag: another copy')
    assert.deepEqual((await boxOf(e, id)).x, 102, 'the original stays')
  }],
  // 18. Cmd+C, Cmd+V: 10 pt across and down on the same slide, in place on another.
  ['s18-copy-paste', async (e) => {
    await fresh(e, [{ preset: 'ellipse', frame: { x: 102, y: 102, width: 160, height: 100 } }])
    await select(e, 180, 150)
    await press(e, 'ControlOrMeta+c', 400)
    await press(e, 'ControlOrMeta+v', 600)
    assert(await e.until(async () => (await shapesOn(e)).length === 2), 'pasted')
    const copy = (await shapesOn(e))[1]
    assert.deepEqual([copy.frame.x, copy.frame.y], [112, 112], 'on the same slide: 10 pt across and down')
    await e.goto(0)
    await e.click(930, 20)
    const before = await shapesOn(e)
    await press(e, 'ControlOrMeta+v', 600)
    const [pasted] = await added(e, before)
    assert.deepEqual([pasted?.frame.x, pasted?.frame.y], [102, 102], 'on another slide: in place')
    await undo(e)
  }],
  // 19. Font, size, bold, colour: selected words bring the text bar; Home's size list and font colour act on them.
  ['s19-format-words', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 400, height: 120 }, text: 'Hello world' }])
    const word = await e.toScreen(340, 160)
    await e.page.mouse.dblclick(word.x, word.y)
    const mini = e.kit.getByTestId('slides-mini')
    assert(await e.until(() => mini.isVisible()), 'the text bar comes up over the word')
    await e.kit.getByTestId('slides-mini-bold').click()
    assert(await e.until(async () => (await e.ask('format.state'))?.bold === true), 'Bold from the bar')
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.kit.getByTestId('slides-font-size-arrow').click()
    await e.kit.getByTestId('slides-font-size-40').click()
    assert(await e.until(async () => (await e.ask('format.state'))?.fontSize === 40), 'Home › size 40')
    await e.kit.getByTestId('slides-font-color').first().click()
    await e.kit.getByTestId('slides-font-colors').locator('[data-color="accent2"]').click()
    await e.wait(400)
    assert.match(JSON.stringify(await e.ask('shape.inspect', { id })), /accent2/i, 'the font colour')
    assert.equal((await e.inspected()).textSelected, true, 'the word is still selected')
    await press(e, 'Escape')
    await press(e, 'Escape')
  }],
  // 20. Shape Fill and Shape Outline on the shape's own tab, which comes forward by itself.
  ['s20-fill-outline', async (e) => {
    const [id] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 100 } }])
    await select(e, 200, 150)
    assert(await e.until(async () => (await activeTab(e)) === 'shapeFormat'), 'Shape Format comes forward')
    await e.kit.getByTestId('slides-shape-fill').first().click()
    await e.kit.getByTestId('slides-fills').locator('[data-color="accent2"]').click()
    await e.wait(400)
    assert.match(JSON.stringify((await e.ask('shape.inspect', { id }))?.shape?.fill), /accent2/i, 'Shape Fill › a theme colour')
    await e.kit.getByTestId('slides-shape-outline').first().click()
    await e.kit.getByTestId('slides-shape-outline-weight-3').click()
    await e.wait(400)
    assert.match(JSON.stringify((await e.ask('shape.inspect', { id }))?.shape?.stroke), /"w(idth)?":\s*3\b/, 'Shape Outline › 3 pt')
  }],
  // 21. Format Painter: a click paints once, a double click paints until Escape.
  ['s21-format-painter', async (e) => {
    const [a, b, c] = await fresh(e, [{ preset: 'rect', frame: { x: 80, y: 100, width: 140, height: 100 } }, { preset: 'rect', frame: { x: 300, y: 100, width: 140, height: 100 } }, { preset: 'rect', frame: { x: 520, y: 100, width: 140, height: 100 } }])
    await e.setUp([{ command: 'shape.fill', params: { ids: [a], color: { rgb: '#FF0000' } } }])
    const fill = async (id) => JSON.stringify((await e.ask('shape.inspect', { id }))?.shape?.fill)
    await select(e, 150, 150)
    await e.kit.getByTestId('ribbon-tab-home').click()
    const painter = e.kit.getByTestId('slides-cmd-format.painter')
    await painter.dblclick()
    await e.wait(300)
    await e.click(370, 150)
    await e.click(590, 150)
    assert.equal(await fill(b), await fill(a), 'a double-clicked painter paints one shape')
    assert.equal(await fill(c), await fill(a), 'and the next')
    await press(e, 'Escape', 400)
    assert(await e.until(async () => (await painter.getAttribute('aria-pressed')) !== 'true'), 'Escape puts it down')
  }],
  // 22. Levels and bullets: Tab and Shift+Tab at an item's start, Enter goes on with the list; an empty
  // item's Enter makes another empty item.
  ['s22-bullets', async (e) => {
    await e.setUp([{ command: 'slide.new', params: { layout: 'titleAndContent', at: 2, title: 'List' } }])
    await e.goto(1)
    const body = (await shapesOn(e)).find((shape) => shape.placeholder === 'object' || (shape.placeholder && shape.placeholder !== 'title'))
    assert(body, 'a body placeholder')
    await e.click(body.frame.x + body.frame.width / 2, body.frame.y + body.frame.height / 2)
    assert((await e.state()).editing)
    for (const key of ['The river', 'Enter', 'Tab', 'Built of stone', 'Enter', 'Shift+Tab', 'The mill']) {
      if (key === 'Enter' || key === 'Tab' || key === 'Shift+Tab') await press(e, key, 200)
      else await e.page.keyboard.type(key)
    }
    await e.wait(400)
    const paragraphs = (await e.ask('text.get', { id: body.id }))?.paragraphs ?? []
    assert.deepEqual(paragraphs.map((p) => [p.level, p.text]), [[0, 'The river'], [1, 'Built of stone'], [0, 'The mill']], 'Tab down a level, Shift+Tab up')
    await press(e, 'Enter', 200)
    await press(e, 'Enter', 200)
    assert(await e.until(async () => ((await e.ask('text.get', { id: body.id }))?.paragraphs ?? []).length === 5), 'Enter on an empty item: another empty item')
    await press(e, 'Escape')
    await press(e, 'Escape')
  }],
  // 23. Chinese: the input method's composition shows in the text, its commit is one undo step.
  ['s23-chinese-input', async (e) => {
    await fresh(e)
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.kit.getByTestId('slides-insert-textBox').click()
    await e.click(300, 200)
    assert((await e.state()).editing)
    const [box] = await shapesOn(e)
    await e.page.keyboard.type('Hi ')
    await e.wait(300)
    if (e.which === 'chromium') {
      const cdp = await e.page.context().newCDPSession(e.page)
      await cdp.send('Input.imeSetComposition', { text: 'ni hao', selectionStart: 6, selectionEnd: 6 })
      await e.wait(300)
      assert.equal(await textOf(e, box.id), 'Hi ', 'composing does not change the document')
      assert.equal((await e.inspected()).composing ?? true, true)
      await cdp.send('Input.insertText', { text: '你好' })
    } else {
      // WebKit's input method cannot be driven here: its commit arrives as inserted text.
      await e.page.keyboard.insertText('你好')
    }
    assert.equal(await textBecomes(e, box.id, 'Hi 你好'), 'Hi 你好', 'the commit goes in at the caret')
    await undo(e)
    assert.equal(await textBecomes(e, box.id, 'Hi '), 'Hi ', 'the commit is one undo step of its own')
    await press(e, 'Escape')
    await press(e, 'Escape')
  }],
  // 24. A picture: Insert › Picture through the host's chooser goes into the empty content placeholder.
  ['s24-insert-picture', async (e) => {
    await e.page.evaluate((b64) => {
      const bin = atob(b64)
      const bytes = new Uint8Array(bin.length)
      for (let index = 0; index < bin.length; index += 1) bytes[index] = bin.charCodeAt(index)
      window.devHost.files.set('picture.png', { bytes: bytes.buffer, version: 1 })
    }, PNG)
    await fresh(e, [], 'titleAndContent')
    const content = (await shapesOn(e)).find((shape) => shape.placeholder === 'object')
    assert(content, 'an empty content placeholder')
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.kit.getByRole('button', { name: 'Picture' }).first().click()
    assert(await e.until(async () => (await shapesOn(e)).some((shape) => shape.kind === 'picture')), 'a picture')
    const picture = (await shapesOn(e)).find((shape) => shape.kind === 'picture')
    assert.equal(picture.id, content.id, 'in the placeholder')
    assert(await e.until(async () => (await activeTab(e)) === 'pictureFormat'), 'Picture Format comes forward')
  }],
  // 25. A table: sweep Insert › Table's grid, click a cell, type, Tab to the next, Tab in the last adds a row.
  ['s25-table', async (e) => {
    await fresh(e)
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.kit.getByTestId('slides-table').first().click()
    const grid = e.kit.getByTestId('slides-table-grid')
    await grid.locator('[data-cell="2x3"]').hover()
    await grid.locator('[data-cell="2x3"]').click()
    assert(await e.until(async () => (await shapesOn(e)).some((shape) => shape.kind === 'table')), 'a table')
    const table = (await shapesOn(e)).find((shape) => shape.kind === 'table')
    assert.deepEqual([table.table.rows, table.table.columns], [2, 3])
    const { x, y, width: w, height: h } = table.frame
    await e.click(930, 20)
    await e.click(x + w / 6, y + h / 4)
    await e.page.keyboard.type('Day')
    await press(e, 'Tab')
    await e.page.keyboard.type('Walk')
    await e.wait(300)
    let cells = (await shapesOn(e)).find((shape) => shape.kind === 'table').table.cells
    assert.deepEqual(cells[0].slice(0, 2), ['Day', 'Walk'], 'typed in a cell, Tab to the next')
    for (let index = 0; index < 4; index += 1) await press(e, 'Tab', 150)
    await press(e, 'Tab', 400)
    cells = (await shapesOn(e)).find((shape) => shape.kind === 'table').table
    assert.equal(cells.rows, 3, 'Tab in the last cell adds a row')
    await press(e, 'Escape')
    await press(e, 'Escape')
  }],
  // 26. Slides in the panel: Return adds one after with its layout, Cmd+D duplicates, Delete deletes, a drag moves.
  ['s26-slides', async (e) => {
    // Setup: three slides with titles of their own at least (run alone, the deck has two).
    const have = (await e.state()).slides
    if (have < 3) {
      await e.setUp(Array.from({ length: 3 - have }, (_, k) => ({ command: 'slide.new', params: { at: have + k + 1, layout: 'titleOnly', title: `Extra ${k + 1}` } })))
      await e.until(async () => (await e.kit.locator('.slides-slide').count()) === 3)
    }
    await e.kit.getByTestId('slides-slide-0').click()
    await e.wait(300)
    const count = (await e.state()).slides
    await press(e, 'Enter', 500)
    assert(await e.until(async () => (await e.state()).slides === count + 1 && (await e.state()).slide === 1), 'Return: a new slide after')
    await press(e, 'ControlOrMeta+d', 500)
    assert(await e.until(async () => (await e.state()).slides === count + 2), 'Cmd+D: a copy')
    await press(e, 'Delete', 500)
    await press(e, 'Delete', 500)
    assert(await e.until(async () => (await e.state()).slides === count), 'Delete in the panel deletes the slide')
    const order = await titles(e)
    const from = await e.kit.getByTestId('slides-slide-2').boundingBox()
    const to = await e.kit.getByTestId('slides-slide-0').boundingBox()
    await dragPage(e, { x: from.x + from.width / 2, y: from.y + from.height / 2 }, { x: to.x + to.width / 2, y: to.y + to.height * 0.3 })
    const moved = await titles(e)
    assert.equal(moved[0], order[2], `the dragged slide is first (${moved})`)
    await undo(e)
    assert.deepEqual(await titles(e), order, 'one Cmd+Z puts it back')
  }],
  // 27. Undo: a run of typing is one Cmd+Z, Cmd+Shift+Z and Cmd+Y redo.
  ['s27-undo', async (e) => {
    await fresh(e)
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.kit.getByTestId('slides-insert-textBox').click()
    await e.click(300, 200)
    const [box] = await shapesOn(e)
    await e.page.keyboard.type('one two three', { delay: 30 })
    assert.equal(await textBecomes(e, box.id, 'one two three'), 'one two three')
    await undo(e)
    assert.equal(await textBecomes(e, box.id, ''), '', 'one Cmd+Z takes the sentence back')
    await press(e, 'ControlOrMeta+Shift+z', 400)
    assert.equal(await textBecomes(e, box.id, 'one two three'), 'one two three', 'Cmd+Shift+Z redoes')
    await undo(e)
    await press(e, 'ControlOrMeta+y', 400)
    assert.equal(await textBecomes(e, box.id, 'one two three'), 'one two three', 'and Cmd+Y')
    await press(e, 'Escape')
    await press(e, 'Escape')
  }],
  // 28. Zoom in and back: Cmd+= in 10% steps, Ctrl+wheel (a pinch) about the pointer, Fit.
  ['s28-zoom', async (e) => {
    await e.goto(0)
    await e.fitButton()
    await e.wait(300)
    const fit = await e.zoom()
    await press(e, 'ControlOrMeta+=')
    const up = await e.zoom()
    assert(up > fit && up % 10 === 0 && up - fit <= 10, `Cmd+= to the next 10% (${fit} → ${up})`)
    const box = await e.surface()
    await e.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await e.page.keyboard.down('Control')
    for (let index = 0; index < 5; index += 1) await e.page.mouse.wheel(0, -10)
    await e.page.keyboard.up('Control')
    await e.wait(300)
    assert((await e.zoom()) > up, 'a pinch zooms in')
    await e.fitButton()
    await e.wait(300)
    assert.equal(await e.zoom(), fit, 'Fit fits it again')
  }],
  // 29. The show: F5 from the start, Shift+F5 from this slide, Escape ends on the slide shown last.
  ['s29-show', async (e) => {
    await e.goto(1)
    await e.click(930, 20)
    await press(e, 'F5', 800)
    assert(await e.until(() => showing(e)), 'F5 starts the show')
    assert.equal(await shown(e), '0', 'from the first slide')
    await press(e, 'Escape', 700)
    assert(await e.until(async () => !(await showing(e))), 'Escape ends it')
    assert.equal((await e.state()).slide, 0, 'the editor is on the slide shown last')
    await e.goto(1)
    await e.click(930, 20)
    await press(e, 'Shift+F5', 800)
    assert.equal(await shown(e), '1', 'Shift+F5 from the current slide')
    await press(e, 'Space', 400)
    await press(e, 'Escape', 700)
    assert(await e.until(async () => (await e.state()).slide === 2), 'ended on the slide shown last')
    await press(e, 'PageUp')
    assert(await e.until(async () => (await e.state()).slide === 1), 'and the keyboard is on the slide again')
  }],
  // 30. Save and export: Cmd+S writes the .pptx back through the host; File › Export › PDF makes a PDF.
  ['s30-save-export', async (e) => {
    const version = () => e.page.evaluate((name) => window.devHost.files.get(name)?.version ?? 0, DECK)
    const before = await version()
    await e.click(930, 20)
    await press(e, 'ControlOrMeta+s', 800)
    assert(await e.until(async () => (await version()) > before), `Cmd+S saved ${DECK}`)
    const fileMenu = e.kit.locator('.kui-frame-top [data-kit-ui-id="menu:File"]')
    await fileMenu.click()
    await e.kit.getByTestId('slides-file-export-menu').hover()
    await e.kit.getByTestId('slides-file-export-pdf').click()
    await e.kit.getByTestId('slides-export-dialog-format-pdf').click()
    await e.kit.getByTestId('slides-export-dialog-export').click()
    const pdf = DECK.replace(/\.pptx$/, '.pdf')
    assert(await e.until(async () => (await e.page.evaluate((name) => window.devHost.files.get(name)?.bytes?.byteLength ?? 0, pdf)) > 0, 200), `File › Export wrote ${pdf}`)
    await e.kit.getByTestId('slides-export-dialog').waitFor({ state: 'hidden' })
    const saved = await version()
    const saveCopy = e.kit.locator('.kui-popover [data-kit-ui-id="command:file.saveCopy"]')
    if (!(await saveCopy.isVisible())) await fileMenu.click()
    await saveCopy.click()
    const copy = DECK.replace(/\.pptx$/, '.kslide')
    assert(await e.until(async () => (await e.page.evaluate((name) => window.devHost.files.get(name)?.bytes?.byteLength ?? 0, copy)) > 0, 200), `File › Save a Copy wrote ${copy}`)
    assert.equal(await version(), saved, 'Save a Copy leaves the original version alone')
  }],
]

await segments('first-ten-minutes', list, (which) => open({ which }))
