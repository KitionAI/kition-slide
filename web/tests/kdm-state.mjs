// A file changed outside Kition keeps its stored KDM state (Kit UI protocol UI-R1): the engine
// records the newer file onto it as one `import` change, so the document keeps its identity and
// its objects their ids. Runs for the kit's own .kslide and for a PPTX, through the development
// host with `?kdm-state=1`: node tests/kdm-state.mjs [chromium|webkit]
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
// The editor's autosave off: this test saves with the Save button, which shows only while unsaved.
await page.addInitScript(() => window.localStorage.setItem('kit.slide.autosave', 'off'))
const kit = page.frameLocator('#kit')
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
/**
 * Runs one of the editor's own commands as the host does for the person (`ai/run` with origin
 * "system", Kit UI protocol 2.7: no undo step): set-up and reads. An agent runs only the commands
 * Kition offers it, in its own forms; these are the person's, which it no longer runs.
 */
const run = (command, params = {}) => page.evaluate(async ({ command, params }) => (await window.devHost.connection().ai.run([{ command, params }], false, { origin: 'system' })).completed[0].result, { command, params })
const until = async (check, message) => {
  for (let n = 0; n < 200; n += 1) {
    if (await check().catch(() => false)) return
    await page.waitForTimeout(100)
  }
  assert.fail(message)
}
const opened = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
const version = (path) => page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, path)
const docId = () => page.evaluate(() => window.devHost.connection().kdmState.info())
/** Every shape of every slide (the host's read of each slide). */
const shapes = async () => {
  const count = (await run('file.inspect')).slides.length
  const all = []
  for (let index = 0; index < count; index += 1) all.push(...(await run('slide.inspect', { index })).shapes)
  return all
}
const shapeWith = async (text) => (await shapes()).find((shape) => (shape.text ?? '').includes(text))
const save = async (path) => {
  const before = await version(path)
  await kit.getByTestId('slides-save').click()
  await until(async () => (await version(path)) > before, `${path} saved`)
  await until(async () => page.evaluate((path) => window.devHost.history.kdmState(path) !== null, path), `${path}: its KDM state stored with the save`)
}
let failures = 0

/** Open `path`, edit, save; change the file outside; reopen: the stored KDM state is kept and used. */
async function changedOutside(path, format) {
  await run('shape.insert', { preset: 'rect', frame: { x: 60, y: 60, width: 200, height: 80 }, text: 'Kept before' })
  await save(path)
  const kept = await shapeWith('Kept before')
  assert.ok(kept, `${path}: the edit is in the document`)
  const id = await docId()
  assert.ok(id, `${path}: the saved document has a KDM state`)

  // Another program's save: the same presentation with one more shape, at a new file version.
  await run('shape.insert', { preset: 'ellipse', frame: { x: 400, y: 60, width: 160, height: 100 }, text: 'Changed outside' })
  const { data } = await run('file.saveBytes', { format })
  const stored = await page.evaluate((path) => window.devHost.history.kdmState(path)?.fileStamp, path)
  await page.evaluate(async (data) => {
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    await window.devHost.reopenChanged(bytes.buffer)
  }, data)
  await opened()
  await until(async () => Boolean(await shapeWith('Changed outside')), `${path}: the outside change shows after reopening`)
  assert.equal(await page.evaluate((path) => window.devHost.history.kdmState(path)?.fileStamp, path), stored, `${path}: the stored KDM state is still the one saved before the change`)
  assert.equal(await docId(), id, `${path}: the stored KDM state opened: the document keeps its identity`)
  assert.equal((await shapeWith('Kept before'))?.id, kept.id, `${path}: an object from before keeps its id`)

  // Editing and saving again continues the same KDM state.
  await run('shape.insert', { preset: 'rect', frame: { x: 60, y: 300, width: 200, height: 80 }, text: 'After the change' })
  await save(path)
  assert.equal(await docId(), id, `${path}: the next save continues the same KDM state`)
  assert.notEqual(await page.evaluate((path) => window.devHost.history.kdmState(path)?.fileStamp, path), stored, `${path}: the KDM state is stored with the new file`)
  console.log(`PASS ${path}: a file changed outside is recorded onto its stored KDM state`)
}

try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?modes=classic&locale=en-US&kdm-state=1`)
  await opened()
  await page.waitForTimeout(1000)
  await changedOutside('Sample.kslide', 'kslide')

  const { data } = await run('file.saveBytes', { format: 'pptx' })
  await page.evaluate(async (data) => {
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    await window.devHost.open('Deck.pptx', bytes.buffer)
  }, data)
  await opened()
  await page.waitForTimeout(1000)
  await changedOutside('Deck.pptx', 'pptx')
  assert.deepEqual(errors, [], 'no page errors')
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
