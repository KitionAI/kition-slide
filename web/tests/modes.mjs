// The editor in each display mode, through the development host: node tests/modes.mjs [chromium|webkit]
import assert from 'node:assert/strict'
import { open } from './hand/harness.mjs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runModeSmoke } from '../../../kition-sdk/packages/kit-dev-host/src/modeSmoke.mjs'

await runModeSmoke({
  kit: 'kit.slide',
  config: new URL('../vite.config.ts', import.meta.url).pathname,
  browser: process.argv[2] === 'webkit' ? webkit : chromium,
  createServer,
})

const homeCommands = ['slides-cmd-edit.paste', 'slides-cmd-slide.new', 'slides-font', 'slides-font-size', 'slides-cmd-format.bold', 'slides-font-color', 'slides-shapes', 'slides-tool-textBox']
for (const width of [1440, 1024]) {
  const editor = await open({ width, query: 'locale=en-US' })
  try {
    const { kit } = editor
    assert.equal(await kit.locator('.kui-app').getAttribute('data-mode'), 'classic')
    await kit.getByTestId('ribbon-tab-home').click()
    const home = kit.locator('[role="tabpanel"]')
    // On the Classic ribbon, or in the panel of a group the ribbon folded to one button.
    const folded = home.locator('[data-testid^="kui-ribbon-collapsed-"]:not([data-testid^="kui-ribbon-collapsed-panel"])')
    for (const id of homeCommands) {
      const shown = () => kit.getByTestId(id).filter({ visible: true })
      for (let index = 0; (await shown().count()) === 0 && index < (await folded.count()); index += 1) {
        await editor.page.keyboard.press('Escape')
        await folded.nth(index).click()
        await editor.wait(200)
      }
      assert((await shown().count()) > 0, `${id} is reachable on Home at ${width} px`)
      await shown().first().hover({ trial: true })
      await editor.page.keyboard.press('Escape')
    }
    assert.deepEqual(editor.errors, [])
  } finally {
    await editor.close()
  }
}
