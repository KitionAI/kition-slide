// A viewer's screen (an attachment preview: `permissions: { mode: 'view' }` and `ui: { toolbar:
// 'none' }`): nothing on it invites editing. The notes area shows a slide's notes as text and is
// gone on a slide without notes; the slide's context menus hold only what reads (Copy, Select All);
// the floating toolbars stay away; and the status bar starts the slide show, since the ribbon is
// hidden. A person's mouse and keys only; the document is made beforehand by the host and saved.
// node tests/hand/viewer.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const NOTES = 'Speak to the second slide\nThen take questions'
/** A rectangle on the second slide, in slide points. */
const RECT = { preset: 'rect', frame: { x: 100, y: 100, width: 400, height: 120 }, text: 'Hello world' }
const ON_RECT = [300, 160]
const EMPTY = [800, 460]

const menu = (e) => e.kit.getByTestId('slides-context-menu')
const row = (e, id) => e.kit.getByTestId(`slides-cm-${id}`)

/** Right-clicks slide point (`x`, `y`) and waits for the menu. */
async function rightClick(e, x, y) {
  const at = await e.toScreen(x, y)
  await e.page.mouse.click(at.x, at.y, { button: 'right' })
  assert.ok(await e.until(() => menu(e).isVisible()), 'the context menu opens')
  await e.wait(150)
}

/** Closes the open context menu. */
async function closeMenu(e) {
  await e.page.keyboard.press('Escape')
  assert.ok(await e.until(async () => (await menu(e).count()) === 0), 'the context menu closes')
}

/**
 * Makes the document as an editor (a blank second slide with a rectangle and notes; the first
 * slide has none), saves it, and opens it again as a viewer with the ribbon tabs hidden.
 */
async function start(which) {
  const e = await open({ which, query: 'modes=classic&locale=en-US' })
  await e.setUp([{ command: 'slide.new', params: { layout: 'blank', at: 2 } }])
  await e.goto(1)
  await e.ask('shape.insert', RECT)
  await e.ask('slide.notes', { text: NOTES, id: (await e.inspected()).slides[1].id })
  assert.equal((await e.ask('slide.inspect', { index: 0, select: false }))?.notes ?? '', '', 'the first slide has no notes')
  await e.kit.getByTestId('slides-save').click()
  assert.ok(await e.until(async () => (await e.page.evaluate(() => window.devHost.files.get('Sample.kslide')?.version)) > 1), 'the slides are saved')
  const saved = await e.page.evaluate(() => Array.from(new Uint8Array(window.devHost.files.get('Sample.kslide').bytes)))
  const url = new URL(e.page.url())
  url.search = '?modes=classic&locale=en-US&role=viewer'
  await e.page.goto(url.href)
  await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
  await e.page.evaluate(async (bytes) => window.devHost.open('Viewer.kslide', new Uint8Array(bytes).buffer), saved)
  assert.ok(await e.until(async () => (await e.state()).slides === 3, 100), 'the viewer opens the saved slides')
  await e.until(() => e.kit.getByTestId('kit-canvas-surface').isVisible())
  // `ui: { toolbar: 'none' }` reaches the kit as hidden ribbon tabs (embed EM10).
  await e.page.evaluate(() => window.devHost.configure({ hide: ['tab:*'] }))
  assert.ok(await e.until(async () => (await e.kit.getByTestId('ribbon-tab-home').count()) === 0), 'the ribbon tabs are hidden')
  await e.wait(300)
  return e
}

