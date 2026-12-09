// What a person's gesture costs the editor: a drag sample
// redraws the canvas once and asks the engine for the pointer and the area it changed only; a click
// that only selects draws no slide pixel again; a hover draws none; a typed character draws one
// thumbnail and only part of the slide; the slide drawn after a release is the one a full redraw
// draws. Counts only, never milliseconds: the canvas's redraws and the messages to the engine's
// worker (harness.mjs `work`).
// node tests/hand/roundtrips.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

/** A new blank slide (made current) with `shapes` on it, nothing selected; answers their ids. */
async function fresh(e, shapes) {
  await e.agent([{ command: 'slide.new', params: { layout: 'blank', at: 2 } }])
  await e.goto(1)
  const ids = []
  for (const shape of shapes) {
    const { textBox, ...params } = shape
    const answer = await e.ask(textBox ? 'textBox.insert' : 'shape.insert', params)
    ids.push(answer?.id)
  }
  await e.click(930, 20)
  await e.until(async () => (await e.state()).selected === 0)
  // The thumbnails and the queries after the inserts are done.
  await e.wait(600)
  return ids
}

/** Takes the slide away again. */
async function done(e) {
  await e.click(930, 20)
  await e.agent([{ command: 'slide.delete', at: { part: { slide: 2 } } }])
  await e.wait(300)
}

/** What was done since `mark` (an earlier `e.work()`). */
async function since(e, mark) {
  const now = await e.work()
  return { draws: now.draws - mark.draws, sent: now.sent.slice(now.sent.length - (now.count - mark.count)) }
}

/** Renders of the slide among `sent` (the canvas's own, not the thumbnails'). */
const renders = (sent) => sent.filter((item) => /^render(Area)?\b/.test(item))
/** Everything among `sent` but the pointer's own events and the slide's renders. */
const others = (sent) => sent.filter((item) => !item.startsWith('tool:pointer') && !/^render(Area)?\b/.test(item))

