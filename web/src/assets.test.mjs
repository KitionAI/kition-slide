// The slides' assets in the host's store (assets.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { SlideAssets, MediaUnavailable, NotKept, keepMedia, mediaMime } from './assets.ts'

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
  shown: async () => [{ asset: refOf(PNG), mime: 'image/png' }],
  bytes: async (ref) => (ref === refOf(PNG) ? PNG : new Uint8Array()),
  wanted: async () => wanted,
  lacking: async () => wanted,
  revision: async () => 1,
  give: async () => true,
  unheld: async () => [PNG, ...wanted].map((one) => ({ asset: typeof one === 'string' ? one : refOf(one), mime: 'image/png' })),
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

test('a picture only Undo brings back is not counted', async () => {
  const engine = { ...opened(['kition-asset:gone']), lacking: async () => [] }
  assert.equal(await new SlideAssets(host(), engine).keepAll(), 0)
})

const GIF = new Uint8Array([0x47, 0x49, 0x46, 0x38, 5])

test('a picture dropped in while a copy that only names its media is made is kept too', async () => {
  const store = host()
  const pictures = [PNG]
  let revision = 1
  const engine = {
    ...opened(),
    shown: async () => pictures.map((bytes) => ({ asset: refOf(bytes), mime: 'image/png' })),
    bytes: async (ref) => pictures.find((bytes) => refOf(bytes) === ref) ?? new Uint8Array(),
    revision: async () => revision,
  }
  let written = 0
  const copy = await new SlideAssets(store, engine).writeKept(async () => {
    // The first time, the picture came after the others were kept and before the slides were written.
    if (written++ === 0) {
      pictures.push(GIF)
      revision++
    }
    return new Uint8Array([pictures.length])
  })
  assert.equal(written, 2, 'written again for the slides as they are now')
  assert.deepEqual([...copy], [2])
  assert.ok(store.objects.has(refOf(GIF)), 'the copy names no picture the host has not')
})

test('a copy of slides that never rest, or name a picture the host refuses, is not written', async () => {
  let revision = 0
  const busy = { ...opened(), revision: async () => ++revision }
  await assert.rejects(new SlideAssets(host(), busy).writeKept(async () => new Uint8Array(1)), (error) => error instanceof NotKept && error.count === 0)
  let written = 0
  const full = { ...host(), put: async () => null }
  await assert.rejects(new SlideAssets(full, opened()).writeKept(async () => new Uint8Array(++written)), (error) => error instanceof NotKept && error.count === 1)
  assert.equal(written, 0)
})

test('a save waits for a picture on its way, and not for good', async () => {
  const lacking = [refOf(GIF)]
  const engine = { ...opened(lacking), wanted: async () => [...lacking], lacking: async () => [...lacking], give: async () => { lacking.pop(); return true } }
  const store = host()
  await store.put(GIF)
  const late = { ...store, get: (ref) => new Promise((resolve) => setTimeout(() => resolve(store.get(ref)), 20)) }
  const assets = new SlideAssets(late, engine)
  let shown = 0
  assets.onTook = () => shown++
  assert.equal(await assets.arrive(), 0, 'it came while the save waited')
  assert.equal(shown, 1, 'and the slide shows it')

  lacking.push(refOf(GIF))
  const silent = new SlideAssets({ ...store, get: () => new Promise(() => {}) }, engine)
  assert.equal(await silent.arrive(30), 1, 'a host that never answers holds the save back for a while only')
})

test('what a .kslide shows is in the host before it is saved, and what the store does not take is counted and tried again', async () => {
  const store = host()
  const assets = new SlideAssets(store, opened())
  await assets.keepShown()
  assert.ok(store.objects.has(refOf(PNG)))
  assert.deepEqual(await assets.missing(true), [])

  let full = true
  const disk = { ...store, put: async (bytes) => (full ? null : store.put(bytes)), get: async () => null }
  const refused = new SlideAssets(disk, opened())
  await refused.keepShown()
  assert.deepEqual(await refused.missing(true), [refOf(PNG)])
  full = false
  await refused.keepShown()
  assert.deepEqual(await refused.missing(true), [], 'the next save stores it')

  const silent = new SlideAssets({ ...store, put: () => new Promise(() => {}), get: async () => null }, opened())
  await silent.keepShown(30)
  assert.deepEqual(await silent.missing(true, 30), [refOf(PNG)], 'a store that never answers holds the save back for a while only')
})

