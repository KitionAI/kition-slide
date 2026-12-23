// Align, arrange and size without parameter forms: a person's mouse and keys only, in the Classic mode;
// the shapes are read back from the engine.
// node tests/hand/format.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

/** An 8 × 6 px picture made for this test. */
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAgAAAAGCAIAAABxZ0isAAAAEUlEQVR4nGM4EaCBFTEMpAQAs5U8AfXQ54MAAAAASUVORK5CYII='
const CM = 72 / 2.54
const near = (a, b, within = 0.05) => Math.abs(a - b) <= within

const press = async (e, key, ms = 300) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
/** The tab shown, and the display mode the ribbon is in. */
const activeTab = (e) => e.kit.locator('.kui-ribbon-tab[aria-selected="true"]').getAttribute('data-tab')
const mode = (e) => e.kit.locator('.kui-app').getAttribute('data-mode')
const forms = (e) => e.kit.locator('.kui-dialog').count()

/** A new blank slide 2 (made current) with `shapes` on it, nothing selected; answers their ids. */
async function fresh(e, shapes) {
  await e.setUp([{ command: 'slide.new', params: { layout: 'blank', at: 2 } }])
  await e.goto(1)
  const ids = []
  for (const shape of shapes) {
    const answer = shape.picture ? await e.ask('image.insert', { data: PNG, name: 'test.png', frame: shape.frame }) : await e.ask('shape.insert', shape)
    ids.push(answer?.id)
  }
  await e.click(930, 20)
  await e.until(async () => (await e.state()).selected === 0)
  return ids
}

/** Shape `id`'s frame in slide points, `rotation` 0 when upright. */
const boxOf = async (e, id) => {
  const frame = (await e.ask('shape.inspect', { id }))?.shape?.frame
  return frame ? { ...frame, rotation: frame.rotation ?? 0 } : frame
}
const shapesOn = async (e) => (await e.ask('slide.inspect', { index: (await e.state()).slide, select: false }))?.shapes ?? []

/** Clicks slide point (`x`, `y`) with Shift held: adds to the selection. */
async function shiftClick(e, x, y) {
  await e.page.keyboard.down('Shift')
  await e.click(x, y)
  await e.page.keyboard.up('Shift')
}

/** Opens the menu of the button `testId` in the ribbon's row and clicks its row `item`. */
async function choose(e, testId, item) {
  await e.kit.getByTestId(testId).first().click()
  await e.wait(200)
  await e.kit.getByTestId(item).click()
  await e.wait(400)
}

/** The shown tab becomes `id` (a contextual tab follows the selection a moment later). */
async function tabIs(e, id, why) {
  await e.until(async () => (await activeTab(e)) === id, 30)
  assert.equal(await activeTab(e), id, why)
}