/** A digest of the canvas's pixels now. */
const pixels = (e) =>
  e.frame().evaluate(async () => {
    const canvas = document.querySelector('.kui-canvas-surface')
    const data = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data
    const digest = await crypto.subtle.digest('SHA-256', data)
    return { size: `${canvas.width}x${canvas.height}`, digest: [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('') }
  })

const SAMPLES = 30

const list = [
  // One redraw per pointer move, and no more questions to the engine than the move needs.
  ['drag-redraws', async (e) => {
    const [rect] = await fresh(e, [{ preset: 'rect', frame: { x: 200, y: 150, width: 200, height: 120 } }])
    const from = await e.toScreen(300, 210)
    await e.page.mouse.move(from.x, from.y)
    await e.page.mouse.down()
    await e.wait(300)
    const mark = await e.work()
    for (let step = 1; step <= SAMPLES; step += 1) {
      await e.page.mouse.move(from.x + step * 6, from.y + step * 3)
      await e.wait(20)
    }
    await e.wait(400)
    const during = await since(e, mark)
    await e.page.mouse.up()
    await e.wait(500)
    const moved = (await e.ask('shape.inspect', { id: rect }))?.shape?.frame
    assert(moved && moved.x > 300, `the rectangle moved (${JSON.stringify(moved)})`)
    const pointer = during.sent.filter((item) => item.startsWith('tool:pointer')).length
    assert(pointer >= 1 && pointer <= SAMPLES, `the moves went to the engine (${pointer})`)
    assert(during.draws <= SAMPLES + 2, `one redraw per move: ${during.draws} redraws for ${SAMPLES} moves`)
    assert(renders(during.sent).length <= pointer + 2, `one render per move the engine answered: ${renders(during.sent).length} for ${pointer}`)
    assert.deepEqual(others(during.sent), [], `nothing else is asked during the drag (${others(during.sent).join(', ')}; ${during.draws} redraws)`)
    await done(e)
  }],
  // Selecting is drawn over the slide; the slide's pixels are not drawn again.
  ['click-no-raster', async (e) => {
    await fresh(e, [{ preset: 'rect', frame: { x: 200, y: 150, width: 200, height: 120 } }, { preset: 'ellipse', frame: { x: 500, y: 150, width: 160, height: 160 } }])
    const mark = await e.work()
    await e.click(300, 210)
    await e.until(async () => (await e.state()).selected === 1)
    await e.click(580, 230)
    await e.wait(400)
    await e.click(930, 20)
    await e.until(async () => (await e.state()).selected === 0)
    await e.wait(400)
    const clicks = await since(e, mark)
    assert.deepEqual(renders(clicks.sent), [], 'selecting and clearing draw no slide pixel again')
    assert(clicks.draws >= 3, `the selection is drawn over the slide (${clicks.draws} redraws)`)
    assert(!clicks.sent.some((item) => item.startsWith('invoke:renderSlide')), 'no thumbnail is drawn again')
    await done(e)
  }],
  // A hover only moves the pointer's shape: no pixel of the slide, no query.
  ['hover-no-raster', async (e) => {
    const [rect] = await fresh(e, [{ preset: 'rect', frame: { x: 200, y: 150, width: 200, height: 120 } }])
    assert(rect != null)
    const from = await e.toScreen(150, 100)
    await e.page.mouse.move(from.x, from.y)
    await e.wait(300)
    const mark = await e.work()
    for (let step = 1; step <= 20; step += 1) {
      await e.page.mouse.move(from.x + step * 12, from.y + step * 6)
      await e.wait(20)
    }
    await e.wait(400)
    const hover = await since(e, mark)
    assert.deepEqual(renders(hover.sent), [], 'a hover draws no slide pixel')
    assert.deepEqual(others(hover.sent), [], 'a hover asks nothing else')
    assert(hover.draws <= 22, `at most one redraw per hover move (${hover.draws})`)
    await done(e)
  }],
  // A typed character draws one thumbnail again and only the text box's part of the slide.
  ['typing-one-thumbnail', async (e) => {
    const [box] = await fresh(e, [{ textBox: true, frame: { x: 100, y: 300, width: 300, height: 60 }, text: 'Hello' }])
    assert(box != null, 'a text box to type in')
    await e.click(130, 320)
    await e.until(async () => (await e.state()).editing)
    await e.wait(800)
    const drawn = Number(await e.kit.locator('.slides-slides-list').getAttribute('data-drawn'))
    const mark = await e.work()
    await e.page.keyboard.type('x')
    await e.wait(1000)
    const typed = await since(e, mark)
    const after = Number(await e.kit.locator('.slides-slides-list').getAttribute('data-drawn'))
    assert.equal(after - drawn, 1, `one thumbnail drawn again (${after - drawn})`)
    const canvas = await e.frame().evaluate(() => {
      const surface = document.querySelector('.kui-canvas-surface')
      return surface.width * surface.height
    })
    const drawnAreas = renders(typed.sent).map((item) => {
      const [width, height] = item.split(' ')[1].split('x').map(Number)
      return width * height
    })
    assert(drawnAreas.length >= 1, `the slide is drawn again where the text changed (${typed.sent.join(', ')})`)
    assert(drawnAreas.every((area) => area < canvas / 4), `only the text box's part (${drawnAreas.join(', ')} of ${canvas} pixels)`)
    await e.page.keyboard.press('Escape')
    await e.page.keyboard.press('Escape')
    await e.wait(300)
    await done(e)
  }],
  // The slide shown after a drag and its release is the one a full redraw shows.
  ['release-matches-full', async (e) => {
    await fresh(e, [
      { preset: 'rect', frame: { x: 200, y: 150, width: 200, height: 120 }, text: 'Moved' },
      { preset: 'ellipse', frame: { x: 330, y: 200, width: 160, height: 160 } },
    ])
    const from = await e.toScreen(300, 160)
    await e.page.mouse.move(from.x, from.y)
    await e.page.mouse.down()
    for (let step = 1; step <= 20; step += 1) {
      await e.page.mouse.move(from.x + step * 7, from.y + step * 4)
      await e.wait(20)
    }
    await e.wait(200)
    await e.page.mouse.up()
    await e.wait(600)
    await e.click(930, 20)
    await e.until(async () => (await e.state()).selected === 0)
    await e.wait(800)
    const shown = await pixels(e)
    // Another slide and back: the slide is drawn whole, afresh.
    await e.goto(0)
    await e.goto(1)
    await e.wait(800)
    const full = await pixels(e)
    assert.equal(shown.size, full.size, 'the same canvas')
    assert.equal(shown.digest, full.digest, 'the slide after the release is the one a full redraw draws')
    await done(e)
  }],
]

await segments('roundtrips', list, (which) => open({ which }))
