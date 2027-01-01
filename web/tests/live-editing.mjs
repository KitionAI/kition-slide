// Two people edit one slide file at once, through the development host's ordered log
// (`?live=1&leases=1&presence=1&kdm-state=1`): the other person's selection, caret and held shape in
// their colour (light and dark, by screenshot), the refusal of a held shape with its holder's name
// and colour and nothing else changed, a remote change during a drag, a composition and while the
// shape being typed in is deleted, a group and its members, and a reopened checkpoint that has
// nothing to submit. node tests/live-editing.mjs [chromium|webkit]
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(15000)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
await page.addInitScript(() => {
  // The editor's engine worker, for reads a person cannot make (presence, scopes, composition).
  const send = Worker.prototype.postMessage
  Worker.prototype.postMessage = function (packet, ...rest) {
    if (packet?.request?.method === 'open') {
      const worker = this
      let id = -1
      window.workerCall = (request) =>
        new Promise((resolve, reject) => {
          const token = id--
          function answer({ data }) {
            if (data.id !== token) return
            worker.removeEventListener('message', answer)
            if (data.ok) resolve(data.value)
            else reject(new Error(data.error))
          }
          worker.addEventListener('message', answer)
          send.call(worker, { id: token, request })
        })
    }
    return send.call(this, packet, ...rest)
  }
  window.changedCount = 0
  window.messages = []
  const post = MessagePort.prototype.postMessage
  MessagePort.prototype.postMessage = function (message, ...args) {
    if (message?.method === 'kdmState/changed') window.changedCount++
    if (['host/leaseAcquire', 'host/leaseRelease', 'host/notify', 'kdmState/changed'].includes(message?.method)) window.messages.push(message)
    return post.call(this, message, ...args)
  }
})
const ready = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
const kit = page.frameLocator('#kit')
const frame = async () => (await page.$('#kit')).contentFrame()
const run = (command, params = {}) => page.evaluate(async (step) => {
  const answer = await window.devHost.connection().ai.run([step], false)
  if (!answer.completed?.length) throw new Error(JSON.stringify(answer.error ?? answer))
  return answer.completed[0].result
}, { command, params })
/**
 * Runs one of the editor's own commands as the host does for the person (`ai/run` with origin
 * "system", Kit UI protocol 2.7: no undo step): set-up and reads an agent no longer runs. A lease
 * refuses the host's step as it refuses the agent's.
 */
const host = (command, params = {}) => page.evaluate(async (step) => {
  const answer = await window.devHost.connection().ai.run([step], false, { origin: 'system' })
  if (!answer.completed?.length) throw new Error(JSON.stringify(answer.error ?? answer))
  return answer.completed[0].result
}, { command, params })
/** The id the agent names a shape by (its own drawing.describe of the current slide), found by where the shape is. */
const agentId = async (x, y) => (await run('drawing.describe', {})).objects.find((object) => object.frame.x === x && object.frame.y === y).id
const inspect = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details)
const state = async () => JSON.parse(await (await frame()).evaluate(() => window.workerCall({ method: 'invoke', name: 'collaborationState', args: [] })))
const scopesFor = async (request) => JSON.parse(await (await frame()).evaluate((request) => window.workerCall({ method: 'invoke', name: 'collaborationScopes', args: [JSON.stringify(request)] }), request))
const version = () => page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())))
const peer = { principal: 'ada', name: 'Ada', color: '#bd4776' }
const peers = (presence, scopes = []) => page.evaluate(({ presence, scopes, peer }) => window.devHost.setPeers(
  presence ? [{ ...peer, selection: [], ...presence }] : [],
  scopes.map((scope) => ({ scope, holder: { principalId: 'ada', name: 'Ada', color: peer.color, self: false } })),
), { presence, scopes, peer })
const notified = async (what) => (await frame()).waitForFunction(() => window.messages.some((m) => m.method === 'host/notify' && m.params.title.includes('Ada') && m.params.color === '#bd4776'), null, { timeout: 5000 }).then(() => true, () => assert.fail(`${what}: no notice naming Ada in her colour`))
const clearMessages = async () => (await frame()).evaluate(() => { window.messages.length = 0 })
const shapes = async (index) => (await host('slide.inspect', { index, select: false })).shapes
const shapeOf = async (index, id) => (await shapes(index)).find((shape) => shape.id === id)