const list = [
  ['align-direct', async (e) => {
    const [a, b] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 160, height: 100 } }, { preset: 'rect', frame: { x: 400, y: 180, width: 160, height: 100 } }])
    await e.click(180, 150)
    await shiftClick(e, 480, 230)
    assert.equal((await e.state()).selected, 2, 'Shift+click adds the second')
    await tabIs(e, 'shapeFormat', 'the selection brings Shape Format forward')
    // Align › Align Top: two clicks, no form.
    await choose(e, 'slides-align', 'slides-align-top')
    assert.equal(await forms(e), 0, 'Align opens no parameter form')
    assert.equal((await boxOf(e, a)).y, 100, 'the first keeps its top')
    assert.equal((await boxOf(e, b)).y, 100, 'the second moves up to it: two objects align to their selection')
    assert.equal((await boxOf(e, b)).x, 400, 'and keeps its left')
    // One Cmd+Z undoes the whole alignment.
    await press(e, 'ControlOrMeta+z', 400)
    assert.equal((await boxOf(e, b)).y, 180, 'one undo puts it back')
    await press(e, 'ControlOrMeta+Shift+z', 400)
    assert.equal((await boxOf(e, b)).y, 100, 'one redo again')
    // Home › Arrange has the same rows.
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.wait(200)
    await choose(e, 'slides-arrange', 'slides-arrange-align-bottom')
    const [ba, bb] = [await boxOf(e, a), await boxOf(e, b)]
    assert(near(ba.y + ba.height, bb.y + bb.height) && near(ba.y + ba.height, 200), `Home › Arrange › Align Bottom (${ba.y + ba.height}, ${bb.y + bb.height})`)
    assert.equal(await forms(e), 0, 'no form from Home either')
    assert.equal(await mode(e), 'classic', 'the ribbon stays in Classic')
  }],
  ['align-one-to-slide', async (e) => {
    const [a] = await fresh(e, [{ preset: 'rect', frame: { x: 300, y: 200, width: 160, height: 100 } }])
    await e.click(380, 250)
    await tabIs(e, 'shapeFormat', 'Shape Format for the shape')
    await e.kit.getByTestId('slides-align').first().click()
    await e.wait(200)
    assert.equal(await e.kit.getByTestId('slides-align-to-slide').getAttribute('aria-checked'), 'true', 'one object aligns to the slide')
    assert(await e.kit.getByTestId('slides-align-to-selection').isDisabled(), 'there is no selection to align to')
    await e.kit.getByTestId('slides-align-left').click()
    await e.wait(400)
    assert.equal((await boxOf(e, a)).x, 0, 'Align Left puts it on the slide\'s left edge')
    await choose(e, 'slides-align', 'slides-align-bottom')
    const box = await boxOf(e, a)
    assert(near(box.y + box.height, 540), `Align Bottom: on the slide's bottom edge (${box.y + box.height})`)
  }],
  ['distribute', async (e) => {
    const ids = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 200, width: 100, height: 80 } }, { preset: 'rect', frame: { x: 250, y: 200, width: 100, height: 80 } }, { preset: 'rect', frame: { x: 700, y: 200, width: 100, height: 80 } }])
    await e.click(150, 240)
    await shiftClick(e, 300, 240)
    await shiftClick(e, 750, 240)
    assert.equal((await e.state()).selected, 3)
    await choose(e, 'slides-align', 'slides-distribute-horizontal')
    const boxes = await Promise.all(ids.map((id) => boxOf(e, id)))
    const gaps = [boxes[1].x - (boxes[0].x + boxes[0].width), boxes[2].x - (boxes[1].x + boxes[1].width)]
    assert(near(gaps[0], gaps[1]) && near(boxes[0].x, 100) && near(boxes[2].x, 700), `the middle one sits halfway (gaps ${gaps})`)
  }],
  ['tab-switch', async (e) => {
    await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 120 } }, { picture: true, frame: { x: 500, y: 100, width: 160, height: 120 } }])
    assert.equal(await activeTab(e), 'home')
    await e.click(200, 160)
    await tabIs(e, 'shapeFormat', 'selecting a shape shows Shape Format')
    await e.click(930, 520)
    await tabIs(e, 'home', 'clearing the selection goes back to Home')
    // From Insert: back to Insert.
    await e.kit.getByTestId('ribbon-tab-insert').click()
    await e.wait(200)
    await e.click(200, 160)
    await tabIs(e, 'shapeFormat', 'from Insert too')
    await e.click(580, 160)
    await tabIs(e, 'pictureFormat', 'selecting the picture shows Picture Format')
    await e.click(930, 520)
    await tabIs(e, 'insert', 'and clearing it goes back to the tab the person had')
    // A tab chosen while the shape stays selected stays.
    await e.click(200, 160)
    await tabIs(e, 'shapeFormat')
    await e.kit.getByTestId('ribbon-tab-design').click()
    await e.wait(300)
    assert.equal(await activeTab(e), 'design', 'the person picks Design with the shape selected')
    await e.click(930, 520)
    await tabIs(e, 'design', 'Design was the person\'s own choice')
    await e.kit.getByTestId('ribbon-tab-home').click()
    assert.equal(await mode(e), 'classic')
  }],
  ['group-keys', async (e) => {
    await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 160, height: 100 } }, { preset: 'ellipse', frame: { x: 400, y: 100, width: 160, height: 100 } }])
    await e.click(180, 150)
    await shiftClick(e, 480, 150)
    await press(e, 'ControlOrMeta+g', 500)
    let shapes = await shapesOn(e)
    assert.equal(shapes.length, 1, `Cmd+G groups the two (${shapes.map((s) => s.kind)})`)
    assert.equal(shapes[0].kind, 'group')
    await press(e, 'ControlOrMeta+Shift+g', 500)
    shapes = await shapesOn(e)
    assert.equal(shapes.length, 2, 'Cmd+Shift+G ungroups them')
    // The Group menu on Shape Format does the same.
    await choose(e, 'slides-group-menu', 'slides-group')
    assert.equal((await shapesOn(e)).length, 1, 'Shape Format › Group')
  }],
  ['painter-sticky', async (e) => {
    const [a, b, c, d] = await fresh(e, [
      { preset: 'rect', frame: { x: 80, y: 100, width: 140, height: 100 } },
      { preset: 'rect', frame: { x: 280, y: 100, width: 140, height: 100 } },
      { preset: 'rect', frame: { x: 480, y: 100, width: 140, height: 100 } },
      { preset: 'rect', frame: { x: 680, y: 100, width: 140, height: 100 } },
    ])
    await e.setUp([{ command: 'shape.fill', params: { ids: [a], color: { rgb: '#FF0000' } } }])
    const fill = async (id) => JSON.stringify((await e.ask('shape.inspect', { id }))?.shape?.fill)
    const red = await fill(a)
    const plain = await fill(d)
    await e.click(150, 150)
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.wait(200)
    const painter = e.kit.getByTestId('slides-cmd-format.painter')
    await painter.dblclick()
    await e.wait(300)
    assert.equal(await painter.getAttribute('aria-pressed'), 'true', 'a double click loads the painter')
    await e.click(350, 150)
    await e.click(550, 150)
    assert.equal(await fill(b), red, 'it paints the first shape clicked')
    assert.equal(await fill(c), red, 'and stays loaded for the next')
    await press(e, 'Escape', 400)
    await e.until(async () => (await painter.getAttribute('aria-pressed')) !== 'true', 20)
    assert.notEqual(await painter.getAttribute('aria-pressed'), 'true', 'Escape puts it down')
    await e.click(750, 150)
    assert.equal(await fill(d), plain, 'a click after Escape paints nothing')
    // A single click paints once.
    await e.click(150, 150)
    await e.kit.getByTestId('ribbon-tab-home').click()
    await e.wait(200)
    await painter.click()
    await e.wait(300)
    await e.click(750, 150)
    assert.equal(await fill(d), red, 'one click: one shape')
    await e.setUp([{ command: 'shape.fill', params: { ids: [b], color: { rgb: '#00FF00' } } }])
    const green = await fill(b)
    await e.click(350, 150)
    assert.equal(await fill(b), green, 'and then it is put down')
  }],
  ['order-and-rotate', async (e) => {
    const [a, b] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 150 } }, { preset: 'ellipse', frame: { x: 200, y: 150, width: 200, height: 150 } }])
    await e.click(130, 120)
    await tabIs(e, 'shapeFormat')
    await e.kit.getByTestId('slides-bring-forward').first().click()
    await e.wait(400)
    let order = (await shapesOn(e)).map((shape) => shape.id)
    assert.deepEqual(order, [b, a], 'Bring Forward puts the rectangle over the oval')
    assert.equal(await forms(e), 0, 'with no form')
    await e.kit.getByTestId('slides-send-backward').first().click()
    await e.wait(400)
    order = (await shapesOn(e)).map((shape) => shape.id)
    assert.deepEqual(order, [a, b], 'Send Backward puts it back')
    await choose(e, 'slides-rotate', 'slides-rotate-right')
    assert.equal((await boxOf(e, a)).rotation, 90, 'Rotate Right 90°')
    await choose(e, 'slides-rotate', 'slides-rotate-left')
    assert.equal((await boxOf(e, a)).rotation, 0, 'Rotate Left 90°')
  }],
  ['size-fields', async (e) => {
    const [a] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 100 } }])
    await e.click(200, 150)
    await tabIs(e, 'shapeFormat')
    const width = e.kit.getByTestId('slides-size-width').locator('input')
    const height = e.kit.getByTestId('slides-size-height').locator('input')
    await e.until(async () => (await width.inputValue()).startsWith('7.06'), 30)
    assert.match(await width.inputValue(), /^7\.06 /, 'the width shows in centimetres')
    await width.click()
    await e.page.keyboard.type('5')
    await press(e, 'Enter', 400)
    assert(near((await boxOf(e, a)).width, 5 * CM, 0.01), `typing 5 makes it 5 cm wide (${(await boxOf(e, a)).width})`)
    assert.equal((await boxOf(e, a)).height, 100, 'the height stays')
    // Enter gave the keyboard back: an arrow key nudges the shape.
    const x = (await boxOf(e, a)).x
    await press(e, 'ArrowRight')
    assert.notEqual((await boxOf(e, a)).x, x, 'after Enter the keys go to the slide again')
    await height.click()
    await e.page.keyboard.type('150 pt')
    await press(e, 'Enter', 400)
    assert.equal((await boxOf(e, a)).height, 150, 'a value with its unit: 150 pt')
    await e.kit.getByTestId('slides-size-lock').click()
    await width.click()
    await e.page.keyboard.type('10')
    await press(e, 'Enter', 400)
    const locked = await boxOf(e, a)
    assert(near(locked.width, 10 * CM, 0.01) && near(locked.height, 150 * 2, 0.01), `with the ratio locked the height follows (${locked.width} × ${locked.height})`)
    const rotation = e.kit.getByTestId('slides-size-rotation').locator('input')
    await rotation.click()
    await e.page.keyboard.type('30')
    await press(e, 'Enter', 400)
    assert.equal((await boxOf(e, a)).rotation, 30, 'typing 30 turns it 30°')
    // Escape puts the shown value back.
    await width.click()
    await e.page.keyboard.type('2')
    await press(e, 'Escape', 300)
    assert(near((await boxOf(e, a)).width, 10 * CM, 0.01), `Escape leaves the width as it was (${JSON.stringify(await boxOf(e, a))})`)
    assert.equal((await e.state()).selected, 1, 'and the selection too')
  }],
  ['fill-colors', async (e) => {
    const [a] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 100 } }])
    const fill = async () => JSON.stringify((await e.ask('shape.inspect', { id: a }))?.shape?.fill ?? null)
    await e.click(200, 150)
    await tabIs(e, 'shapeFormat')
    await e.kit.getByTestId('slides-shape-fill').first().click()
    await e.wait(300)
    const accent = e.kit.getByTestId('slides-fills').locator('[data-color="accent2"]')
    const shown = await accent.evaluate((element) => getComputedStyle(element).backgroundImage === 'none' && getComputedStyle(element).backgroundColor !== 'rgba(0, 0, 0, 0)')
    assert(shown, 'a theme color shows its color')
    await accent.click()
    await e.wait(400)
    assert.match(await fill(), /accent2/i, `Accent 2 fills it with the theme's color (${await fill()})`)
    await e.kit.getByTestId('slides-shape-fill').first().click()
    await e.wait(200)
    await e.kit.getByTestId('slides-fills').locator('[data-color="accent1-lighter40"]').click()
    await e.wait(400)
    assert.match(await fill(), /"kind":"luminanceMultiply"/, `a lighter tint keeps the theme color with its tint (${await fill()})`)
    await e.kit.getByTestId('slides-shape-fill').first().click()
    await e.wait(200)
    const hex = e.kit.getByTestId('slides-fills-hex')
    await hex.click()
    await e.page.keyboard.type('zz')
    assert.equal(await hex.getAttribute('aria-invalid'), 'true', 'a code that is no color marks the field')
    await press(e, 'Backspace', 50)
    await press(e, 'Backspace', 100)
    assert.equal(await hex.getAttribute('aria-invalid'), null, 'an empty field is not marked')
    await e.page.keyboard.type('336699')
    await press(e, 'Enter', 400)
    const typed = JSON.parse(await fill())?.color?.rgb
    assert.equal(typed, '#336699', `a typed code fills it (${await fill()})`)
    assert.equal(await e.kit.locator('.kui-popover').count(), 0, 'and the menu closes')
    await e.kit.getByTestId('slides-shape-outline').first().click()
    await e.wait(200)
    await e.kit.getByTestId('slides-shape-outline-weight-3').click()
    await e.wait(400)
    assert.match(JSON.stringify((await e.ask('shape.inspect', { id: a }))?.shape?.stroke ?? null), /"w(idth)?":\s*3\b/, 'Shape Outline › 3 pt')
  }],
  ['mode-step-down', async (e) => {
    await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 100 } }, { picture: true, frame: { x: 500, y: 100, width: 160, height: 120 } }])
    for (const [x, y, id] of [[200, 150, 'shapeFormat'], [580, 160, 'pictureFormat']]) {
      await e.click(x, y)
      await tabIs(e, id)
      const fits = await e.frame().evaluate(() => {
        const row = document.querySelector('[role="tabpanel"]')
        return row ? row.scrollWidth <= row.clientWidth + 1 : false
      })
      assert(fits, `${id} fits a 1600 px window in Classic`)
      await e.kit.getByTestId('slides-bring-forward').first().click()
      await e.wait(500)
      assert.equal(await mode(e), 'classic', `a command on ${id} keeps Classic`)
    }
    await e.click(930, 520)
  }],
  ['zh-format-tab', async (e) => {
    void e
    const zh = await open({ which: e.which, query: 'locale=zh-CN&modes=classic,menus' })
    try {
      await fresh(zh, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 100 } }, { picture: true, frame: { x: 500, y: 100, width: 160, height: 120 } }])
      const english = async () => {
        const names = await zh.frame().evaluate(() =>
          [...document.querySelectorAll('[role="tabpanel"] button, [role="tabpanel"] input, [role="tabpanel"] label, .kui-popover button, .kui-popover .slides-menu-heading, .kui-popover .kui-color-menu-heading')]
            .filter((element) => element.getClientRects().length > 0)
            .map((element) => (element.getAttribute('aria-label') || element.getAttribute('title') || element.textContent || '').trim())
            .filter(Boolean),
        )
        return names.filter((name) => /[A-Za-z]{3,}/.test(name) && !/[一-鿿]/.test(name) && !/^#[0-9A-F]{6}$/i.test(name) && name !== '#RRGGBB')
      }
      for (const [x, y, id, menus] of [[200, 150, 'shapeFormat', ['slides-align', 'slides-shape-fill', 'slides-shape-outline', 'slides-rotate']], [580, 160, 'pictureFormat', ['slides-align', 'slides-picture-corrections', 'slides-picture-border']]]) {
        await zh.click(x, y)
        await tabIs(zh, id)
        assert.deepEqual(await english(), [], `${id}: no English button names`)
        for (const menu of menus) {
          await zh.kit.getByTestId(menu).first().click()
          await zh.wait(250)
          assert.deepEqual(await english(), [], `${id} › ${menu}: no English rows`)
          await zh.page.keyboard.press('Escape')
          await zh.wait(200)
        }
      }
      await zh.kit.getByTestId('ribbon-tab-home').click()
      await zh.kit.getByTestId('slides-arrange').first().click()
      await zh.wait(250)
      assert.deepEqual(await english(), [], 'Home › Arrange: no English rows')
      await zh.page.keyboard.press('Escape')
      assert.deepEqual(zh.errors, [])
    } finally {
      await zh.close()
    }
  }],
  // Every string the zh-CN page asked for has a zh-CN entry in Slide's catalog or kit-editor's,
  // Tessera's components' own keys included (NumberField's Mixed, a ColorMenu's rows, a ComboInput's
  // list): a development build notes each key it lacks (`window.slidesStrings`, strings.ts).
  ['zh-catalog', async (e) => {
    const zh = await open({ which: e.which, query: 'locale=zh-CN&modes=classic,menus' })
    try {
      const missing = () => zh.frame().evaluate(() => window.slidesStrings?.missing() ?? null)
      const shown = (id) => zh.kit.getByTestId(id).filter({ visible: true }).first()
      assert.deepEqual(await missing(), [], 'the page as it opens')
      await fresh(zh, [{ preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 100 }, text: 'Box' }, { preset: 'rect', frame: { x: 400, y: 300, width: 100, height: 50 } }])
      // Two shapes of different sizes: the size fields are blank as "Mixed".
      await zh.click(200, 150)
      await zh.page.keyboard.down('Shift')
      await zh.click(450, 325)
      await zh.page.keyboard.up('Shift')
      assert(await zh.until(async () => (await zh.state()).selected === 2), 'both shapes are selected')
      await zh.wait(400)
      assert.deepEqual(await missing(), [], 'Shape Format with two shapes of different sizes')
      await zh.click(200, 150)
      await zh.wait(300)
      await zh.kit.getByTestId('ribbon-tab-home').click()
      for (const box of ['slides-font', 'slides-font-size']) {
        await shown(`${box}-arrow`).click()
        await zh.wait(250)
        await press(zh, 'Escape', 200)
      }
      await shown('slides-font-color').click()
      await zh.wait(250)
      await zh.kit.getByTestId('slides-font-colors-hex').click()
      await zh.page.keyboard.type('zz')
      await press(zh, 'Escape', 200)
      await press(zh, 'Escape', 200)
      assert.deepEqual(await missing(), [], 'Home: the font and size lists, a colour menu')
      const at = await zh.toScreen(200, 150)
      await zh.page.mouse.click(at.x, at.y, { button: 'right' })
      await zh.wait(300)
      await press(zh, 'Escape', 200)
      await zh.kit.getByTestId('slides-slide-1').click({ button: 'right' })
      await zh.wait(300)
      await press(zh, 'Escape', 200)
      assert.deepEqual(await missing(), [], 'the shape and slide context menus')
      await zh.kit.getByTestId('kit-zoom').click()
      await zh.wait(200)
      await press(zh, 'Escape', 200)
      await zh.click(200, 150)
      await zh.kit.getByTestId('ribbon-tab-insert').click()
      await shown('slides-cmd-link.insert').click()
      await zh.kit.getByTestId('slides-link-dialog').waitFor()
      await press(zh, 'Escape', 300)
      await zh.click(930, 20)
      await zh.kit.getByTestId('ribbon-tab-view').click()
      await shown('slides-view-gridSettings').click()
      await zh.kit.getByTestId('slides-grid-dialog').waitFor()
      await press(zh, 'Escape', 300)
      assert.deepEqual(await missing(), [], 'the zoom field, the Link and Grid dialogs')
      await zh.kit.getByTestId('ribbon-tab-transitions').click()
      await zh.wait(300)
      await zh.click(200, 150)
      await zh.kit.getByTestId('ribbon-tab-animations').click()
      await zh.wait(300)
      assert.deepEqual(await missing(), [], 'the Transitions and Animations tabs')
      await zh.click(930, 20)
      await zh.kit.getByTestId('ribbon-tab-insert').click()
      await shown('slides-table').click()
      await zh.kit.getByTestId('slides-table-grid').locator('[data-cell="2x3"]').hover()
      await zh.kit.getByTestId('slides-table-grid').locator('[data-cell="2x3"]').click()
      assert(await zh.until(() => zh.kit.getByTestId('ribbon-tab-tableDesign').isVisible()), 'a table, selected')
      await zh.kit.getByTestId('ribbon-tab-tableDesign').click()
      await zh.wait(300)
      await zh.kit.getByTestId('ribbon-tab-tableLayout').click()
      await zh.wait(300)
      assert.deepEqual(await missing(), [], 'Insert › Table and the table tabs')
      assert.deepEqual(zh.errors, [])
    } finally {
      await zh.close()
    }
  }],
  ['alt-text-form', async (e) => {
    const [a] = await fresh(e, [{ preset: 'rect', frame: { x: 100, y: 100, width: 160, height: 100 } }])
    await e.ask('shape.altText', { ids: [a], altText: 'A red box' })
    await e.click(180, 150)
    await tabIs(e, 'shapeFormat', 'the selection brings Shape Format forward')
    await e.wait(400)
    const shape = async () => (await e.ask('shape.inspect', { id: a }))?.shape
    const field = e.kit.locator('#param-altText')
    const openForm = async () => {
      await e.kit.getByTestId('slides-cmd-shape.altText').first().click()
      await field.waitFor()
    }
    await openForm()
    assert.equal(await field.inputValue(), 'A red box', "the form shows the shape's own text")
    await e.kit.locator('#param-decorative').check()
    await e.kit.getByTestId('command-dialog-run').click()
    assert(await e.until(async () => (await shape()).decorative === true), 'the shape is marked decorative')
    assert.equal((await shape()).altText, 'A red box', 'and keeps its text')
    await openForm()
    assert.equal(await e.kit.locator('#param-decorative').isChecked(), true, 'the form shows the mark')
    await field.fill('')
    await e.kit.getByTestId('command-dialog-run').click()
    assert(await e.until(async () => !(await shape()).altText), 'an emptied field clears the text')
    assert.equal((await shape()).decorative, true, 'and leaves the mark')
  }],
]

await segments('format', list, (which) => open({ which }))
