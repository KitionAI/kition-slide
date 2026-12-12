// The counted task: a four-part talk made from a
// new presentation in the default display mode (Classic) with this editor: a title slide, a slide of two-level bullets, a slide with a picture and two
// rectangles aligned at the top, the third slide dragged before the second, a theme, two undos and a
// save. Every key press, click, drag and typed value is one action; a step that does not do what the
// person meant is a "stuck". The test prints the count and asserts no stuck and the final document.
// node tests/hand/counted-task.mjs [chromium|webkit]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const list = [
  ['counted-task', async (e) => {
    const { page, kit } = e
    // Setup, no person's action: a presentation of one empty title slide, and the picture the
    // host's chooser offers (a 480 × 320 picture drawn here).
    await e.setUp([{ command: 'slide.new', params: { layout: 'title', at: 1 } }])
    await e.until(async () => (await e.state()).slides === 3)
    await e.setUp([{ command: 'slide.delete', context: { part: { slide: 3 } } }, { command: 'slide.delete', context: { part: { slide: 2 } } }])
    await e.until(async () => (await e.kit.locator('.slides-slide').count()) === 1)
    await e.goto(0)
    await page.evaluate(async () => {
      const canvas = document.createElement('canvas')
      canvas.width = 480
      canvas.height = 320
      const g = canvas.getContext('2d')
      g.fillStyle = '#3a6ea5'
      g.fillRect(0, 0, 480, 320)
      g.fillStyle = '#f0c040'
      g.beginPath()
      g.arc(170, 160, 96, 0, Math.PI * 2)
      g.fill()
      const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'))
      window.devHost.files.set('picture.png', { bytes: await blob.arrayBuffer(), version: 1 })
    })
    const deckFile = await page.evaluate(() => [...window.devHost.files.keys()].find((name) => name.endsWith('.kslide')))
    const version = () => page.evaluate((name) => window.devHost.files.get(name)?.version ?? 0, deckFile)
    const startVersion = await version()
    const startTheme = JSON.stringify((await e.ask('file.inspect'))?.theme)

    let actions = 0
    const stuck = []
    const act = async (what, fn, ms = 300) => {
      actions += 1
      await fn()
      await e.wait(ms)
      console.log(`  [${actions}] ${what}`)
    }
    const check = (ok, where) => {
      if (!ok) {
        stuck.push(where)
        console.log(`  !! STUCK ${stuck.length}: ${where}`)
      }
    }
    const shapes = async () => (await e.ask('slide.inspect', { index: (await e.state()).slide, select: false }))?.shapes ?? []
    const centre = async (pick) => {
      const shape = (await shapes()).find(pick)
      assert(shape, 'the shape to click is there')
      return e.toScreen(shape.frame.x + shape.frame.width / 2, shape.frame.y + shape.frame.height / 2)
    }
    const click = async (at) => page.mouse.click(at.x, at.y)
    const type = (text) => page.keyboard.type(text)
    const press = (key) => page.keyboard.press(key)
    const drag = async (from, to, steps = 10) => {
      const [a, b] = [await e.toScreen(...from), await e.toScreen(...to)]
      await page.mouse.move(a.x, a.y)
      await page.mouse.down()
      for (let step = 1; step <= steps; step += 1) await page.mouse.move(a.x + ((b.x - a.x) * step) / steps, a.y + ((b.y - a.y) * step) / steps)
      await page.mouse.up()
    }
    const placeholder = (kind) => (shape) => shape.placeholder === kind || (kind === 'body' && shape.placeholder && !['title', 'centerTitle'].includes(shape.placeholder))

    console.log('1 title slide')
    await act('click the title placeholder', async () => click(await centre((shape) => ['title', 'centerTitle'].includes(shape.placeholder))))
    await act('type the title', () => type('Valley Walk'))
    await act('click the subtitle placeholder', async () => click(await centre(placeholder('body'))))
    await act('type the subtitle', () => type('Spring 2027'))
    check(JSON.stringify((await shapes()).map((shape) => shape.text)) === '["Valley Walk","Spring 2027"]', 'title slide text')

    console.log('2 bullet slide')
    await act('Cmd+Shift+N (New Slide)', () => press('ControlOrMeta+Shift+n'), 600)
    check((await e.state()).slides === 2 && (await e.state()).slide === 1, 'Cmd+Shift+N adds a slide and goes to it')
    await act('click the title placeholder', async () => click(await centre(placeholder('title'))))
    await act('type the title', () => type('What we will see'))
    await act('click the body placeholder', async () => click(await centre(placeholder('body'))))
    for (const [key, text] of [[null, 'The river'], ['Enter', 'The old bridge'], ['Enter', null], ['Tab', 'Built of stone'], ['Enter', 'Repaired twice'], ['Enter', null], ['Shift+Tab', 'The mill']]) {
      if (key) await act(`press ${key}`, () => press(key), 200)
      if (text) await act(`type "${text}"`, () => type(text), 200)
    }
    const body = (await shapes()).find(placeholder('body'))
    const bullets = ((await e.ask('text.get', { id: body.id }))?.paragraphs ?? []).map((p) => [p.level, p.text])
    check(JSON.stringify(bullets.map(([level]) => level)) === '[0,0,1,1,0]', `two-level bullets (${JSON.stringify(bullets)})`)

    console.log('3 picture and two aligned rectangles')
    await act('Cmd+Shift+N', () => press('ControlOrMeta+Shift+n'), 600)
    check((await e.state()).slides === 3 && (await e.state()).slide === 2, 'a third slide')
    await act('click the title placeholder', async () => click(await centre(placeholder('title'))))
    await act('type the title', () => type('The bridge'))
    await act('Insert tab', () => kit.getByTestId('ribbon-tab-insert').click())
    await act('Insert › Picture', () => kit.getByRole('button', { name: 'Picture' }).first().click(), 900)
    actions += 1
    console.log(`  [${actions}] choose picture.png in the host's chooser (the development host answers it in an automated browser)`)
    const picture = (await shapes()).find((shape) => shape.kind === 'picture')
    check(picture, 'Insert › Picture inserts the picture')
    check(!(await shapes()).some((shape) => shape.kind !== 'picture' && placeholder('body')(shape)), 'the picture went into the empty content placeholder')
    // The picture brought Picture Format forward; the Shapes gallery is on Insert (and on Shape Format).
    for (const [index, [from, to]] of [[[560, 330], [700, 420]], [[740, 360], [880, 450]]].entries()) {
      const insert = kit.getByTestId('ribbon-tab-insert')
      if ((await insert.getAttribute('aria-expanded')) !== 'true') await act('Insert tab', () => insert.click())
      await act('Shapes', () => kit.locator('[data-testid="slides-shapes"]:visible').first().click())
      check(await kit.getByTestId('slides-shape-gallery').isVisible(), 'the Shapes gallery opens')
      await act('Rectangle', () => kit.getByTestId('slides-shape-rect').click())
      await act(`drag rectangle ${index + 1}`, () => drag(from, to), 400)
    }
    const rects = (await shapes()).filter((shape) => shape.kind === 'shape' && !shape.placeholder)
    check(rects.length === 2, `two rectangles (${rects.length})`)
    await act('click the first rectangle', async () => click(await e.toScreen(630, 375)))
    await act('Shift+click the second', async () => {
      await page.keyboard.down('Shift')
      await click(await e.toScreen(810, 405))
      await page.keyboard.up('Shift')
    })
    check(await e.until(() => kit.getByTestId('slides-align-bar').isVisible()), 'the align bar comes up over the two')
    await act('Align Top on the align bar', () => kit.getByTestId('slides-align-bar-top').click(), 500)
    const tops = (await shapes()).filter((shape) => shape.kind === 'shape' && !shape.placeholder).map((shape) => shape.frame.y)
    check(tops.length === 2 && tops[0] === tops[1], `the tops line up (${tops})`)

    console.log('4 the third slide before the second')
    const [from, to] = [await kit.getByTestId('slides-slide-2').boundingBox(), await kit.getByTestId('slides-slide-1').boundingBox()]
    await act('drag thumbnail 3 onto thumbnail 2', async () => {
      await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2)
      await page.mouse.down()
      for (let step = 1; step <= 12; step += 1) await page.mouse.move(from.x + from.width / 2 + 2, from.y + from.height / 2 + ((to.y + to.height * 0.3 - from.y - from.height / 2) * step) / 12)
      await e.wait(200)
      await page.mouse.up()
    }, 600)
    const titles = async () => ((await e.ask('file.inspect'))?.slides ?? []).map((slide) => slide.title)
    check((await titles())[1] === 'The bridge', `the order is ${JSON.stringify(await titles())}`)

    console.log('5 theme')
    await act('Design tab', () => kit.getByTestId('ribbon-tab-design').click())
    await act('the theme Harbor', () => kit.getByTestId('slides-themes').getByText('Harbor').first().click(), 800)
    check(JSON.stringify((await e.ask('file.inspect'))?.theme) !== startTheme, 'the theme changed')

    console.log('6 undo twice')
    await act('Cmd+Z', () => press('ControlOrMeta+z'), 500)
    await act('Cmd+Z', () => press('ControlOrMeta+z'), 500)
    check(JSON.stringify(await titles()) === '["Valley Walk","What we will see","The bridge"]', `two undos took back the theme and the move (${JSON.stringify(await titles())})`)

    console.log('7 save')
    await act('Cmd+S', () => press('ControlOrMeta+s'), 800)
    check(await e.until(async () => (await version()) > startVersion), 'Cmd+S saved the file')

    console.log(`RESULT actions ${actions}, stuck ${stuck.length}`)
    assert.deepEqual(stuck, [], 'the person never got stuck')
    // The document at the end, read back from the engine.
    const deck = await e.ask('file.inspect')
    assert.deepEqual(deck.slides.map((slide) => slide.title), ['Valley Walk', 'What we will see', 'The bridge'])
    assert.equal(JSON.stringify(deck.theme), startTheme, 'the theme was undone')
    const slide = async (index) => (await e.ask('slide.inspect', { index, select: false }))?.shapes ?? []
    assert.deepEqual((await slide(0)).map((shape) => shape.text), ['Valley Walk', 'Spring 2027'])
    const second = await slide(1)
    // text.get reads the current slide's shapes: go there (a read after the count).
    await e.goto(1)
    assert.equal(second.find(placeholder('title'))?.text, 'What we will see')
    const paragraphs = ((await e.ask('text.get', { id: second.find(placeholder('body')).id }))?.paragraphs ?? []).map((p) => [p.level, p.text])
    assert.deepEqual(paragraphs, [[0, 'The river'], [0, 'The old bridge'], [1, 'Built of stone'], [1, 'Repaired twice'], [0, 'The mill']])
    const third = await slide(2)
    assert.equal(third.find(placeholder('title'))?.text, 'The bridge')
    assert.equal(third.filter((shape) => shape.kind === 'picture').length, 1, 'one picture')
    const rectangles = third.filter((shape) => shape.kind === 'shape' && !shape.placeholder && shape.geometry?.preset === 'rect')
    assert.equal(rectangles.length, 2, 'two rectangles')
    assert.equal(rectangles[0].frame.y, rectangles[1].frame.y, 'their tops aligned')
    assert(rectangles.every((shape) => Math.abs(shape.frame.width - 140) < 1.5 && Math.abs(shape.frame.height - 90) < 1.5), `as large as dragged (${JSON.stringify(rectangles.map((shape) => shape.frame))})`)
    assert((await version()) > startVersion, 'saved')
  }],
]

await segments('counted-task', list, (which) => open({ which, query: 'locale=en-US' }))