/** Ada's colour in a screenshot of one mark of the overlay. */
async function picture(scheme, kind) {
  const mark = kit.locator(`[data-mark="${kind}"]`).first()
  const target = kind === 'caret' ? mark.locator('.kui-collaborator-flag') : mark
  await target.waitFor()
  if (kind === 'caret') assert.equal(await target.textContent(), 'Ada')
  const png = await target.screenshot({ path: `test-results/live-editing/${which}-${scheme}-${kind}.png` })
  const pixels = await page.evaluate(async (png) => {
    const image = new Image()
    image.src = `data:image/png;base64,${png}`
    await image.decode()
    const canvas = document.createElement('canvas')
    canvas.width = image.width
    canvas.height = image.height
    const context = canvas.getContext('2d')
    context.drawImage(image, 0, 0)
    const bytes = context.getImageData(0, 0, image.width, image.height).data
    let count = 0
    for (let i = 0; i < bytes.length; i += 4) if (Math.abs(bytes[i] - 189) <= 2 && Math.abs(bytes[i + 1] - 71) <= 2 && Math.abs(bytes[i + 2] - 118) <= 2) count++
    return count
  }, png.toString('base64'))
  assert(pixels >= 4, `${scheme} ${kind} paints Ada's colour`)
}

try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US&live=1&leases=1&kdm-state=1&presence=1`)
  await ready()
  await kit.getByTestId('kit-canvas-surface').waitFor()
  assert(await page.evaluate(() => !!window.devHost.connection().live), 'the editor negotiates live editing')

  // A blank slide with four text rectangles, shown fitted.
  await run('slide.new', { layout: 'blank' })
  const slide = (await inspect()).slide
  await kit.getByTestId(`slides-slide-${slide}`).click()
  const made = await host('shape.insert', { preset: 'rect', frame: { x: 120, y: 120, width: 240, height: 120 }, text: 'Shared words' })
  const gone = await host('shape.insert', { preset: 'rect', frame: { x: 420, y: 120, width: 240, height: 120 }, text: 'Going away' })
  const other = await host('shape.insert', { preset: 'rect', frame: { x: 120, y: 330, width: 160, height: 100 }, text: 'Other' })
  const fourth = await host('shape.insert', { preset: 'rect', frame: { x: 320, y: 330, width: 160, height: 100 }, text: 'Fourth' })

  // A host's step that came through the tools (`form: 'published'`) is in the form they list, as an
  // agent's is: shapes by the ids a read gives, and a read of a slide says which. Its own are the editor's.
  const listed = (command, params) => page.evaluate(async (step) => window.devHost.connection().ai.run([step], false, { origin: 'system', form: 'published' }), { command, params })
  const whole = (await listed('drawing.describe', {})).completed[0].result
  assert.deepEqual(whole, await run('drawing.describe', {}), 'a host reads the slide through the tools as an agent does')
  assert.match(whole.slide, /^slide:\d+$/)
  assert.equal((await host('drawing.describe', {})).slide, undefined, "the host's own read is the editor's")
  const numbered = await listed('drawing.describe', { ids: [made.id] }).then((answer) => JSON.stringify(answer), String)
  assert.match(numbered, /holds the number/, 'a number names no shape in the tools')

  const leaseScopes = await scopesFor({ command: 'shape.fill', params: { ids: [made.id], color: { rgb: '#ff0000' } } })
  assert.equal(leaseScopes.length, 1, `restyling a shape leases it alone: ${leaseScopes}`)
  const id = JSON.parse(leaseScopes[0]).id
  assert(id && !id.startsWith('order:'), 'the shape is leased by its durable object id')
  const toScreen = async (x, y) => {
    const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
    const zoom = Number(await kit.locator('.slides-canvas-view').getAttribute('data-zoom'))
    return { x: box.x + box.width / 2 + (x - 480) * zoom, y: box.y + box.height / 2 + (y - 270) * zoom }
  }
  const p = await toScreen(240, 150)

  // The person's selection and caret are shared by durable ids.
  await page.mouse.click(p.x, p.y)
  await page.waitForFunction((id) => window.devHost.presences.at(-1)?.selection.includes(id), id)
  await page.mouse.dblclick(p.x, p.y)
  await page.waitForFunction(() => !!window.devHost.presences.at(-1)?.caret)
  const caret = await page.evaluate(() => window.devHost.presences.at(-1).caret)
  assert.equal(caret.field, 'text')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')

  // Exports, prints and thumbnails are the same bytes with and without other people's marks.
  const outputs = async () => {
    const pdf = await run('file.export', { format: 'pdf', pages: String(slide + 1) })
    const png = await run('file.export', { format: 'png', pages: String(slide + 1), scale: 0.25 })
    const print = await (await frame()).evaluate(() => window.workerCall({ method: 'execute', command: 'file.print', params: {} }))
    const thumbnail = await kit.getByTestId(`slides-slide-${slide}`).locator('canvas').first().evaluate((canvas) => canvas.toDataURL())
    assert(pdf?.data && png?.data && thumbnail.length)
    return [pdf.data, png.data, JSON.stringify(print), thumbnail]
  }
  const clean = await outputs()
  for (const scheme of ['light', 'dark']) {
    await page.evaluate((scheme) => window.devHost.setScheme(scheme), scheme)
    for (const kind of ['selection', 'caret', 'lease']) {
      await peers(kind === 'selection' ? { selection: [id] } : kind === 'caret' ? { caret } : {}, kind === 'lease' ? leaseScopes : [])
      await picture(scheme, kind)
    }
  }
  assert.deepEqual(await outputs(), clean, 'other people\'s marks never enter an export, a print or a thumbnail')

  // A held shape: every way of editing it is refused, naming Ada in her colour, and nothing changes.
  await peers({ selection: [id] }, leaseScopes)
  const before = await version()
  const undo = (await state()).undo
  await clearMessages()
  await assert.rejects(run('drawing.format', { ids: [await agentId(120, 120)], fill: { color: { rgb: '#00FF00' } } }), /Ada/, 'an agent step on a held shape')
  await clearMessages()
  await page.mouse.move(p.x, p.y)
  await page.mouse.down()
  await page.mouse.move(p.x + 40, p.y + 20, { steps: 4 })
  await page.mouse.up()
  await notified('dragging a held shape')
  const refused = (await shapeOf(slide, made.id)).frame
  assert.deepEqual(['x', 'y', 'width', 'height'].map((key) => refused[key]), [120, 120, 240, 120], 'the refused drag moved nothing')
  await clearMessages()
  await page.mouse.click(p.x, p.y)
  await page.keyboard.press('Delete')
  await notified('deleting a held shape')
  assert(await shapeOf(slide, made.id), 'the refused delete kept the shape')
  await clearMessages()
  await page.keyboard.press('ArrowRight')
  await notified('nudging a held shape')
  await clearMessages()
  await assert.rejects(run('slide.delete', { ids: [(await inspect()).slides[slide].id] }), /Ada/, 'deleting the slide a held shape is on')
  assert.deepEqual(await version(), before, 'refusals leave the KDM state version')
  assert.equal((await state()).undo, undo, 'refusals leave the undo history')
  // The other shapes stay editable.
  await host('shape.fill', { ids: [other.id], color: { rgb: '#336699' } })
  await peers(null)
  await host('edit.deselectAll')

  // A group and its members exclude each other.
  const group = await host('arrange.group', { ids: [other.id, fourth.id] })
  await host('edit.deselectAll')
  const groupScopes = await scopesFor({ command: 'shape.move', params: { ids: [group.id], dx: 10 } })
  await peers({}, groupScopes)
  await assert.rejects(host('shape.fill', { ids: [other.id], color: { rgb: '#aa0000' } }), /Ada/, 'a member of a held group')
  const memberScopes = await scopesFor({ command: 'shape.fill', params: { ids: [fourth.id], color: { rgb: '#00aa00' } } })
  await peers({}, memberScopes)
  await assert.rejects(host('shape.move', { ids: [group.id], dx: 10 }), /Ada/, 'the group of a held member')
  await host('shape.fill', { ids: [other.id], color: { rgb: '#0000aa' } })
  await peers(null)

  // A second engine writes through the ordered log the editor negotiated.
  await page.evaluate(async () => {
    const connection = window.devHost.connection()
    const batch = await connection.live.export()
    if (batch.changes.byteLength) await connection.live.accept(1, batch.changes)
    await connection.save()
    const stored = window.devHost.history.kdmState('Sample.kslide')
    const module = await import('/engine/kition_slide_kit.js')
    await module.default()
    // A KDM state carries no media bytes (they are the host's assets): no blob bundle.
    const writer = module.SlideDocument.openWithKdmState('Sample.kslide', new Uint8Array(), new Uint8Array(stored.snapshot), new Uint8Array())
    writer.startLive(1n)
    window.seq = 1
    window.remote = async (command, params) => {
      writer.execute(command, JSON.stringify(params))
      const changes = writer.exportLive()
      if (!changes.byteLength) return
      // A batch carries no media bytes, only references to the host's assets.
      if (writer.blobs().byteLength) throw new Error('a batch carries media bytes')
      await connection.live.receive(++window.seq, changes.buffer, new ArrayBuffer(0))
      writer.acceptLive(BigInt(window.seq), changes)
    }
  })
  const remote = (command, params) => page.evaluate(([command, params]) => window.remote(command, params), [command, params])
  await remote('slide.go', { index: slide })

  // A composition in the shape being typed in survives a remote change elsewhere, as do the
  // selection, the focus and the view.
  await page.mouse.dblclick(p.x, p.y)
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.editingText === true)
  const sink = kit.locator('textarea.kui-text-sink')
  await sink.focus()
  await sink.evaluate((element) => {
    element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    element.dispatchEvent(new CompositionEvent('compositionupdate', { data: 'ni', bubbles: true }))
  })
  await (await frame()).waitForFunction(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationState', args: [] })).composing)
  const caretBefore = (await state()).presence.caret
  const zoom = await kit.locator('.slides-canvas-view').getAttribute('data-zoom')
  await remote('shape.fill', { ids: [gone.id], color: { rgb: '#998877' } })
  await remote('text.set', { id: other.id, text: 'Remote words' })
  assert.deepEqual((await state()).presence.caret, caretBefore, 'the caret stays')
  assert((await state()).composing, 'the composition stays')
  assert(await sink.evaluate((element) => element === document.activeElement), 'the text field keeps the focus')
  assert.equal(await kit.locator('.slides-canvas-view').getAttribute('data-zoom'), zoom, 'the zoom stays')
  await sink.evaluate((element) => element.dispatchEvent(new CompositionEvent('compositionend', { data: '你', bubbles: true })))
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')

  // Remote typing in the same text keeps both people's characters.
  await remote('text.edit', { id: made.id, at: [0, 0] })
  await remote('text.insert', { text: 'Ada: ' })
  await page.waitForFunction(async (id) => {
    const shape = (await window.devHost.connection().ai.run([{ command: 'slide.inspect', params: { index: (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.slide, select: false } }], false, { origin: 'system' })).completed[0].result.shapes.find((s) => s.id === id)
    return shape?.text?.startsWith('Ada: ')
  }, made.id)

  // A drag under way is not interrupted by a remote change and commits after it.
  const start = await toScreen(200, 150)
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(start.x + 20, start.y + 10, { steps: 4 })
  await remote('shape.fill', { ids: [gone.id], color: { rgb: '#112233' } })
  await page.mouse.move(start.x + 60, start.y + 20, { steps: 4 })
  await page.mouse.up()
  assert((await shapeOf(slide, made.id)).frame.x > 150, 'the drag commits after the remote change')

  // The shape being typed in is deleted by the other person: the edit ends cleanly and says so.
  const q = await toScreen(540, 180)
  await page.mouse.dblclick(q.x, q.y)
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.editingText === true)
  await sink.focus()
  await sink.evaluate((element) => {
    element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    element.dispatchEvent(new CompositionEvent('compositionupdate', { data: 'temp', bubbles: true }))
  })
  await (await frame()).waitForFunction(async () => JSON.parse(await window.workerCall({ method: 'invoke', name: 'collaborationState', args: [] })).composing)
  await clearMessages()
  await remote('shape.delete', { ids: [gone.id] })
  assert.notEqual((await inspect()).editingText, true, 'the deleted shape is no longer edited')
  assert.equal((await state()).composing, false, 'its composition is dropped')
  await (await frame()).waitForFunction(() => window.messages.some((m) => m.method === 'host/notify' && /removed|deleted/i.test(m.params.title)))
  await sink.evaluate((element) => element.dispatchEvent(new CompositionEvent('compositionend', { data: '', bubbles: true })))
  assert(!(await shapeOf(slide, gone.id)), 'the deletion took effect')

  // Saved and reopened at its checkpoint, the document has nothing to submit and reports no edit.
  await page.evaluate(async () => {
    const connection = window.devHost.connection()
    const batch = await connection.live.export()
    if (batch.changes.byteLength) await connection.live.accept(++window.seq, batch.changes)
    if ((await connection.live.export()).changes.byteLength) throw new Error('the editor still has edits pending after its batch was accepted')
    await connection.save()
  })
  await (await frame()).evaluate(() => { window.oldFrame = true })
  await page.evaluate(() => window.devHost.reload())
  await ready()
  await page.waitForFunction(() => document.querySelector('#kit')?.contentWindow?.oldFrame === undefined && !!window.devHost.connection()?.live)
  assert.equal(await page.evaluate(async () => (await window.devHost.connection().live.export()).changes.byteLength), 0, 'a reopened checkpoint has nothing to submit')
  assert.equal(await (await frame()).evaluate(() => window.changedCount), 0, 'a reopened checkpoint reports no change')

  // A read-only version outlines what each author touched in their colour.
  await page.evaluate(async () => {
    window.history.replaceState(null, '', `${location.href}&role=viewer`)
    await window.devHost.reload()
  })
  await ready()
  await kit.getByTestId(`slides-slide-${slide}`).click()
  await page.evaluate(async ({ author, id }) => window.devHost.connection().historyAuthors.show([{ author, objects: [id] }]), { author: peer, id })
  await kit.locator('[data-mark="history"]').first().waitFor()
  await page.evaluate(() => window.devHost.connection().historyAuthors.clear())
  await kit.locator('[data-mark="history"]').first().waitFor({ state: 'detached' })
  assert.deepEqual(errors, [], 'no page errors')
  console.log(`${which}: live editing passed`)
} finally {
  await browser.close()
  await server.close()
}
