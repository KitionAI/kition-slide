// Exercise the negotiated external review mode against a file that already has a comment.
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (process.argv[2] === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const kit = page.frameLocator('#kit')
const ready = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
const command = (name, params = {}) => page.evaluate(async ([command, params]) =>
  (await window.commentsHost.connection.ai.run([{ command, params }], false, { origin: 'system' })).completed[0]?.result, [name, params])
const review = () => kit.getByTestId('ribbon-tab-review').click()
const newComment = kit.getByTestId('slides-new-comment')
const pick = kit.getByTestId('slides-comment-pick')
const setPicking = (on) => page.evaluate((active) => window.commentsHost.connection.hostComments.setPicking(active), on)
const startPicking = async () => assert.equal(await setPicking(true), true)
const reveal = (anchor, id) => page.evaluate(([at, thread]) => window.commentsHost.connection.hostComments.reveal(at, thread), [anchor, id])
const viewTab = () => kit.getByTestId('ribbon-tab-view').click()
const showView = (mode) => kit.getByTestId(`slides-view-${mode}`).click()
const reopen = async (role) => {
  await page.evaluate((value) => window.commentsHost.reopen(value, true), role)
  await ready()
  await kit.getByTestId('slides-slide-1').click()
  await kit.locator('[data-testid="slides-slide-1"][data-current="true"]').waitFor()
  await review()
}

try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/tests/comments/host.html?modes=classic`)
  await ready()
  await command('comment.add', { body: 'Read this in the presentation' })
  assert.equal((await page.evaluate(() => window.commentsHost.connection.save())).saved, true)
  const [source, slideId] = (await command('file.inspect')).slides.map(({ id }) => id)
  const firstSlide = { page: '0', ids: [source] }

  // A host sends its full list as soon as mount resolves. No click or command should be necessary.
  const first = await page.evaluate(async (anchor) => {
    const host = window.commentsHost
    await host.reopen('commenter', true, true)
    const controls = host.connection.hostComments
    if (!controls?.canCreate || !controls.reveal || !controls.setPicking) throw Error('Host review was not negotiated')
    host.show([{ id: 'first', anchor, resolved: false, count: 1 }])
    return Promise.all([host.locate([anchor]), controls.captureSelection(), controls.reveal(anchor, 'first')])
  }, firstSlide)
  assert.deepEqual(first[0], [true])
  assert.equal(first[1]?.page, '0')
  assert.deepEqual(first[1]?.ids, firstSlide.ids)
  assert.equal(first[2], true)
  await kit.getByTestId('slides-host-comment-marker-first').waitFor()
  await page.waitForFunction(() => !!window.commentsHost.resumeView)
  await page.evaluate(() => window.commentsHost.resumeView())
  await kit.getByTestId('slides-zoom-in').click()
  await page.waitForFunction(() => !!window.commentsHost.writtenView)
  assert.equal(await page.evaluate(() => window.commentsHost.writtenView.index), 0)
  assert.equal((await command('file.inspect')).selection.slide, 0)
  await page.evaluate(() => window.commentsHost.show([]))
  await kit.getByTestId('slides-host-comment-marker-first').waitFor({ state: 'hidden' })
  console.log('PASS immediate show, locate, capture and reveal take precedence over a delayed saved view')

  // A reviewer may start host threads on a read-only deck. A picker consumes only one gesture.
  await reopen('commenter')
  const original = await command('comment.list')
  assert.equal(original.length, 1)
  assert(await newComment.isEnabled())
  await newComment.click()
  await page.waitForFunction(() => window.commentsHost.created.length === 1)
  const slide = await page.evaluate(() => window.commentsHost.created[0])
  assert.deepEqual(await page.evaluate(() => window.commentsHost.connection.hostComments.captureSelection()), slide)
  assert.equal(slide.page, '1')
  assert.deepEqual(slide.ids, [slideId])
  assert(!slide.point)

  await startPicking()
  await pick.press('Escape')
  await pick.waitFor({ state: 'hidden' })
  await page.waitForFunction(() => window.commentsHost.picking.length === 2)
  assert.deepEqual(await page.evaluate(() => window.commentsHost.picking), [true, false])
  assert.equal(await page.evaluate(() => window.commentsHost.created.length), 1)
  await startPicking()
  await pick.waitFor()
  assert.equal(await setPicking(false), true)
  await pick.waitFor({ state: 'hidden' })
  console.log('PASS slide anchor and keyboard cancellation')

  const clickAt = async (x, y) => {
    await startPicking()
    await pick.waitFor()
    const box = await pick.boundingBox()
    await page.mouse.click(box.x + box.width * x / 960, box.y + box.height * y / 540)
    await pick.waitFor({ state: 'hidden' })
  }
  await clickAt(155, 280)
  const marker = kit.getByTestId('slides-host-comment-marker-thread-2')
  await marker.waitFor()
  const shape = await page.evaluate(() => window.commentsHost.created[1])
  assert.equal(shape.page, '1')
  assert.equal(shape.field, 'shape')
  assert.match(shape.ids[0], /^shape:[0-9a-f]{32}$/i)
  await marker.press('Enter')
  await page.waitForFunction(() => window.commentsHost.activated[0] === 'thread-2')
  const thumb = kit.getByTestId('slides-host-comment-marker-thumb-thread-2')
  await thumb.click()
  await page.waitForFunction(() => window.commentsHost.activated[1] === 'thread-2')
  await clickAt(840, 480)
  await kit.getByTestId('slides-host-comment-marker-thread-3').waitFor()
  const point = await page.evaluate(() => window.commentsHost.created[2])
  assert.deepEqual(point.ids, [slideId])
  assert.equal(point.field, 'point')
  assert(Math.abs(point.point.x - 840 / 960) < 0.005 && Math.abs(point.point.y - 480 / 540) < 0.005)
  const at = await page.evaluate(() => window.commentsHost.positions[2])
  assert(at.x > 0 && at.y > 0)
  assert.deepEqual(await command('comment.list'), original)
  assert.equal((await command('file.inspect')).dirty, false)
  console.log('PASS shape and point picks, canvas and thumbnail activation, no document change')

  const missing = { page: '1', field: 'shape', ids: ['shape:deleted'] }
  const unsupported = { ...slide, range: { start: 1, end: 2 } }
  assert.deepEqual(await page.evaluate((anchors) => window.commentsHost.locate(anchors), [shape, point, slide, missing, unsupported, { page: '1' }]), [true, true, true, false, false, false])
  await kit.getByTestId('slides-slide-0').click()
  await marker.waitFor({ state: 'hidden' })
  assert.equal(await reveal(missing), false)
  assert.equal(await reveal(unsupported), false)
  assert.equal((await command('file.inspect')).selection.slide, 0)
  assert.equal(await reveal(shape, 'thread-2'), true)
  await marker.waitFor()
  if (process.env.COMMENT_SCREENSHOT) await page.locator('#kit').screenshot({ path: process.env.COMMENT_SCREENSHOT })
  console.log('PASS batched location and reveal')

  // In an editable review, new comments still go only to the host. A viewer sees existing
  // markers on both layers, even if their identifiers collide, and cannot start a discussion.
  await reopen(null)
  await page.evaluate(() => window.commentsHost.show(window.commentsHost.threads))
  await marker.waitFor()
  await startPicking()
  await pick.press('Enter')
  await page.waitForFunction(() => window.commentsHost.created.length === 4)
  await assert.rejects(command('comment.delete', { all: true }))
  for (const op of [
    { op: 'set', target: original[0].id, field: 'resolved', value: true },
    { op: 'text.set', target: original[0].comments[0].id, field: 'body', text: 'Edited' },
  ]) {
    await assert.rejects(page.evaluate((op) => window.commentsHost.connection.model.batch({ ops: [op] }), op), /read-only/)
  }
  assert.deepEqual(await command('comment.list'), original)
  assert.equal((await command('file.inspect')).dirty, false)
  const corner = await marker.boundingBox()
  await page.mouse.click(corner.x - 75, corner.y + 70)
  await kit.locator('.kui-status-bar').getByText(/selected/i).first().waitFor()
  await review()
  await newComment.click()
  await page.waitForFunction(() => window.commentsHost.created.length === 5)
  assert.deepEqual(await page.evaluate(() => window.commentsHost.created[4]), shape)
  const initialX = (await marker.boundingBox()).x
  await command('shape.move', { dx: 60, dy: 0 })
  await page.waitForFunction((x) => {
    const frame = document.getElementById('kit').contentDocument
    const pin = frame.querySelector('[data-testid="slides-host-comment-marker-thread-2"]')
    return pin && pin.getBoundingClientRect().x > x + 20
  }, initialX)

  const expectRevealedSlide = async (to) => {
    const inspected = await command('file.inspect')
    assert.equal(inspected.slides[to - 1].id, slideId)
    assert.equal(inspected.selection.slide, to - 1)
    await marker.waitFor()
  }
  // Exercise the order in which the host moves the slide after navigation has finished.
  // Restoring the person's editor state after that command must follow the slide's id.
  assert.equal(await reveal(shape, 'thread-2'), true)
  for (const to of [1, 2]) {
    await command('slide.move', { ids: [slideId], to })
    await expectRevealedSlide(to)
  }

  // Also race a reorder with navigation from a different slide for each anchor type.
  for (const [anchor, to] of [[shape, 1], [slide, 2], [point, 1], [shape, 2]]) {
    assert.equal(await reveal(firstSlide), true)
    const found = await page.evaluate(async ([anchor, id, to]) => {
      const host = window.commentsHost.connection
      const [found] = await Promise.all([
        host.hostComments.reveal(anchor),
        host.ai.run([{ command: 'slide.move', params: { ids: [id], to } }], false, { origin: 'system' }),
      ])
      return found
    }, [anchor, slideId, to])
    assert.equal(found, true)
    await expectRevealedSlide(to)
  }
  console.log('PASS a concurrent reorder preserves the revealed slide, shape or point')

  // Leaving the canvas cancels once, even if Escape is pressed after the view is gone.
  const ended = await page.evaluate(() => window.commentsHost.picking.length)
  await startPicking()
  await pick.waitFor()
  await viewTab()
  await showView('sorter')
  await pick.waitFor({ state: 'hidden' })
  await page.keyboard.press('Escape')
  await page.waitForFunction((before) => window.commentsHost.picking.length === before + 2, ended)
  await showView('normal')
  await marker.waitFor()
  assert.equal(await pick.count(), 0)
  assert.deepEqual(await page.evaluate((before) => window.commentsHost.picking.slice(before), ended), [true, false])
  await showView('master')
  await kit.getByTestId('slides-master-list').waitFor()
  assert.equal(await setPicking(true), false)
  assert.equal(await pick.count(), 0)
  await viewTab()
  await showView('normal')
  await marker.waitFor()
  await showView('reading')
  const show = kit.getByTestId('slides-show')
  await show.waitFor()
  assert.equal(await setPicking(true), false)
  assert.equal(await reveal(firstSlide), true)
  await show.waitFor({ state: 'hidden' })
  assert.equal((await command('file.inspect')).selection.slide, 0)
  console.log('PASS view changes cancel picking, unsupported views refuse picks, reveal exits reading mode')

  // The default cut and a slide-list cut must leave the document and clipboard intact.
  await kit.getByTestId('slides-slide-0').click()
  await assert.rejects(command('edit.cut', { scope: 'slides' }), /read-only/)
  await assert.rejects(command('edit.cut'), /read-only/)
  assert.deepEqual(await kit.locator('body').evaluate((body) => {
    const data = new DataTransfer()
    data.setData('text/plain', 'keep')
    const cut = new Event('cut', { bubbles: true, cancelable: true })
    Object.defineProperty(cut, 'clipboardData', { value: data })
    body.dispatchEvent(cut)
    return [cut.defaultPrevented, ...data.types]
  }), [true, 'text/plain'])
  assert.equal((await command('file.inspect')).slides.length, 2)
  assert.deepEqual(await command('comment.list'), original)
  console.log('PASS cutting a protected slide preserves its thread and the clipboard')

  await command('edit.copy', { scope: 'slides' })
  await command('edit.paste', { scope: 'slides' })
  await command('slide.duplicate', { ids: [source] })
  assert.equal((await command('file.inspect')).slides.length, 4)
  assert.deepEqual(await command('comment.list'), original)
  assert.equal(await reveal(point), true)
  assert.equal((await command('file.inspect')).selection.slide, 3)
  await command('slide.delete', { ids: [slideId] })
  assert.deepEqual(await page.evaluate((anchors) => window.commentsHost.locate(anchors), [slide, point, shape]), [false, false, false])
  const remaining = (await command('file.inspect')).selection.slide
  assert.equal(await reveal(slide), false)
  assert.equal(await reveal(point), false)
  assert.equal((await command('file.inspect')).selection.slide, remaining)
  await marker.waitFor({ state: 'hidden' })
  console.log('PASS old page numbers cannot redirect a deleted slide or point')
  assert.equal((await page.evaluate(() => window.commentsHost.connection.save())).saved, true)
  await reopen('viewer')
  assert.deepEqual(await command('comment.list'), original)
  console.log('PASS copying slides preserves the single file thread after save and reopen')
  assert(!(await newComment.isEnabled()))
  assert.deepEqual(await page.evaluate(() => {
    const controls = window.commentsHost.connection.hostComments
    return [controls.canCreate, typeof controls.setPicking]
  }), [false, 'undefined'])
  const id = original[0].id
  await page.evaluate(([id, anchor]) => window.commentsHost.show([{ id, anchor, resolved: false, count: 1 }]), [id, firstSlide])
  assert.equal(await reveal(firstSlide), true)
  await kit.getByTestId(`slides-comment-marker-${id}`).waitFor()
  await kit.getByTestId(`slides-host-comment-marker-${id}`).click()
  await page.waitForFunction((id) => window.commentsHost.activated.includes(id), id)
  assert.equal(await pick.count(), 0)
  assert.equal(await page.evaluate(() => window.commentsHost.created.length), 5)
  assert.deepEqual(errors, [])
  console.log('PASS editing and viewing permissions, document and host ids remain separate')
} finally {
  await browser.close()
  await server.close()
}
