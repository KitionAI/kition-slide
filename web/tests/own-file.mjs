// The slides' own file, a .kslide, which names its pictures and holds none (src/ownFile.ts): saved,
// closed and opened again: node tests/own-file.mjs [chromium|webkit] [segment…]
// The development host's asset store answers late or refuses, as a slow or a full disk would. The
// pictures come in by the editor's own command, so only the engine has their bytes.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { open, segments } from './hand/harness.mjs'

const GREEN = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgqrABAAFOAL/y00L9AAAAAElFTkSuQmCC'
const ORANGE = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4EMUFAAOSAVXwYuuZAAAAAElFTkSuQmCC'
const VIOLET = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNwE5kGAAGUAPGnpV3JAAAAAElFTkSuQmCC'
const hashOf = (picture) => createHash('sha256').update(Buffer.from(picture, 'base64')).digest('hex')

/** What the host's store does with an asset from now on: `take`, `slow` (it takes 1.5 s) or `refuse`. */
const store = (e, does) => e.page.evaluate((does) => {
  window.__subtle ??= { subtle: window.crypto.subtle, digest: window.crypto.subtle.digest.bind(window.crypto.subtle) }
  const { subtle, digest } = window.__subtle
  Object.defineProperty(subtle, 'digest', {
    configurable: true,
    value: async (...args) => {
      if (does === 'refuse') throw new Error('the disk is full')
      if (does === 'slow') await new Promise((resolve) => setTimeout(resolve, 1500))
      return digest(...args)
    },
  })
}, does)
const stored = async (e, picture) => (await e.page.evaluate(() => window.devHost.assets())).includes(hashOf(picture))

/** Inserts `picture`, its bytes given to the engine alone. */
const insert = async (e, picture) => {
  await e.setUp([{ command: 'image.insert', params: { data: picture, name: 'dot.png' } }])
  assert(await e.until(() => e.kit.getByTestId('slides-save').isVisible()), 'the slides are unsaved')
}
/** Presses Save, and waits until the file is written. */
const save = async (e) => {
  const version = () => e.page.evaluate(() => window.devHost.files.get('Sample.kslide').version)
  const before = await version()
  await e.kit.getByTestId('slides-save').click()
  assert(await e.until(async () => (await version()) > before, 300), 'the file is written')
}
/** Closes the slides and opens their file again, in a new editor. */
const openAgain = async (e) => {
  await e.page.evaluate(() => window.devHost.reload())
  await e.page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90_000 })
  await e.page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).ok !== false)
  await listen(e)
}
/** Why a copy that holds the pictures cannot be made (one the slides show is not here), or null. */
const lacks = (e) => e.ask('file.saveBytes', { format: 'pptx' }).then(() => null, (error) => String(error.message))
/** Notes every message the editor shows the person from now on. */
const listen = (e) => e.frame().evaluate(() => {
  window.__toasts = []
  window.__listening?.disconnect()
  window.__listening = new MutationObserver((changes) => {
    for (const node of changes.flatMap((change) => [...change.addedNodes])) {
      if (!(node instanceof Element)) continue
      for (const toast of [node, ...node.querySelectorAll('.kui-toast')]) if (toast.matches('.kui-toast')) window.__toasts.push(toast.textContent)
    }
  })
  window.__listening.observe(document.body, { childList: true, subtree: true })
})
const NOT_STORED = 'could not be stored and will be missing when the slides are opened again'
const told = async (e) => (await e.frame().evaluate(() => window.__toasts)).filter((text) => text.includes(NOT_STORED))

await segments('own-file', [
  // The host's own Save (its menu, before it closes the slides) waits for the store too.
  ['the-hosts-save-waits', async (e) => {
    await listen(e)
    await store(e, 'slow')
    await insert(e, GREEN)
    const answer = await e.page.evaluate(() => window.devHost.connection().save())
    assert(await stored(e, GREEN), 'the picture is in the store when the save is answered')
    assert.equal(answer.saved, true, 'and the host hears that the slides are saved')
    assert.deepEqual(await told(e), [])
    await store(e, 'take')
    await openAgain(e)
    assert(await e.until(async () => (await lacks(e)) === null), 'opened again, the slides show it')
  }],
  // A store that takes nothing holds no save back; the person is told, and what they are told is so.
  ['what-was-not-stored-is-told', async (e) => {
    await listen(e)
    await store(e, 'refuse')
    await insert(e, ORANGE)
    await save(e)
    assert(await e.until(async () => (await told(e)).length === 1), 'the person is told')
    assert.match((await told(e))[0], /: 1\./, 'of one picture')
    await e.setUp([{ command: 'shape.insert', params: { preset: 'rect', frame: { x: 60, y: 60, width: 200, height: 80 } } }])
    await save(e)
    await e.wait(1000)
    assert.equal((await told(e)).length, 1, 'once for each picture')
    // Another one in its place is another one missing. The editor shows a message once while it is up.
    assert(await e.until(async () => (await e.kit.locator('.kui-toast').count()) === 0, 300), 'the message goes')
    const { shapes } = await e.ask('slide.inspect', { index: 0, select: false })
    await e.setUp([{ command: 'edit.delete', params: { ids: [shapes.filter((shape) => shape.kind === 'picture' || shape.type === 'picture').at(-1).id] } }])
    await insert(e, VIOLET)
    await save(e)
    assert(await e.until(async () => (await told(e)).length === 2), 'the person is told of the other one')
    assert(!(await stored(e, VIOLET)))

    await openAgain(e)
    await e.wait(1500)
    assert.match((await lacks(e)) ?? '', /missing-media: 1 picture/, 'opened again, the picture is missing')
    // The slides go on naming it, and nobody has it: that is told as well.
    await e.setUp([{ command: 'shape.insert', params: { preset: 'rect', frame: { x: 60, y: 200, width: 200, height: 80 } } }])
    await save(e)
    assert(await e.until(async () => (await told(e)).length === 1), 'a picture that is not here is counted too')
    await store(e, 'take')
  }],
], (which) => open({ which }))
