// The ribbon's menus in the default Classic mode: each of the
// eight menus a ribbon button opens shows its items, and choosing one does what it says.
// node tests/hand/menus.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

/** The ribbon's open menu. */
const openPopover = (kit) => kit.locator('.kui-popover').filter({ visible: true })

/** Opens the menu of the ribbon button `testId` on tab `tab`; answers its rows' sizes. */
async function openMenu(e, tab, testId) {
  const { kit, wait } = e
  await kit.getByTestId(`ribbon-tab-${tab}`).click()
  await wait(250)
  assert.equal(await kit.locator('.kui-app').getAttribute('data-mode'), 'classic', 'the editor opens in Classic')
  const trigger = kit.locator('[role="tabpanel"]').getByTestId(testId).filter({ visible: true })
  assert.equal(await trigger.count(), 1, `${testId} is on the ribbon itself`)
  await trigger.click()
  const menu = openPopover(kit)
  await e.until(() => menu.isVisible())
  const box = await menu.boundingBox()
  assert(box && box.height > 20, `${testId}: the menu has a height (${box?.height})`)
  const rows = await menu.locator('button').evaluateAll((items) => items.map((item) => item.getBoundingClientRect().height))
  assert(rows.length > 0 && rows.every((height) => height > 0), `${testId}: every row shows (${rows.length} rows, heights ${[...new Set(rows)].join('/')})`)
  return menu
}

async function shapeCount(e) {
  return ((await e.ask('slide.inspect', { index: (await e.state()).slide, select: false }))?.shapes ?? []).length
}