await segments('viewer', [
  ['notes', async (e) => {
    await e.goto(0)
    // A slide without notes: no notes area, no "Click to add notes".
    assert.ok(await e.until(async () => (await e.kit.getByTestId('slides-notes').count()) === 0), 'a slide without notes shows no notes area')
    assert.equal(await e.kit.getByPlaceholder('Click to add notes').count(), 0, 'no invitation to type notes')
    assert.equal(await e.kit.locator('.slides-notes textarea').count(), 0, 'no text field for notes')
    // A slide with notes: its notes, as text that cannot be typed in.
    await e.goto(1)
    const notes = e.kit.getByTestId('slides-notes-text')
    assert.ok(await e.until(async () => (await notes.textContent()) === NOTES), 'the slide\'s notes are shown')
    assert.equal(await notes.evaluate((element) => element.tagName === 'DIV' && !element.isContentEditable), true, 'the notes are not a field')
    assert.equal(await e.kit.locator('.slides-notes textarea').count(), 0, 'no text field for notes')
  }],

  ['context-menu', async (e) => {
    await e.goto(1)
    // On the empty slide: Select All, and none of Background, Layout, Reset Slide, Grid and Guides, Ruler.
    await rightClick(e, ...EMPTY)
    for (const id of ['background', 'layout', 'reset', 'gridGuides', 'ruler', 'cut', 'copy', 'paste', 'pasteText']) {
      assert.equal(await row(e, id).count(), 0, `the slide's menu has no ${id}`)
    }
    assert.equal(await row(e, 'selectAll').isEnabled(), true, 'the slide\'s menu has Select All')
    await row(e, 'selectAll').click()
    assert.ok(await e.until(async () => (await e.state()).selected === 1), 'Select All selects the slide\'s objects')
    // On the selected object: Copy and Select All; nothing that edits.
    await rightClick(e, ...ON_RECT)
    for (const id of ['formatObject', 'delete', 'group', 'ungroup', 'bringToFront', 'sendToBack', 'link', 'editText', 'changeShape', 'setDefault', 'cut', 'paste', 'pasteText']) {
      assert.equal(await row(e, id).count(), 0, `the object's menu has no ${id}`)
    }
    assert.equal(await row(e, 'copy').isEnabled(), true, 'the object\'s menu has Copy')
    assert.equal(await row(e, 'selectAll').isEnabled(), true, 'the object\'s menu has Select All')
    await closeMenu(e)
    // No floating toolbar over the selection.
    assert.equal(await e.kit.getByTestId('slides-mini').count(), 0, 'no floating toolbar')
    assert.equal(await e.kit.getByTestId('slides-align-bar').count(), 0, 'no align bar')
  }],

  ['slide-show', async (e) => {
    await e.goto(1)
    const version = () => e.page.evaluate(() => window.devHost.files.get('Viewer.kslide')?.version)
    const before = await version()
    const start = e.kit.getByTestId('slides-status-show')
    assert.equal(await start.isVisible(), true, 'the status bar starts the slide show')
    await start.click()
    assert.ok(await e.until(() => e.kit.getByTestId('slides-show').isVisible()), 'the slide show starts')
    await e.page.keyboard.press('Escape')
    assert.ok(await e.until(async () => !(await e.kit.getByTestId('slides-show').isVisible().catch(() => false))), 'Escape ends the show')
    assert.equal((await e.state()).slide, 1, 'the viewer is back on the slide it showed from')
    assert.equal(await version(), before, 'nothing was written')
  }],

  ['responsive-sidebar', async (e) => {
    const panel = e.kit.getByTestId('slides-slides')
    const compact = async () => await panel.getAttribute('data-sidebar') === 'compact'
    await e.page.mouse.move(400, 400)
    const frame = e.page.locator('#kit')
    try {
      await frame.evaluate((node) => { node.style.width = '650px' })
      await e.page.evaluate(() => window.devHost.reload())
      assert(await e.until(compact), 'a narrow preview starts with small thumbnails')
      assert(await panel.getByRole('option', { name: 'Slide 2 of 3' }).isVisible(), 'the hidden page number remains accessible')
      await e.goto(1)
      assert.equal((await e.state()).slide, 1, 'a small thumbnail navigates directly')
      await e.page.mouse.move(400, 400)
      await e.kit.getByTestId('slides-more').focus()
      assert(await e.until(compact), 'the pointer has left the list')
      await e.page.keyboard.press('Tab')
      assert(await e.until(async () => await panel.getAttribute('data-sidebar') === 'floating'), 'tabbing into the list expands it')
      await frame.evaluate((node) => { node.style.width = '980px' })
      assert(await e.until(async () => await panel.getAttribute('data-sidebar') === 'docked'), 'the focused list docks when space permits')
      await frame.evaluate((node) => { node.style.width = '650px' })
      assert(await e.until(async () => await panel.getAttribute('data-sidebar') === 'floating'), 'the focused list stays expanded when space narrows again')
      await e.page.keyboard.press('ArrowDown')
      assert(await e.until(async () => (await e.state()).slide === 2), 'the expanded list takes the arrow keys')
      await e.page.keyboard.press('Delete')
      await e.page.keyboard.press('Escape')
      assert(await e.until(compact), 'Escape dismisses the floating list')
      assert.equal((await e.state()).slides, 3, 'the viewer cannot delete a slide')
    } finally {
      await frame.evaluate((node) => { node.style.width = '' })
    }
  }],
], start)
