// Comments are threads in the slides (owner decision S5, 2026-12-03), even where the host keeps
// comment threads of its own: node tests/comments.mjs [chromium|webkit]. A mocked host
// (tests/comments/host.html) offers `comment-anchors` and serves `comment.create`; the editor does
// not declare `comment-anchors`, so it never sends the host an anchor and shows none of the host's
// threads. New Comment opens the frame's panel; a thread is written into the slides, marked on the
// canvas and on its slide's thumbnail, follows its shape, is in the saved .kslide and is written to
// a .pptx as a PowerPoint comment; a viewer sees it after reopening. A marker at a point on the
// slide is dragged to another point, one on a shape stays at its shape, and Show Comments shows and
// hides the markers with the panel.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const hostState = () => page.evaluate(() => ({ created: window.commentsHost.created, activated: window.commentsHost.activated }))
const command = (name, params = {}) => page.evaluate(async ([c, p]) => (await window.commentsHost.connection.ai.run([{ command: c, params: p }], false)).completed[0]?.result ?? null, [name, params])
/** Runs one of the editor's own commands as the host does for the person (origin "system", Kit UI protocol 2.7): an agent no longer runs it. */
const host = (name, params = {}) => page.evaluate(async ([c, p]) => (await window.commentsHost.connection.ai.run([{ command: c, params: p }], false, { origin: 'system' })).completed[0]?.result ?? null, [name, params])
const near = (a, b, within = 24) => Math.abs(a - b) <= within

