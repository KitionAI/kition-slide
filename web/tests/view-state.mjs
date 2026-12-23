// The person's view of the slides kept by the host (`?view-state=1`, Kit UI protocol section 7n):
// node tests/view-state.mjs [chromium|webkit]. The person shows the second slide and zooms; the host
// keeps `{ v: 1, slide, index, zoom }` (never in the file). Opened again, the editor shows that
// slide at that zoom; a remembered slide the file no longer has leaves the slide it opens on. A
// person who may only read keeps a view too. Needs the engine built into public/ (pnpm run engine).
// Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(10000)
// The editor's autosave off: the file changes only when the test saves it.
await page.addInitScript(() => window.localStorage.setItem('kit.slide.autosave', 'off'))
const kit = page.frameLocator('#kit')
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const run = (command, params = {}) => page.evaluate(async ({ command, params }) => (await window.devHost.connection().ai.run([{ command, params }], false)).completed[0].result, { command, params })
/** The place of the slide the editor shows (its thumbnail marked current). */
const current = async () => {
  const marked = await kit.locator('[data-testid^="slides-slide-"][data-current="true"]').first().getAttribute('data-testid')
  return marked ? Number(marked.slice('slides-slide-'.length)) : null
}
const zoom = async () => Number(await kit.locator('.slides-canvas-view').getAttribute('data-zoom'))
const path = () => page.evaluate(() => [...window.devHost.files.keys()].find((name) => /\.(kslide|pptx)$/.test(name)))
const kept = async () => {
  const file = await path()
  return page.evaluate((file) => window.devHost.history.viewState(file)?.state ?? null, file)
}
const opened = async () => {
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  return until(async () => (await zoom()) > 0, 200)
}
const version = async () => page.evaluate((file) => window.devHost.files.get(file)?.version ?? 0, await path())
const save = async () => {
  const before = await version()
  await kit.getByTestId('slides-save').click()
  return until(async () => (await version()) > before)
}

try {
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US&view-state=1`)
  step('the slides open', await opened())
  await run('slide.new', { layout: 'blank' })
  await run('slide.new', { layout: 'blank' })
  step('the new slides are saved', await save())
  const slides = (await run('file.inspect')).slides
  step('three slides', slides.length >= 3, String(slides.length))

  // The person shows the second slide and zooms in.
  await kit.getByTestId('slides-slide-1').click()
  step('the second slide shows', await until(async () => (await current()) === 1))
  await kit.getByTestId('slides-zoom-in').click()
  await kit.getByTestId('slides-zoom-in').click()
  const zoomed = await zoom()
  step('the host keeps the slide and the zoom once the zoom rests', await until(async () => {
    const state = await kept()
    return state?.v === 1 && state.index === 1 && state.slide === slides[1].id && Math.abs(state.zoom - zoomed) < 1e-6
  }, 50), JSON.stringify(await kept()))
  const savedVersion = await version()

  // Opened again: the slide and the zoom come back, and the file is not changed by the view.
  await page.evaluate(() => window.devHost.reload())
  step('the slides open again', await opened())
  step('on the slide the person showed', await until(async () => (await current()) === 1), String(await current()))
  step('at the zoom they left', await until(async () => Math.abs((await zoom()) - zoomed) < 1e-6), `${await zoom()} vs ${zoomed}`)
  step('the view is not written into the file', (await version()) === savedVersion)

  // The file without that slide (as another program saved it): the slide the file opens on shows.
  const slideIds = (await page.evaluate(async () => (await window.devHost.connection().ai.inspect()).details.slides)).map((slide) => slide.id)
  await run('slide.delete', { ids: [slideIds[1], slideIds[2]] })
  step('the slides are saved without it', await save())
  // Deleting it showed the next slide, which the host keeps now: this device still remembers the
  // deleted one, since another one deleted it.
  await until(async () => (await kept())?.slide !== slideIds[1])
  await page.evaluate(({ path, state }) => window.devHost.history.handlers().viewState.write({ path, state }), { path: await path(), state: { v: 1, slide: slideIds[1], index: 1, zoom: zoomed } })
  await page.evaluate(() => window.devHost.reload())
  step('the slides open a third time', await opened())
  step('the remembered slide is gone: the first slide shows', await until(async () => (await current()) === 0), String(await current()))
  step('at the zoom they left, so the view was put back', await until(async () => Math.abs((await zoom()) - zoomed) < 1e-6), `${await zoom()} vs ${zoomed}`)
  step('and it still shows the first slide', (await current()) === 0, String(await current()))

  // A person who may only read keeps a view too.
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US&view-state=1&role=viewer`)
  step('a reader opens the slides', await opened())
  await kit.getByTestId('slides-zoom-in').click()
  const read = await zoom()
  step('a reader\'s zoom is kept', await until(async () => Math.abs(((await kept())?.zoom ?? 0) - read) < 1e-6, 50), JSON.stringify(await kept()))

  // On a busy machine the canvas can draw before it learns its size: the zoom is put back after the
  // slide is fitted, not before, where fitting would overwrite it.
  await page.addInitScript(() => {
    const Real = window.ResizeObserver
    window.ResizeObserver = class extends Real {
      constructor(callback) {
        let waiting = true
        super((entries, observer) => {
          if (!waiting || !entries.some((entry) => entry.target.tagName === 'CANVAS')) return callback(entries, observer)
          setTimeout(() => {
            waiting = false
            callback(entries, observer)
            window.sizedLate = true
          }, 1500)
        })
      }
    }
  })
  await page.evaluate(() => window.devHost.reload())
  step('the slides open with a canvas that learns its size late', await until(() => kit.locator('body').evaluate(() => window.sizedLate === true), 200) && await opened())
  await page.waitForTimeout(1500)
  step('at the zoom the reader left', await until(async () => Math.abs((await zoom()) - read) < 1e-6, 30), `${await zoom()} vs ${read}`)
  step('and the host still keeps it', Math.abs(((await kept())?.zoom ?? 0) - read) < 1e-6, JSON.stringify(await kept()))
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.stack : error}`)
} finally {
  step('no page errors', errors.length === 0, errors.join(' | '))
  await browser.close()
  await server.close()
}
console.log(failures ? `${which}: view state FAILED (${failures})` : `${which}: view state passed`)
process.exit(failures ? 1 : 0)
