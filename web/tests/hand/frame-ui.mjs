// The editor's frame and ribbon as the owner's review asked (S-UI1..9): the shared Ask Agent text,
// saving on its own, no catch-all More group, labelled Insert groups with two different symbol
// buttons, no controls that never work, effect galleries in the person's language with whole cells,
// a grid button whose name fits, and Rehearse on Slide Show with no Record tab. In Chinese, in a
// window 1280 px wide, Classic.
// node tests/hand/frame-ui.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const TABS = ['home', 'insert', 'draw', 'design', 'transitions', 'animations', 'slideShow', 'review', 'view']

/** Opens tab `id` and waits for its groups. */
async function tab(e, id) {
  await e.kit.getByTestId(`ribbon-tab-${id}`).click()
  await e.wait(300)
}

/** The shown ribbon's button names. */
const buttonNames = (e) => e.kit.locator('[role="tabpanel"] button').evaluateAll((items) => items.filter((item) => item.getClientRects().length).map((item) => item.getAttribute('aria-label') ?? item.textContent?.trim() ?? ''))

/** Whether the element shows its whole text: no part of it cut off on either axis. */
const whole = (locator) => locator.evaluate((element) => element.scrollWidth <= element.clientWidth + 1 && element.scrollHeight <= element.clientHeight + 1)

/** A shape on a new blank slide, selected by a click, as a person selects it. */
async function shapeSelected(e) {
  await e.agent([{ command: 'slide.new', params: { layout: 'Blank', at: 2 } }])
  await e.goto(2)
  await e.ask('shape.insert', { preset: 'rect', frame: { x: 100, y: 100, width: 200, height: 120 }, text: 'Box' })
  await e.click(200, 160)
  assert(await e.until(async () => (await e.state()).selected === 1), 'the box is selected')
}

