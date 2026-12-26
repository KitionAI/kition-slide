// The slides' assets in the host's store (assets.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { SlideAssets, MediaUnavailable, keepMedia, mediaMime } from './assets.ts'

const refOf = (bytes) => `kition-asset:${createHash('sha256').update(bytes).digest('hex')}`

function host(keeps = true) {
  const objects = new Map()
  return {
    objects,
    keeps: () => keeps,
    put: async (bytes) => {
      const ref = refOf(bytes)
      objects.set(ref, bytes.slice())
      return ref
    },
    get: async (ref) => (objects.has(ref) ? { bytes: objects.get(ref).buffer, mime: 'image/png' } : null),
  }
}

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2, 3])

test('media is kept in the host before it is inserted, and refused where the host keeps none', async () => {
  const store = host()
  assert.equal(await keepMedia(store, PNG, 'no assets'), refOf(PNG))
  assert.ok(store.objects.has(refOf(PNG)))
  await assert.rejects(keepMedia(host(false), PNG, 'no assets'), (error) => error instanceof MediaUnavailable && error.message === 'no assets')
  assert.equal(mediaMime(PNG), 'image/png')
  assert.equal(mediaMime(new Uint8Array([0, 0, 0, 0x18]), 'clip.mp4'), 'video/mp4')
})

test('the slides\' assets go to the host once, and the engine is handed the ones it lacks', async () => {
  const store = host()
  const other = new Uint8Array([0xff, 0xd8, 9])
  await store.put(other)
  const given = []
  let puts = 0
  const put = store.put
  store.put = (bytes) => {
    puts++
    return put(bytes)
  }
  const engine = {
    assets: async () => [{ asset: refOf(PNG), mime: 'image/png' }],
    all: async () => [{ asset: refOf(PNG), mime: 'image/png' }],
    bytes: async (ref) => (ref === refOf(PNG) ? PNG : new Uint8Array()),
    wanted: async () => (given.length ? [] : [refOf(other)]),
    give: async (ref, bytes) => {
      given.push([ref, bytes])
      return true
    },
  }
  const assets = new SlideAssets(store, engine)
  assert.equal(await assets.sync(), true)
  assert.deepEqual(given.map(([ref]) => ref), [refOf(other)])
  assert.ok(store.objects.has(refOf(PNG)))
  assert.equal(await assets.sync(), false)
  assert.equal(puts, 1, 'kept once')
})

/** An engine that has only opened a file with the picture `PNG`: it asks the host to keep nothing. */
const opened = (wanted = []) => ({
  assets: async () => [],
  all: async () => [{ asset: refOf(PNG), mime: 'image/png' }],
  bytes: async (ref) => (ref === refOf(PNG) ? PNG : new Uint8Array()),
  wanted: async () => wanted,
  give: async () => true,
})

test('every picture is in the host before a file that only names them is written', async () => {
  const store = host()
  const assets = new SlideAssets(store, opened())
  await assets.sync()
  assert.equal(store.objects.size, 0, 'looking at a file keeps nothing')
  assert.equal(await assets.keepAll(), 0)
  assert.ok(store.objects.has(refOf(PNG)))
})

test('pictures the host could not keep, or cannot give, are counted', async () => {
  const full = { ...host(), put: async () => { throw new Error('the disk is full') } }
  assert.equal(await new SlideAssets(full, opened()).keepAll(), 1)
  assert.equal(await new SlideAssets(host(false), opened()).keepAll(), 1)
  assert.equal(await new SlideAssets(host(), opened(['kition-asset:gone'])).keepAll(), 1)
})