async function openAs(role) {
  await page.goto(`${origin}/tests/comments/host.html?modes=classic${role ? `&role=${role}` : ''}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(1500)
  return page.frameLocator('#kit')
}

try {
  let kit = await openAs(null)
  await kit.getByTestId('slides-slide-1').click()
  await until(async () => (await kit.getByTestId('slides-status').textContent())?.includes('2'))

  // Slide 2 is fitted with its 40 pt margin; the first box is at slide (60..250, 220..340).
  const zoomOf = async () => Number((await kit.getByTestId('kit-zoom').inputValue())?.replace('%', '')) / 100
  const slideToScreen = async (x, y) => {
    const canvas = await kit.getByTestId('kit-canvas-surface').boundingBox()
    const zoom = await zoomOf()
    return { x: canvas.x + canvas.width / 2 - (1040 / 2) * zoom + (40 + x) * zoom, y: canvas.y + canvas.height / 2 - (620 / 2) * zoom + (40 + y) * zoom }
  }
  const box = await slideToScreen(155, 280)
  await page.mouse.click(box.x, box.y)
  await until(async () => (await kit.locator('.kui-status-bar').textContent())?.includes('selected'))

  // New Comment: the frame's panel, never the host's composer.
  await kit.getByTestId('ribbon-tab-review').click()
  const button = kit.getByTestId('slides-new-comment')
  step('offers Comment to a person who may comment', await button.isEnabled())
  await button.click()
  step('New Comment opens the frame\'s comments panel', await until(async () => (await kit.getByTestId('slides-comments-panel').count()) > 0))
  await page.waitForTimeout(400)
  step('sends the host no anchor', (await hostState()).created.length === 0, JSON.stringify((await hostState()).created))
  await kit.locator('.kui-app').press('Escape')

  // A thread on the selected shape is written into the slides.
  const added = await command('comment.add', { body: 'Look at this box' })
  const threads = (await command('comment.list')) ?? []
  step('the thread is in the slides', threads.length === 1 && JSON.stringify(threads).includes('Look at this box'), JSON.stringify(threads))
  const markers = kit.locator('[data-testid^="slides-comment-marker-"]:not([data-testid^="slides-comment-marker-thumb-"]):not([data-testid="slides-comment-markers"])')
  step('marks the thread on the canvas', await until(async () => (await markers.count()) === 1))
  const corner = await slideToScreen(250, 220)
  const placed = await markers.first().boundingBox()
  step('the marker sits at the shape\'s corner', placed && near(placed.x, corner.x) && near(placed.y + placed.height, corner.y), JSON.stringify({ placed, corner }))
  step('marks the thread on its thumbnail', await until(async () => (await kit.getByTestId('slides-slide-1').locator('[data-testid^="slides-comment-marker-thumb-"]').count()) === 1))

  // The shape moves: the marker follows.
  const zoom = await zoomOf()
  await host('shape.move', { dx: 100, dy: 0 })
  step('the marker follows the shape when it moves', await until(async () => near((await markers.first().boundingBox()).x, placed.x + 100 * zoom, 4)))

  // The host's own threads are not the editor's to mark.
  await page.evaluate(() => window.commentsHost.show([{ id: 'hosted', anchor: { page: '1' }, resolved: false, count: 1 }]))
  await page.waitForTimeout(600)
  step('shows none of the host\'s threads', (await kit.locator('[data-testid*="hosted"]').count()) === 0)

  // Written to a .pptx as a PowerPoint comment.
  const pptx = await host('file.saveBytes', { format: 'pptx' })
  const bytes = Buffer.from(pptx?.data ?? '', 'base64').toString('latin1')
  step('a .pptx carries the thread as a PowerPoint comment', /ppt\/comments\//.test(bytes), String(added?.id ?? ''))

  // A thread at a point on the slide is dragged to another point; one on a shape stays at its shape.
  const loose = await command('comment.add', { body: 'Here', anchor: { page: '1', point: { x: 500, y: 300 } } })
  const looseMarker = kit.getByTestId(`slides-comment-marker-${loose?.id}`)
  step('marks a thread at a point', await until(async () => (await looseMarker.count()) === 1))
  const pointOf = async (id) => ((await command('comment.list')) ?? []).find((thread) => thread.id === id)?.anchor
  const dragBy = async (target, dx, dy) => {
    const at = await target.boundingBox()
    await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2)
    await page.mouse.down()
    for (let i = 1; i <= 5; i += 1) await page.mouse.move(at.x + at.width / 2 + (dx * i) / 5, at.y + at.height / 2 + (dy * i) / 5)
    await page.mouse.up()
  }
  const dragZoom = await zoomOf()
  await dragBy(looseMarker, 60, 40)
  step(
    'a marker at a point is dragged to another point',
    await until(async () => {
      const anchor = await pointOf(loose?.id)
      return near(anchor?.point?.x, 500 + 60 / dragZoom, 3) && near(anchor?.point?.y, 300 + 40 / dragZoom, 3)
    }),
    JSON.stringify(await pointOf(loose?.id)),
  )
  const onShape = await pointOf(added?.id)
  await dragBy(markers.first(), 60, 40)
  await page.waitForTimeout(400)
  step('a marker on a shape stays on its shape', JSON.stringify(await pointOf(added?.id)) === JSON.stringify(onShape), JSON.stringify(await pointOf(added?.id)))
  await command('comment.delete', { id: loose?.id })

  // Show Comments (the comments panel) shows and hides the markers with it.
  await kit.getByTestId('ribbon-tab-review').click()
  const showComments = kit.getByTestId('slides-show-comments')
  const panelShown = async () => (await kit.getByTestId('slides-comments-panel').count()) > 0
  if (!(await panelShown())) {
    await showComments.click()
    await until(panelShown)
  }
  await showComments.click()
  step('turning comments off hides the markers', await until(async () => (await markers.count()) === 0 && !(await panelShown())))
  step('and the thumbnails\' markers', await until(async () => (await kit.getByTestId('slides-slide-1').locator('[data-testid^="slides-comment-marker-thumb-"]').count()) === 0))
  await showComments.click()
  step('turning them on shows the markers again', await until(async () => (await markers.count()) === 1 && (await panelShown())))

  // Saved, then opened again by a viewer: the thread is in the file, marked, and the viewer is
  // not offered Comment.
  const saved = await page.evaluate(() => window.commentsHost.connection.save())
  step('saves through the host', saved.saved === true, JSON.stringify(saved))
  await page.evaluate(() => window.commentsHost.reopen('viewer'))
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(1500)
  kit = page.frameLocator('#kit')
  await kit.getByTestId('ribbon-tab-review').click()
  step('a viewer is not offered Comment', !(await kit.getByTestId('slides-new-comment').isEnabled()))
  step('a viewer sees the thread after reopening', ((await command('comment.list')) ?? []).length === 1)
  await kit.getByTestId('slides-slide-1').click()
  step('and its marker', await until(async () => (await markers.count()) === 1))
  step('the host was never asked for a thread', (await hostState()).created.length === 0)
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
