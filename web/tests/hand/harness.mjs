// What the hand tests share (web/tests/hand/*.mjs): a Vite server and one browser on dev.html, a
// person's input (page.mouse, page.keyboard), and reads that are no input of a person (the engine's
// state through the development host's connection, run as the host, the overlays drawn on the canvas).
// A test file runs its segments in order; `node tests/hand/<file>.mjs <chromium|webkit> [segment…]`
// runs only the named ones (a regression case names its segment).
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

/**
 * Init script for every frame: records the paths drawn on the editor's canvas surface (the slide is
 * one drawImage, the engine's overlays the paths after it), so a test reads how a handle looks
 * without reading pixels. `window.__hand.frame` is the last frame's operations; `puts` counts the
 * slide images put into frames (the slide drawn again); `draws` counts the canvas's redraws (each
 * one drawImage of the slide), and `sent` names every message the page sent to the engine's worker
 * (`render`, `renderArea`, `tool:pointer`, `execute:format.state`, `invoke:slideStamps`, …).
 */
const RECORD_OVERLAYS = () => {
  if (window.__TRACE_KEYS !== undefined) return
  window.__TRACE_KEYS = []
  document.addEventListener('keydown', (event) => window.__TRACE_KEYS.push(`${event.key}@${document.activeElement?.className?.toString().split(' ')[0] || document.activeElement?.tagName}`), true)
  window.addEventListener('keydown', (event) => window.__TRACE_KEYS.push(`${event.key}:${event.defaultPrevented ? 'taken' : 'free'}`))
  const P = window.CanvasRenderingContext2D?.prototype
  if (!P) return
  const state = (window.__hand = { frame: [], current: [], puts: 0, draws: 0, sent: [] })
  // Every message to a worker (the engine's): what the page asked of the engine, in order.
  const post = window.Worker?.prototype?.postMessage
  if (typeof post === 'function') {
    window.Worker.prototype.postMessage = function (...args) {
      try {
        const request = args[0]?.request
        if (request?.method) {
          const detail = request.name ?? request.command ?? ''
          const size = typeof request.width === 'number' ? ` ${request.width}x${request.height}` : ''
          state.sent.push(`${request.method}${detail ? `:${detail}` : ''}${size}`)
          if (state.sent.length > 5000) state.sent.splice(0, 1000)
        }
      } catch {}
      return post.apply(this, args)
    }
  }
  // Every slide image put into a frame (the slide drawn again), on any canvas.
  for (const proto of [P, window.OffscreenCanvasRenderingContext2D?.prototype]) {
    const original = proto?.putImageData
    if (typeof original !== 'function') continue
    proto.putImageData = function (...args) {
      state.puts += 1
      return original.apply(this, args)
    }
  }
  const surface = (ctx) => ctx.canvas?.classList?.contains('kui-canvas-surface')
  const wrap = (name, record) => {
    const original = P[name]
    if (typeof original !== 'function') return
    P[name] = function (...args) {
      try {
        if (surface(this)) record(this, args)
      } catch {}
      return original.apply(this, args)
    }
  }
  const at = (ctx, x, y) => {
    const m = ctx.getTransform()
    const d = window.devicePixelRatio || 1
    return [(m.a * x + m.c * y + m.e) / d, (m.b * x + m.d * y + m.f) / d]
  }
  wrap('drawImage', () => {
    state.draws += 1
    state.frame = state.current
    state.current = []
  })
  wrap('putImageData', () => {
    state.frame = state.current
    state.current = []
  })
  wrap('beginPath', () => state.current.push({ op: 'begin' }))
  wrap('arc', (ctx, a) => state.current.push({ op: 'arc', at: at(ctx, a[0], a[1]), r: a[2] }))
  wrap('moveTo', (ctx, a) => state.current.push({ op: 'move', at: at(ctx, a[0], a[1]) }))
  wrap('lineTo', (ctx, a) => state.current.push({ op: 'line', at: at(ctx, a[0], a[1]) }))
  wrap('rect', (ctx, a) => state.current.push({ op: 'rect', at: at(ctx, a[0], a[1]), w: a[2], h: a[3] }))
  wrap('fill', (ctx) => state.current.push({ op: 'fill', style: String(ctx.fillStyle) }))
  wrap('stroke', (ctx) => state.current.push({ op: 'stroke', style: String(ctx.strokeStyle), width: ctx.lineWidth }))
  wrap('fillRect', (ctx, a) => state.current.push({ op: 'fillRect', at: at(ctx, a[0], a[1]), w: a[2], h: a[3], style: String(ctx.fillStyle) }))
  wrap('strokeRect', (ctx, a) => state.current.push({ op: 'strokeRect', at: at(ctx, a[0], a[1]), w: a[2], h: a[3], style: String(ctx.strokeStyle) }))
}

/** The page's switch that turns the editor's autosave off (kit-editor's `autosaveSwitch('kit.slide')`), read as it loads. */
export const AUTOSAVE_OFF = () => window.localStorage.setItem('kit.slide.autosave', 'off')

/**
 * Opens dev.html (the sample slides) in `which` browser at `width` × `height`. The editor's autosave
 * is off unless `autosave`: the tests keep their edits unsaved until they save.
 */
