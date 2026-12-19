// An agent's draft and a restored version in the editor (Kit UI protocol sections 7d and 7m): the
// agent makes a draft, the person edits the document meanwhile, the person accepts the draft and
// one Undo takes the whole draft back (the person's edit stays); a checkpoint restored over a later
// edit is one Undo step too. Through the development host with `?checkpoints=1`:
// node tests/drafts.mjs [chromium|webkit]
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
const run = (command, params = {}, options = {}) =>
  page.evaluate(async ({ command, params, options }) => (await window.devHost.connection().ai.run([{ command, params }], false, options)).completed[0].result, { command, params, options })
const until = async (check, message) => {
  for (let n = 0; n < 200; n += 1) {
    if (await check().catch(() => false)) return
    await page.waitForTimeout(100)
  }
  assert.fail(message)
}
const opened = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
/**
 * The first slide: in the document as the host reads it for the person with the editor's
 * slide.inspect (origin "system", Kit UI protocol 2.7), or (`draft`) in the agent's draft as the
 * agent reads a slide (ai/inspect of part 1, what slide_inspect {target} answers). An agent no
 * longer runs slide.inspect.
 */
const first = async (draft = false) =>
  draft
    ? page.evaluate(async () => (await window.devHost.connection().ai.inspect({ draft: true, context: {}, part: 1 })).part)
    : run('slide.inspect', { index: 0 }, { origin: 'system' })
const has = (slide, text) => slide.shapes.some((shape) => (shape.text ?? '').includes(text))
const notes = async () => (await first()).notes ?? ''
/** The person types `text` into the first slide's notes and leaves them. */
const typeNotes = async (text) => {
  await kit.getByTestId('slides-notes-text').click()
  await kit.getByTestId('slides-notes-text').fill(text)
  await kit.getByTestId('slides-notes-text').blur()
  await until(async () => (await notes()) === text, `the notes read ${text}`)
}
const undo = async () => {
  await until(() => kit.getByTestId('slides-undo').isEnabled(), 'Undo is enabled')
  await kit.getByTestId('slides-undo').click()
}
const path = 'Sample.kslide'
const version = () => page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, path)
let failures = 0

try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?modes=classic&locale=en-US&checkpoints=1`)
  await opened()
  await page.waitForTimeout(1000)
  const shapesBefore = (await first()).shapes.length

  // The agent drafts a shape; the document does not show it.
  await run('drawing.insert', { kind: 'shape', geometry: { preset: 'rect' }, frame: { x: 60, y: 60, width: 200, height: 80 }, text: { paragraphs: [{ runs: [{ text: 'From the draft' }] }] } }, { draft: true })
  assert.ok(has(await first(true), 'From the draft'), 'the draft holds the agent\'s shape')
  assert.ok(!has(await first(), 'From the draft'), 'the document does not, yet')
  // The person edits the document meanwhile.
  await typeNotes('Meanwhile')
  // The person accepts the draft (the host passes the agent's origin): both edits are kept.
  const merged = await page.evaluate(() => window.devHost.connection().draft.merge({ kind: 'agent', principal: 'agent:test' }))
  assert.equal(merged.merged, true, 'the draft merged')
  await until(async () => has(await first(), 'From the draft'), 'the merged shape shows')
  assert.equal((await first()).shapes.length, shapesBefore + 1)
  assert.equal(await notes(), 'Meanwhile', 'the edit made meanwhile stays')
  // One Undo of the person takes the whole draft back and leaves the person's edit.
  await undo()
  await until(async () => !has(await first(), 'From the draft'), 'Undo takes the draft back')
  assert.equal((await first()).shapes.length, shapesBefore)
  assert.equal(await notes(), 'Meanwhile', 'the person\'s edit stays')
  console.log(`PASS ${which}: a merged draft is one step of the person's Undo`)

  // A checkpoint of the saved document; an edit after it; the checkpoint restored; Undo.
  const saved = await version()
  await kit.getByTestId('slides-save').click()
  await until(async () => (await version()) > saved, 'saved')
  await until(() => page.evaluate((path) => window.devHost.history.kdmState(path) !== null, path), 'the KDM state is stored with the save')
  const checkpoint = await page.evaluate(() => window.devHost.recordCheckpoint({ origin: 'save' }))
  assert.ok(checkpoint?.id, 'a checkpoint is recorded')
  await typeNotes('After the checkpoint')
  await page.evaluate((id) => window.devHost.restoreCheckpoint(id), checkpoint.id)
  await until(async () => (await notes()) === 'Meanwhile', 'the restore gives back the checkpoint\'s notes')
  assert.equal((await first()).shapes.length, shapesBefore)
  await undo()
  await until(async () => (await notes()) === 'After the checkpoint', 'Undo takes the restore back')
  assert.equal((await first()).shapes.length, shapesBefore)
  console.log(`PASS ${which}: a restored version is one step of the person's Undo`)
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
