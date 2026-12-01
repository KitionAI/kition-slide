// Escape releases the active tool, then a selection, in either display mode.
import assert from 'node:assert/strict'
import { open } from './hand/harness.mjs'

for (const mode of ['menus', 'classic']) {
  const e = await open({ query: `modes=${mode}&locale=en-US`, width: 1165 })
  try {
    const app = e.kit.locator('.kui-app')
    const surface = e.kit.getByTestId('kit-canvas-surface')
    const cursor = () => surface.evaluate((el) => getComputedStyle(el).cursor)
    await e.click(930, 20)
    await app.focus()
    assert.equal(await app.getAttribute('data-mode'), mode, 'the requested mode opens')
    const selectCursor = await cursor()
    await e.page.keyboard.press('r')
    assert(await e.until(async () => await cursor() === 'crosshair'), 'Rectangle is active')
    await e.page.keyboard.press('Escape')
    assert(await e.until(async () => await cursor() === selectCursor), 'Escape restores Select')
    assert.equal(await app.getAttribute('data-mode'), mode, 'putting the tool down keeps the mode')
    await e.page.keyboard.press('Tab')
    assert(await e.until(async () => (await e.state()).selected === 1), 'Select selects a shape')
    if ((await e.state()).editing) {
      await e.page.keyboard.press('Escape')
      assert(await e.until(async () => !(await e.state()).editing), 'Escape ends text editing first')
      assert.equal((await e.state()).selected, 1, 'the shape is still selected')
    }
    await e.page.keyboard.press('Escape')
    assert(await e.until(async () => (await e.state()).selected === 0), 'Escape releases the selection')
    assert.equal(await app.getAttribute('data-mode'), mode, 'clearing a selection keeps the mode')
    await e.page.keyboard.press('Escape')
    assert.equal(await app.getAttribute('data-mode'), mode, 'an idle Escape keeps the mode')
    assert.deepEqual(e.errors, [])
  } finally {
    await e.close()
  }
}