export async function open({ which = process.argv[2] ?? 'chromium', query = 'modes=classic,menus&locale=en-US', width = 1600, height = 1000, dpr = 1, autosave = false } = {}) {
  const server = await createServer({ configFile: new URL('../../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
  await server.listen()
  const browser = await (which === 'webkit' ? webkit : chromium).launch()
  const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: dpr })
  await context.addInitScript(RECORD_OVERLAYS)
  if (!autosave) await context.addInitScript(AUTOSAVE_OFF)
  const page = await context.newPage()
  page.setDefaultTimeout(10_000)
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html${query ? `?${query}` : ''}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
  const kit = page.frameLocator('#kit')
  const frame = () => page.frames().find((item) => item !== page.mainFrame())
  const wait = (ms) => page.waitForTimeout(ms)
  const until = async (check, tries = 60, gap = 100) => {
    for (let index = 0; index < tries; index += 1) {
      if (await check().catch(() => false)) return true
      await page.waitForTimeout(gap)
    }
    return false
  }
  await until(() => kit.getByTestId('kit-canvas-surface').isVisible())
  // Wait for the engine even when the Home ribbon is closed.
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).ok !== false)
  /**
   * Runs the editor's own commands as the host does for the person (`ai/run` with origin "system",
   * Kit UI protocol 2.7: no undo step): setup and reads, never a person's action. An agent runs only
   * the commands Kition offers it, in its own forms; these are the person's, which it no longer runs.
   */
  const setUp = (commands) => page.evaluate(async (list) => (await window.devHost.connection().ai.run(list, false, { origin: 'system' })).completed?.map((item) => item.result) ?? [], commands)
  const ask = async (command, params = {}) => (await setUp([{ command, params }]))[0]
  const inspected = async () => {
    const info = await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))
    return info.details ?? info.inspected ?? info
  }
  /** The engine's state in short: current slide (from 0), slide count, selection count, text edited. */
  const state = async () => {
    const info = await inspected()
    return { slide: info.slide, slides: info.slides?.length, selected: info.selection, editing: info.editingText === true }
  }
  const zoom = async () => Number((await kit.getByTestId('kit-zoom').inputValue()).replace('%', ''))
  /** The status bar's Fit: the zoom percentage's menu, then Fit (KitCommon CM-S2). */
  const fitButton = async () => {
    await kit.getByTestId('kit-zoom-menu').click()
    await kit.getByTestId('kit-zoom-menu-fit').click()
  }
  const surface = () => kit.getByTestId('kit-canvas-surface').boundingBox()
  /**
   * Slide point (`x`, `y`) on the page, while the slide is fitted (centred in the canvas) or zoomed
   * about the centre: the slide is 960 × 540 points.
   */
  const toScreen = async (x, y) => {
    const box = await surface()
    const scale = Number(await kit.locator('.slides-canvas-view').getAttribute('data-zoom'))
    return { x: box.x + box.width / 2 + (x - 480) * scale, y: box.y + box.height / 2 + (y - 270) * scale }
  }
  /** Goes to slide `index` (from 0) by its thumbnail, as a person does. */
  const goto = async (index) => {
    await kit.getByTestId(`slides-slide-${index}`).click()
    await until(async () => (await state()).slide === index)
    await page.waitForTimeout(250)
  }
  /** Clicks slide point (`x`, `y`) with the mouse. */
  const click = async (x, y, options = {}) => {
    const at = await toScreen(x, y)
    await page.mouse.click(at.x, at.y, options)
    await page.waitForTimeout(250)
  }
  /** The element with the keyboard in the editor's frame, in short. */
  const active = () => frame().evaluate(() => {
    const element = document.activeElement
    if (!element || element === document.body) return 'body'
    return `${element.tagName.toLowerCase()}${element.className && typeof element.className === 'string' ? `.${element.className.split(' ')[0]}` : ''}`
  })
  /**
   * The operations of the last frame drawn over the slide: those after its drawImage (a frame is
   * drawn in one go, and the next one starts with its own drawImage). Since stage 12B the canvas
   * draws once per change, so the frame before it may show the state before.
   */
  const drawn = () => frame().evaluate(() => window.__hand?.current ?? [])
  /** How many slide images were put into frames so far (each a drawing of the slide). */
  const slideDraws = () => frame().evaluate(() => window.__hand?.puts ?? 0)
  /**
   * What the editor has done so far: its canvas's redraws (`draws`) and the messages to the engine
   * (`sent`). `since(mark)` answers what was done after an earlier mark.
   */
  const work = () => frame().evaluate(() => ({ draws: window.__hand?.draws ?? 0, sent: [...(window.__hand?.sent ?? [])], count: (window.__hand?.sent ?? []).length }))
  const close = async () => {
    await browser.close().catch(() => undefined)
    await server.close().catch(() => undefined)
  }
  return { which, page, kit, frame, wait, until, setUp, ask, inspected, state, zoom, fitButton, surface, toScreen, click, goto, active, drawn, slideDraws, work, errors, close }
}

/**
 * Runs a test file's segments, each `[name, fn]`, in order: only those named on the command line
 * when any are. Prints PASS or FAIL per segment and exits non-zero on a failure.
 */
export async function segments(title, list, start) {
  const which = process.argv[2] ?? 'chromium'
  const wanted = process.argv.slice(3)
  const chosen = wanted.length ? list.filter(([name]) => wanted.includes(name)) : list
  if (wanted.length && chosen.length !== wanted.length) {
    console.log(`FAIL unknown segment among ${wanted.join(', ')}`)
    process.exit(1)
  }
  const editor = await start(which)
  let failed = 0
  try {
    for (const [name, fn] of chosen) {
      try {
        await fn(editor)
        console.log(`PASS ${title} ${name} (${which})`)
      } catch (error) {
        failed += 1
        console.log(`FAIL ${title} ${name} (${which}): ${error instanceof Error ? error.message.split('\n').slice(0, 4).join(' | ') : String(error)}`)
      }
    }
    if (editor.errors.length) {
      failed += 1
      console.log(`FAIL page errors: ${editor.errors.slice(0, 5).join(' | ')}`)
    }
  } finally {
    await editor.close()
  }
  process.exit(failed ? 1 : 0)
}