const list = [
  ['single-line-menus', async (e) => {
    const { kit, wait, until, setUp } = e
    // A shape selected, so Font Color has something to colour.
    await setUp([{ command: 'slide.new', params: { layout: 'blank', at: 3 } }, { command: 'shape.insert', params: { preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 120 }, text: 'Box' } }])
    await e.goto(2)
    await e.click(200, 160)
    assert(await until(async () => (await e.state()).selected === 1), 'the box is selected')

    // Home › Font Color: colours the selected shape's text.
    let menu = await openMenu(e, 'home', 'slides-font-color')
    await menu.getByRole('button', { name: '#FF0000', exact: true }).click()
    await wait(300)
    assert.equal(await openPopover(kit).count(), 0, 'Font Color closes on a choice')

    // Home › Shapes: picks the oval tool.
    menu = await openMenu(e, 'home', 'slides-shapes')
    await menu.getByTestId('slides-shape-ellipse').click()
    await wait(200)
    assert.equal(await openPopover(kit).count(), 0, 'Shapes closes on a choice')
    await e.page.keyboard.press('Escape')
    await wait(200)

    // Insert › Table, Shapes, Chart.
    const before = await shapeCount(e)
    menu = await openMenu(e, 'insert', 'slides-table')
    await menu.locator('button').first().click()
    await until(async () => (await shapeCount(e)) === before + 1)
    assert.equal(await shapeCount(e), before + 1, 'Insert › Table inserts a table')
    await openMenu(e, 'insert', 'slides-shapes')
    await e.page.keyboard.press('Escape')
    menu = await openMenu(e, 'insert', 'slides-chart-insert')
    await menu.locator('button').first().click()
    await until(async () => (await shapeCount(e)) === before + 2, 80)
    assert.equal(await shapeCount(e), before + 2, 'Insert › Chart inserts a chart')

    // Chart Design › Change Chart Type, with the chart just inserted selected.
    await until(() => kit.getByTestId('ribbon-tab-chartDesign').isVisible())
    menu = await openMenu(e, 'chartDesign', 'slides-chart-type')
    await e.page.keyboard.press('Escape')
    await wait(200)

    // View › Zoom: 200%.
    menu = await openMenu(e, 'view', 'slides-view-zoom')
    await menu.locator('button', { hasText: /^200%$/ }).click()
    await until(async () => (await e.zoom()) === 200)
    assert.equal(await e.zoom(), 200, 'View › Zoom › 200%')

    // Design › Colors.
    await openMenu(e, 'design', 'slides-theme-colors')
    await e.page.keyboard.press('Escape')
  }],

  ['colour-sets', async (e) => {
    const { kit, until, setUp, ask, page } = e
    const present = () => ask('theme.colors', {})
    const colours = () => openMenu(e, 'design', 'slides-theme-colors')
    /** The rows with a check mark, by test id. */
    const checked = (menu) => menu.locator('[role="menuitemcheckbox"][aria-checked="true"]').evaluateAll((rows) => rows.map((row) => row.dataset.testid))
    /** The colours a row shows beside its name, or a colour menu's swatch, as #RRGGBB. */
    const painted = (locator) => locator.evaluateAll((items) => items.map((item) => `#${getComputedStyle(item).backgroundColor.match(/\d+/g).slice(0, 3).map((part) => Number(part).toString(16).padStart(2, '0')).join('')}`.toUpperCase()))

    // Every set shows its colours; the one in use is marked, and no other.
    await setUp([{ command: 'theme.colors', params: { name: 'Ocean' } }])
    let menu = await colours()
    assert(await until(async () => (await checked(menu)).join() === 'slides-colors-Ocean'), `the presentation's set is marked: ${await checked(menu)}`)
    const { colorSchemes } = await ask('theme.list', {})
    for (const scheme of colorSchemes) {
      const shown = await painted(menu.getByTestId(`slides-colors-${scheme.name}`).locator('.slides-color-set > *'))
      assert.deepEqual(shown, scheme.colors.slice(0, 10).map((colour) => colour.rgb), `${scheme.name} shows its colours`)
    }
    await menu.getByTestId('slides-colors-Forest').click()
    assert(await until(async () => (await present()).name === 'Forest'), 'a click applies a set')
    menu = await colours()
    assert(await until(async () => (await checked(menu)).join() === 'slides-colors-Forest'), 'the mark moves to it')

    // Customize Colors: two colours changed from the ones in use, named and saved.
    await menu.getByTestId('slides-colors-customize').click()
    const dialog = kit.getByTestId('slides-colors-dialog')
    const forest = (await present()).colors
    assert(await until(async () => (await dialog.getByTestId('slides-colors-slot-accent1').textContent()) === forest.accent1.rgb), 'the dialog starts from the colours in use')
    await dialog.getByTestId('slides-colors-slot-accent1').click()
    await kit.getByTestId('slides-colors-slot-accent1-colors-hex').fill('0b6e4f')
    await page.keyboard.press('Enter')
    assert(await until(async () => (await dialog.getByTestId('slides-colors-slot-accent1').textContent()) === '#0B6E4F'), 'a typed colour is the slot\'s')
    await dialog.getByTestId('slides-colors-slot-accent2').click()
    await kit.getByTestId('slides-colors-slot-accent2-colors-standard').getByRole('button', { name: '#FF0000', exact: true }).click()
    assert(await until(async () => (await dialog.getByTestId('slides-colors-slot-accent2').textContent()) === '#FF0000'), 'a picked colour is the slot\'s')
    const name = dialog.getByTestId('slides-colors-name')
    assert.equal(await name.inputValue(), 'Custom 1', 'a new set has a name to start with')
    await name.fill('ocean')
    assert.equal(await dialog.getByTestId('slides-colors-save').isDisabled(), true, 'a built-in set keeps its name')
    await name.fill('House')
    assert.equal((await present()).name, 'Forest', 'nothing changes before Save')
    await dialog.getByTestId('slides-colors-save').click()
    assert(await until(async () => (await dialog.count()) === 0), 'Save closes the dialog')
    const house = await present()
    assert.deepEqual([house.name, house.colors], ['House', { ...forest, accent1: { rgb: '#0B6E4F' }, accent2: { rgb: '#FF0000' } }], 'the presentation has the set')

    // The set is in the list, marked, and the colour menus offer its colours.
    menu = await colours()
    assert(await until(async () => (await checked(menu)).join() === 'slides-colors-own-House'), `the new set is marked: ${await checked(menu)}`)
    await page.keyboard.press('Escape')
    await setUp([{ command: 'slide.new', params: { layout: 'blank', at: 3 } }, { command: 'shape.insert', params: { preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 120 }, text: 'Box' } }])
    await e.goto(2)
    await e.click(200, 160)
    menu = await openMenu(e, 'home', 'slides-font-color')
    const offered = (colour) => painted(menu.locator(`[data-color="${colour}"]`))
    assert(await until(async () => (await offered('accent1'))[0] === '#0B6E4F' && (await offered('accent2'))[0] === '#FF0000'), `Font Color offers the set: ${await offered('accent1')}`)
    await page.keyboard.press('Escape')

    // Colours of no set listed have a row of their own.
    await setUp([{ command: 'theme.colors', params: { colors: { accent3: { rgb: '#123456' } } } }])
    menu = await colours()
    assert(await until(async () => (await checked(menu)).join() === 'slides-colors-present'), `changed colours are marked as the presentation's: ${await checked(menu)}`)
    await page.keyboard.press('Escape')

    // In a dark theme text is the light colour, and the colour menus show it so.
    await setUp([{ command: 'theme.set', params: { name: 'Nocturne' } }])
    await e.click(200, 160)
    menu = await openMenu(e, 'home', 'slides-font-color')
    assert(await until(async () => (await offered('text1'))[0] === '#FFFFFF' && (await offered('background1'))[0] === '#121826'), `Text 1 shows the light colour: ${await offered('text1')}, ${await offered('background1')}`)
    await page.keyboard.press('Escape')

    // The set is kept for other presentations: it is there after the editor opens again.
    await page.evaluate(() => window.devHost.reload())
    assert(await until(() => kit.getByTestId('kit-canvas-surface').isVisible()), 'the editor opens again')
    assert(await until(async () => (await present())?.name !== undefined), 'the engine answers')
    menu = await colours()
    await menu.getByTestId('slides-colors-own-House').click()
    assert(await until(async () => (await present()).name === 'House'), 'a kept set is applied')
    assert.deepEqual((await present()).colors, house.colors, 'with all its colours')
    menu = await colours()
    await menu.getByTestId('slides-colors-remove-House').click()
    assert(await until(async () => (await menu.getByTestId('slides-colors-own-House').count()) === 0), 'Remove takes it out of the list')
    assert(await until(async () => (await checked(menu)).join() === 'slides-colors-present'), 'the presentation keeps its colours')
    await page.keyboard.press('Escape')
  }],
]

await segments('menus', list, (which) => open({ which, query: 'locale=en-US' }))