test('a .kslide names pictures nobody has here, and holds only those packed with it: the others are counted', async () => {
  const gone = refOf(GIF)
  assert.deepEqual(await new SlideAssets(host(), opened([gone])).missing(true), [gone], 'the store does not give it either')
  const store = host()
  await store.put(GIF)
  assert.deepEqual(await new SlideAssets(store, opened([gone])).missing(true), [], 'it is there: only the engine had not got it yet')
  assert.deepEqual(await new SlideAssets(host(false), opened([gone])).missing(true), [refOf(PNG), gone], 'a host that keeps none has neither')
  const packed = { ...opened(), unheld: async () => [] }
  assert.deepEqual(await new SlideAssets(host(false), packed).missing(true), [], 'the file holds what it shows')
  assert.deepEqual(await new SlideAssets(store, { ...opened(), unheld: async () => [{ asset: gone, mime: 'image/gif' }] }).missing(false), [gone], 'a .pptx is without it, though it came since')
})

/** An engine whose slides hold `pictures`, a list the test adds to. */
const holding = (pictures) => ({
  ...opened(),
  assets: async () => pictures.map((bytes) => ({ asset: refOf(bytes), mime: 'image/png' })),
  shown: async () => pictures.map((bytes) => ({ asset: refOf(bytes), mime: 'image/png' })),
  unheld: async () => pictures.map((bytes) => ({ asset: refOf(bytes), mime: 'image/png' })),
  bytes: async (ref) => pictures.find((bytes) => refOf(bytes) === ref) ?? new Uint8Array(),
})

test('a picture put in while a save waits for another goes to the store too, and so does one put in while the file is written', async () => {
  const store = host()
  const pictures = [PNG]
  const slow = {
    ...store,
    put: async (bytes) => {
      await new Promise((resolve) => setTimeout(resolve, 10))
      if (pictures.length === 1) pictures.push(GIF)
      return store.put(bytes)
    },
  }
  const assets = new SlideAssets(slow, holding(pictures))
  await assets.keepShown()
  assert.ok(store.objects.has(refOf(GIF)), 'the save is made with both of them stored')
  const JPG = new Uint8Array([0xff, 0xd8, 7])
  pictures.push(JPG)
  assert.deepEqual(await assets.missing(true), [])
  assert.ok(store.objects.has(refOf(JPG)))
})

/** Waits until `check` holds. */
const until = async (check, what) => {
  for (let n = 0; n < 200; n++) {
    if (check()) return
    await new Promise((resolve) => setTimeout(resolve, 5))
  }
  assert.fail(what)
}

test('an asset that never comes, or never goes, holds up no other, and is tried again', async () => {
  const silent = () => new Promise(() => {})
  const store = host()
  await store.put(PNG)
  await store.put(GIF)
  const lacking = new Set([refOf(PNG), refOf(GIF)])
  const engine = { ...opened(), wanted: async () => [...lacking], give: async (ref) => lacking.delete(ref) }
  let stuck = true
  const assets = new SlideAssets({ ...store, get: (ref) => (stuck && ref === refOf(PNG) ? silent() : store.get(ref)) }, engine, { transfer: 20, retry: [10, 100] })
  void assets.sync()
  await until(() => !lacking.has(refOf(GIF)), 'the other one came')
  assert.ok(lacking.has(refOf(PNG)))
  stuck = false
  await until(() => !lacking.size, 'the store answers again: it came without a change of the slides')

  const pictures = [PNG, GIF]
  const other = host()
  const putting = new SlideAssets({ ...other, put: (bytes) => (bytes === PNG ? silent() : other.put(bytes)) }, holding(pictures))
  await putting.keepShown(50)
  assert.ok(other.objects.has(refOf(GIF)), 'the store took the other one')
})

test('a picture the store did not have yet is asked for again on its own, a few times', async () => {
  const store = host()
  const lacking = new Set([refOf(PNG)])
  const engine = { ...opened(), wanted: async () => [...lacking], give: async (ref) => lacking.delete(ref) }
  let asked = 0
  const late = { ...store, get: async (ref) => (++asked < 3 ? null : store.get(ref)) }
  let shown = 0
  const assets = new SlideAssets(late, engine, { transfer: 1000, retry: [5, 5] })
  assets.onTook = () => shown++
  assert.equal(await assets.sync(), false)
  await store.put(PNG)
  await until(() => shown === 1, 'the sender had stored it by the third time')

  asked = -1000
  lacking.add(refOf(PNG))
  await new SlideAssets(late, engine, { transfer: 1000, retry: [5, 5] }).sync()
  await new Promise((resolve) => setTimeout(resolve, 60))
  assert.equal(asked, -997, 'and not for ever')
})

test('bytes that are another asset\'s are not taken for the one asked for', async () => {
  const wrong = { ...host(), put: async () => null, get: async () => ({ bytes: GIF.slice().buffer, mime: 'image/png' }) }
  const engine = { ...opened([refOf(PNG)]), bytes: async () => new Uint8Array(), unheld: async () => [{ asset: refOf(PNG), mime: 'image/png' }], give: async () => { throw new Error('other bytes') } }
  const assets = new SlideAssets(wrong, engine, { transfer: 1000, retry: [] })
  await assets.sync()
  assert.deepEqual(await assets.missing(true), [refOf(PNG)])
})