const list = [
  // S-UI1: the top bar uses the shared "询问 Agent".
  ['ask-agent', async (e) => {
    assert.equal(await e.kit.getByRole('button', { name: '询问 Agent', exact: true }).count(), 1, 'the top bar says 询问 Agent')
    assert.equal(await e.kit.getByText('问 Agent', { exact: true }).count(), 0, 'and not 问 Agent')
  }],

  // S-UI3, S-UI5, S-UI9: no More Commands group, no control that never works, no Record tab.
  ['no-dead-controls', async (e) => {
    assert.equal(await e.kit.getByTestId('ribbon-tab-record').count(), 0, 'no Record tab')
    const gone = ['屏幕截图', '同义词库', '翻译', '语言', '讲义母版', '备注母版', '摄像头', '录制', '墨迹转形状', '墨迹转文本', '墨迹转公式', '更多']
    for (const id of TABS) {
      await tab(e, id)
      assert.equal(await e.kit.getByTestId('slides-more-commands').count(), 0, `${id}: no More menu`)
      assert.equal(await e.kit.locator('[role="tabpanel"] [data-ribbon-group="更多命令"]').count(), 0, `${id}: no More Commands group`)
      const names = await buttonNames(e)
      assert.deepEqual(names.filter((name) => gone.includes(name)), [], `${id}: none of the removed controls`)
    }
  }],

  // S-UI4: Insert's Text, Symbols and Media buttons show their names; Equation and Symbol differ.
  ['insert-labels', async (e) => {
    await tab(e, 'insert')
    const labelled = ['slides-insert-textBox', 'slides-cmd-artText.insert', 'slides-cmd-slide.headerFooter', 'slides-cmd-field.insertSlideNumber', 'slides-cmd-field.insertDateTime', 'slides-insert-equation', 'slides-cmd-symbol.insert', 'slides-insert-video', 'slides-insert-audio']
    for (const id of labelled) {
      const button = e.kit.getByTestId(id)
      assert.notEqual(await button.getAttribute('data-size'), 'icon', `${id} is not an icon alone`)
      assert((await button.innerText()).trim().length > 0, `${id} shows its name`)
    }
    assert.equal((await e.kit.getByTestId('slides-insert-equation').innerText()).trim(), '公式')
    assert.equal((await e.kit.getByTestId('slides-cmd-symbol.insert').innerText()).trim(), '符号')
    const icon = (id) => e.kit.getByTestId(id).locator('svg').first().innerHTML()
    assert.notEqual(await icon('slides-insert-equation'), await icon('slides-cmd-symbol.insert'), 'Equation and Symbol have different icons')
  }],

  // S-UI6, S-UI7: the galleries show whole cells, the effects' names in Chinese, and page to the rest.
  ['galleries', async (e) => {
    for (const [id, gallery] of [['design', 'slides-themes'], ['transitions', 'slides-transitions'], ['animations', 'slides-animations']]) {
      await tab(e, id)
      const box = await e.kit.getByTestId(gallery).boundingBox()
      const seen = new Set()
      for (let page = 0; page < 10; page += 1) {
        const cells = e.kit.getByTestId(gallery).locator('.slides-gallery-cells > button')
        const count = await cells.count()
        assert(count > 0, `${gallery}: cells`)
        for (let index = 0; index < count; index += 1) {
          const cell = cells.nth(index)
          const at = await cell.boundingBox()
          assert(at.x >= box.x - 1 && at.x + at.width <= box.x + box.width + 1, `${gallery}: cell ${index} is whole`)
          const name = (await cell.getAttribute('aria-label')) ?? ''
          seen.add(name)
          const label = cell.locator('span').last()
          if (await label.textContent()) assert(await whole(label), `${gallery}: ${name} shows whole`)
        }
        const next = e.kit.getByTestId(`${gallery}-next`)
        if (!(await next.count()) || (await next.isDisabled())) break
        await next.click()
        await e.wait(150)
      }
      if (id !== 'design') assert.deepEqual([...seen].filter((name) => /[A-Za-z]{3,}/.test(name)), [], `${gallery}: every name in Chinese`)
      if (id === 'design') assert(seen.has('Nocturne'), `${gallery}: Nocturne is reached (${[...seen].join(', ')})`)
      if (id === 'animations') assert(seen.has('出现') && seen.has('淡出'), `${gallery}: Appear and Fade Out by their Chinese names (${[...seen].join(', ')})`)
    }
  }],

  // S-UI8: View › the grid button's name shows whole.
  ['grid-label', async (e) => {
    await tab(e, 'view')
    const button = e.kit.getByTestId('slides-view-gridSettings')
    assert.equal((await button.innerText()).trim(), '网格设置…')
    assert(await whole(button.locator('span').last()), 'its name is not cut off')
  }],

  // S-UI9: Slide Show rehearses from the first slide or the current one.
  ['rehearse', async (e) => {
    await tab(e, 'slideShow')
    await e.kit.getByTestId('slides-rehearse').click()
    assert.equal(await e.kit.getByTestId('slides-rehearse-start').count(), 1, 'From Beginning')
    await e.kit.getByTestId('slides-rehearse-current').click()
    assert(await e.until(() => e.kit.getByTestId('slides-show').isVisible()), 'the rehearsal shows')
    await e.page.keyboard.press('Escape')
    assert(await e.until(async () => !(await e.kit.getByTestId('slides-show').isVisible())), 'and ends')
  }],

  // S-UI3: what the More groups held is in its own group, and works there.
  ['moved-commands', async (e) => {
    await tab(e, 'home')
    for (const id of ['slides-cmd-format.rtl', 'slides-cmd-format.paragraph', 'slides-cmd-shape.quickStyle']) assert.equal(await e.kit.getByTestId(id).count(), 1, `Home has ${id}`)
    await tab(e, 'insert')
    const before = (await e.state()).slides
    await e.kit.getByTestId('slides-cmd-slide.duplicate').click()
    assert(await e.until(async () => (await e.state()).slides === before + 1), 'Insert › Duplicate Slide adds a slide')
    assert.equal(await e.kit.getByTestId('slides-cmd-slide.fromOutline').count(), 1, 'Insert has Slides from Outline')
    await tab(e, 'review')
    for (const id of ['slides-comment-previous', 'slides-comment-next']) assert.equal(await e.kit.getByTestId(id).count(), 1, `Review has ${id}`)
    await shapeSelected(e)
    await tab(e, 'shapeFormat')
    for (const id of ['slides-cmd-shape.altText', 'slides-cmd-format.textOutline', 'slides-cmd-format.margins', 'slides-cmd-format.paragraph', 'slides-cmd-shape.quickStyle']) assert.equal(await e.kit.getByTestId(id).count(), 1, `Shape Format has ${id}`)
    // Animations › Move Earlier puts the selected shape's animation before the one ahead of it.
    const slide = (await e.state()).slide
    const shapes = (await e.ask('slide.inspect', { index: slide, select: false })).shapes
    const box = shapes[shapes.length - 1].id
    await e.ask('shape.insert', { preset: 'ellipse', frame: { x: 500, y: 300, width: 100, height: 100 } })
    const other = (await e.ask('slide.inspect', { index: slide, select: false })).shapes.at(-1).id
    await e.ask('animation.add', { effect: 'fade', ids: [other] })
    await e.ask('animation.add', { effect: 'fade', ids: [box] })
    await e.click(200, 160)
    await tab(e, 'animations')
    await e.kit.getByTestId('slides-animation-earlier').click()
    assert(await e.until(async () => (await e.ask('animation.get'))?.[0]?.shape === box), 'the box animates first')
    await e.kit.getByTestId('slides-animation-remove').click()
    assert(await e.until(async () => !(await e.ask('animation.get')).some((animation) => animation.shape === box)), 'Remove takes its animation off')
  }],

  // S-UI2: an edit saves itself; the top bar says Saved and offers no Save button.
  ['autosave', async (e) => {
    const name = await e.page.evaluate(() => [...window.devHost.files.keys()].find((file) => file.endsWith('.kslide')))
    const version = () => e.page.evaluate((file) => window.devHost.files.get(file)?.version ?? 0, name)
    assert(await e.until(async () => (await e.kit.getByTestId('slides-save').count()) === 0, 100), 'nothing unsaved to start with')
    const before = await version()
    await tab(e, 'home')
    await e.kit.getByTestId('slides-cmd-slide.new').click()
    assert(await e.until(async () => (await version()) > before, 60), `the new slide saves without Save (${before} → ${await version()})`)
    assert(await e.until(async () => (await e.kit.getByTestId('slides-save-state').getAttribute('data-state').catch(() => null)) === 'saved', 40), 'and the top bar says Saved')
    assert.equal(await e.kit.getByTestId('slides-save').count(), 0, 'no Save button left')
  }],
]

await segments('frame-ui', list, (which) => open({ which, query: 'modes=classic&locale=zh-CN', width: 1280, height: 900, autosave: true }))
