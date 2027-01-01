// What plays a slide show: the player of the slides' pictures, the sounds and the clips, over an
// engine and elements of this file's own.
import { afterEach, beforeEach, test } from 'node:test'
import assert from 'node:assert/strict'
import { MotionSounds } from './motionSounds.ts'
import { ShowMedia } from './showMedia.ts'
import { SlidePlayer } from './slidePlayer.ts'

/** Lets what was asked for come. */
const settled = async () => {
  for (let turn = 0; turn < 20; turn += 1) await Promise.resolve()
}

/** The elements the players made, and the addresses they have for bytes. */
let made
let addresses
/** The clock, what waits for it and the frames asked for. */
let now
let timers
let frames
const real = {}

class FakeTarget {
  #heard = new Map()
  addEventListener(kind, run) {
    this.#heard.set(kind, [...(this.#heard.get(kind) ?? []), run])
  }
  removeEventListener(kind, run) {
    this.#heard.set(kind, (this.#heard.get(kind) ?? []).filter((one) => one !== run))
  }
  emit(kind, event = {}) {
    for (const run of this.#heard.get(kind) ?? []) run(event)
  }
}

class FakeElement extends FakeTarget {
  constructor(tag) {
    super()
    this.tag = tag
    this.dataset = {}
    this.style = {}
    this.paused = true
    this.ended = false
    this.currentTime = 0
    this.duration = 10
    this.volume = 1
    /** What the browser says to playing: nothing, or why not. */
    this.refusal = null
    /** The addresses it was told to play. */
    this.played = []
    made.push(this)
  }
  append() {}
  after() {}
  remove() {
    this.removed = true
  }
  removeAttribute(name) {
    delete this[name]
  }
  getBoundingClientRect() {
    return { left: 0, top: 0, width: 960, height: 540 }
  }
  getContext() {
    return null
  }
  contains() {
    return false
  }
  async play() {
    if (this.refusal) throw new DOMException('no', this.refusal)
    if (!this.src) return
    this.paused = false
    this.played.push(this.src)
    this.emit('play')
  }
  pause() {
    if (this.paused) return
    this.paused = true
    this.emit('pause')
  }
}

const globals = {
  window: Object.assign(new FakeTarget(), {
    setTimeout: (run, wait) => {
      timers.push({ run, at: now + wait })
      return timers.length
    },
    clearTimeout: (id) => void (timers[id - 1] && (timers[id - 1].run = null)),
    setInterval: () => 0,
    clearInterval: () => undefined,
    requestAnimationFrame: (run) => frames.push(run),
    cancelAnimationFrame: (id) => void (frames[id - 1] = null),
  }),
  document: { createElement: (tag) => new FakeElement(tag) },
  Audio: class extends FakeElement {
    constructor() {
      super('audio')
    }
  },
  HTMLVideoElement: class {},
  Node: FakeElement,
  ResizeObserver: class {
    observe() {}
    disconnect() {}
  },
  ImageData: class {
    constructor(data, width) {
      Object.assign(this, { data, width, height: data.length / 4 / width })
    }
  },
}

beforeEach(() => {
  made = []
  addresses = { given: [], taken: [] }
  now = 1000
  timers = []
  frames = []
  for (const [name, value] of Object.entries(globals)) {
    real[name] = Object.getOwnPropertyDescriptor(globalThis, name)
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true })
  }
  real.now = performance.now
  performance.now = () => now
  real.given = URL.createObjectURL
  real.taken = URL.revokeObjectURL
  URL.createObjectURL = () => {
    addresses.given.push(`blob:${addresses.given.length}`)
    return addresses.given.at(-1)
  }
  URL.revokeObjectURL = (url) => void addresses.taken.push(url)
})

afterEach(() => {
  for (const name of Object.keys(globals)) {
    if (real[name]) Object.defineProperty(globalThis, name, real[name])
    else delete globalThis[name]
  }
  performance.now = real.now
  URL.createObjectURL = real.given
  URL.revokeObjectURL = real.taken
})

/** The next frame, `ms` later. */
const frame = async (ms = 16) => {
  now += ms
  const due = frames.splice(0).filter(Boolean)
  for (const run of due) run()
  await settled()
  return due.length
}

/** A clip as `slidePlayback` tells of it. */
const clip = (id, more = {}) => ({
  id, media: id, contentType: 'video/mp4', video: true, frame: [0, 0, 100, 100], autoplay: false, loop: false, rewind: false,
  acrossSlides: false, hide: false, fullScreen: false, volume: 1, trimStart: 0, trimEnd: 0, fadeIn: 0, fadeOut: 0, ...more,
})
const slideOf = (...clips) => ({ size: [960, 540], clips })
const showMedia = (doc) => new ShowMedia(doc, new FakeElement('div'), new FakeElement('canvas'), { controls: false, narration: true, label: '' })
/** The elements that play clips, in the order they were made. */
const clips = () => made.filter((element) => element.tag === 'video')
const boxes = () => made.filter((element) => element.className === 'slides-show-clip')
/** An engine with media whose bytes come when `bytes[id]` is called. */
const slowly = () => {
  const bytes = {}
  const reads = []
  return { bytes, reads, invoke: (what, id) => (reads.push([what, id]), new Promise((resolve, reject) => (bytes[id] = (error) => (error ? reject(error) : resolve(new Uint8Array(16)))))) }
}
const atOnce = () => {
  const reads = []
  return { reads, invoke: async (what, id) => (reads.push([what, id]), new Uint8Array(16)) }
}

test('clips of two slides with one number are two clips', async () => {
  const media = showMedia(atOnce())
  media.enter(0, slideOf(clip(5, { acrossSlides: true, autoplay: true, media: 1 })))
  await settled()
  media.leave()
  media.enter(1, slideOf(clip(5, { media: 2 })))
  media.cue({ step: 0, at: 0, play: 5 })
  await settled()
  const [first, second] = clips()
  assert.equal(clips().length, 2)
  assert.deepEqual([first.played.length, second.played.length], [1, 1], 'each plays its own')
  media.cue({ step: 0, at: 0, stop: 5 })
  assert.deepEqual([first.paused, second.paused], [false, true], 'the slide shown stops its own')
  media.close()
})

test('a clip stopped or paused before its bytes came does not start by itself', async () => {
  const doc = slowly()
  const media = showMedia(doc)
  media.enter(0, slideOf(clip(1, { autoplay: true }), clip(2), clip(3, { autoplay: true })))
  media.cue({ step: 0, at: 0, play: 2 })
  media.cue({ step: 0, at: 0, stop: 1 })
  media.cue({ step: 0, at: 0, pause: 2 })
  for (const id of [1, 2, 3]) doc.bytes[id]()
  await settled()
  assert.deepEqual(clips().map((element) => element.played.length), [0, 0, 1])
  // And plays when it is asked to again.
  media.cue({ step: 0, at: 0, pause: 2 })
  await settled()
  assert.equal(clips()[1].played.length, 1)
  media.close()
})

test('a full screen video that cannot be played leaves the slide in view', async () => {
  for (const how of ['play', 'error', 'bytes']) {
    made = []
    const doc = slowly()
    const media = showMedia(doc)
    media.enter(0, slideOf(clip(1, { autoplay: true, fullScreen: true })))
    const [video] = clips()
    const [box] = boxes()
    if (how === 'play') video.refusal = 'NotSupportedError'
    doc.bytes[1](how === 'bytes' ? new Error('gone') : undefined)
    await settled()
    if (how === 'error') {
      assert.equal(box.dataset.full, 'true')
      video.emit('error')
    }
    assert.equal(box.dataset.full, undefined, how)
    assert.equal(box.dataset.state, 'failed', how)
    media.close()
  }
})

test('one that waits for a press plays with the next one', async () => {
  const media = showMedia(atOnce())
  media.enter(0, slideOf(clip(1, { autoplay: true, fullScreen: true })))
  const [video] = clips()
  video.refusal = 'NotAllowedError'
  await settled()
  assert.equal(boxes()[0].dataset.full, undefined)
  video.refusal = null
  window.emit('keydown', {})
  await settled()
  assert.equal(video.played.length, 1)
  assert.equal(boxes()[0].dataset.full, 'true')
  media.close()
})

test('one media is read once for all its clips and let go at the end', async () => {
  const doc = atOnce()
  const media = showMedia(doc)
  media.enter(0, slideOf(clip(1, { media: 7 }), clip(2, { media: 7 })))
  await settled()
  media.leave()
  media.enter(1, slideOf(clip(1, { media: 7 })))
  await settled()
  media.close()
  await settled()
  assert.equal(doc.reads.length, 1)
  assert.equal(addresses.given.length, 1)
  assert.deepEqual(addresses.taken, addresses.given)
})

test('no clip goes on once no slide is shown', async () => {
  const media = showMedia(atOnce())
  media.enter(0, slideOf(clip(1, { acrossSlides: true, autoplay: true, loop: true })))
  await settled()
  media.leave()
  assert.equal(clips()[0].paused, false, 'over the next slide it does')
  media.clear()
  assert.equal(clips()[0].paused, true)
  media.close()
})

/** What an engine was asked for, with an answer to each: a slide of `steps`. */
const engine = (playback = {}) => {
  const asked = []
  const answer = {
    size: [960, 540], steps: [{ trigger: null, length: 0, loops: false }], triggers: [], cues: [], clips: [], gap: null,
    transition: { kind: 'none', option: '', duration: 0, parts: false, advanceOnClick: true, advanceAfter: null, sound: null }, ...playback,
  }
  /** How long a picture takes to draw. */
  const slow = { ms: 0 }
  return {
    asked,
    slow,
    invoke: async (what, ...given) => {
      asked.push([what, ...given])
      if (what === 'slidePlayback') return JSON.stringify(answer)
      now += slow.ms
      const width = what === 'renderTransition' ? given[4] : given[1]
      return new Uint8Array(width * 4)
    },
  }
}
const pictures = (doc) => doc.asked.filter(([what]) => what !== 'slidePlayback')
const player = (doc, events) => new SlidePlayer(doc, () => null, 1920, () => undefined, events)

test('what repeats is still once no slide is shown', async () => {
  const doc = engine({ steps: [{ trigger: null, length: 100, loops: true }] })
  const playing = player(doc)
  await playing.open(0)
  for (let turn = 0; turn < 20; turn += 1) await frame()
  const before = pictures(doc).length
  assert.ok(before > 10, 'it goes on after its step')
  playing.leave()
  await settled()
  for (let turn = 0; turn < 5; turn += 1) await frame()
  assert.ok(pictures(doc).length <= before + 1, `${pictures(doc).length - before} more pictures`)
  assert.equal(await frame(), 0, 'and no frame is asked for')
})

test('a click ends what repeats, in its first round too', async () => {
  for (const rounds of [0, 1]) {
    const doc = engine({ steps: [{ trigger: null, length: 1000, loops: true }] })
    const playing = player(doc)
    await playing.open(0)
    await frame(300 + rounds * 1000)
    await frame()
    if (rounds === 0) assert.ok(playing.finish(), 'the click ends the step')
    else playing.endRepeats()
    for (let turn = 0; turn < 5; turn += 1) await frame()
    assert.equal(await frame(), 0, `${rounds} rounds`)
    assert.deepEqual(pictures(doc).at(-1).slice(0, 5), ['renderSlidePlayed', 0, 1920, new Uint32Array([0]), -1])
  }
})

test('a slide that was slow to draw does not make the next one small', async () => {
  const doc = engine({ steps: [{ trigger: null, length: 400, loops: false }] })
  const playing = player(doc)
  await playing.open(0)
  doc.slow.ms = 80
  for (let turn = 0; turn < 8; turn += 1) await frame()
  const widths = () => pictures(doc).filter(([, , , , step]) => step === 0).map(([, , width]) => width)
  assert.ok(Math.min(...widths()) < 1920, 'drawn smaller while it is slow')
  doc.slow.ms = 0
  doc.asked.length = 0
  await playing.open(1)
  await frame()
  assert.equal(widths()[0], 1920)
})

test('a slide without its animations is one in every picture, and starts nothing', async () => {
  const told = []
  const transition = { kind: 'pan', option: 'left', duration: 100, parts: true, advanceOnClick: true, advanceAfter: null, sound: null }
  const doc = engine({ transition })
  const playing = player(doc, { cue: (cue) => told.push(cue) })
  await playing.open(1, { from: { slide: 0, done: [0], still: true }, still: true })
  await frame(50)
  await frame(100)
  await frame()
  const [, slide, , only] = doc.asked.find(([what]) => what === 'slidePlayback')
  assert.deepEqual([slide, only], [1, new Uint32Array([])])
  const drawn = pictures(doc)
  const between = drawn.filter(([what]) => what === 'renderTransition')
  assert.ok(between.length > 0)
  for (const [, , left, , done] of between) assert.deepEqual([left, done], [undefined, undefined])
  const after = drawn.filter(([what]) => what === 'renderSlidePlayed')
  assert.ok(after.length > 0)
  for (const [, , , , , , none] of after) assert.deepEqual(none, new Uint32Array([]))
  assert.deepEqual(told, [])
})

/** A slide with `time` of its own, its first step `atOnce` ms long and one step for each of `clicks`; `gap` is the engine's. */
const timed = (time, gap, atOnce, clicks, { transition = 0, more = [] } = {}) =>
  engine({
    gap, steps: [atOnce, ...clicks].map((length) => ({ trigger: null, length, loops: false })).concat(more),
    transition: { kind: transition ? 'pan' : 'none', option: 'left', duration: transition, parts: false, advanceOnClick: true, advanceAfter: time, sound: null },
  })
/** Lets the slide go on by itself, with what a person does at their times; when each click's step starts and the slide is left, in ms from when it is in. */
const goesBy = async (playing, done = []) => {
  const starts = []
  const todo = [...done]
  for (let turn = 0; turn < 5000; turn += 1) {
    const next = playing.goesOn()
    const at = todo.length ? now - playing.stayed() + todo[0][0] : Infinity
    if (next && Math.max(now, next.at) < at) {
      now = Math.max(now, next.at)
      if (next.step === undefined) return { starts, left: playing.stayed() }
      starts.push(playing.stayed())
      playing.play(next.step)
      await frame(0)
    } else if (at <= now + 10) {
      now = Math.max(now, at)
      todo.shift()[1]()
      await frame(0)
    } else await frame(10)
  }
  throw new Error('it never goes on')
}
const near = (given, wanted, what) => {
  assert.equal(given.starts.length, wanted.starts.length, what)
  for (const [at, start] of [...wanted.starts, wanted.left].entries()) assert.ok(Math.abs([...given.starts, given.left][at] - start) < 0.01, `${what}: ${JSON.stringify(given)}, not ${JSON.stringify(wanted)}`)
}

test('a slide with a time of its own spreads its steps over it', async () => {
  for (const [time, gap, atOnce, clicks, starts, left, transition] of [
    [6000, 1500, 0, [0, 0, 0], [1500, 3000, 4500], 6000],
    [6000, 4000 / 3, 0, [1000, 1000], [4000 / 3, 11000 / 3], 6000],
    [2000, 0, 0, [2000, 2000], [0, 2000], 4000],
    [5000, 1000, 2000, [0], [3000], 5000],
    [0, 0, 0, [1000, 1000], [0, 1000], 2000],
    [3000, 1000, 0, [0, 0], [1000, 2000], 3000, 1500],
    [1000, 1000, 0, [], [], 1000],
  ]) {
    const playing = player(timed(time, gap, atOnce, clicks, { transition }))
    await playing.open(1, transition ? { from: { slide: 0, done: [0] } } : {})
    near(await goesBy(playing), { starts, left }, `${time} ms with ${atOnce} ms and ${clicks}`)
  }
  const waits = player(timed(null, null, 0, [0]))
  await waits.open(0)
  await frame()
  assert.equal(waits.goesOn(), undefined, 'one without a time waits for a click')
})

test('a click by hand plays the next step, and the others keep their gap after it', async () => {
  const click = (playing) => () => void (playing.finish() || playing.play(playing.next()))
  for (const [clicks, gap, at, starts, left] of [
    [[0, 0, 0], 1500, [500], [2000, 3500], 6000],
    [[0, 0, 0], 1500, [100, 200, 300], [], 6000],
    // The second click ends the step that the first one started.
    [[1000, 1000], 4000 / 3, [500, 700], [700 + 4000 / 3], 6000],
  ]) {
    const playing = player(timed(6000, gap, 0, clicks))
    await playing.open(0)
    near(await goesBy(playing, at.map((ms) => [ms, click(playing)])), { starts, left }, `${clicks} with clicks at ${at}`)
  }
  // Steps longer than the slide's time: it is left as the last one ends, which a click ended.
  const playing = player(timed(1000, 0, 0, [3000]))
  await playing.open(0)
  near(await goesBy(playing, [[1800, click(playing)]]), { starts: [0], left: 1800 }, 'a long step ended by a click')
})

test('a step taken back waits for the slide\'s time again', async () => {
  const playing = player(timed(6000, 2000, 0, [0, 0]))
  await playing.open(0)
  const { starts } = await goesBy(playing, [[2500, () => playing.undo()]])
  assert.deepEqual(starts, [2000, 8500, 10500])
})

test('a click on an object plays its step without moving the slide\'s own', async () => {
  const playing = player(timed(6000, 2000, 0, [0, 0], { more: [{ trigger: 7, length: 500, loops: false }] }))
  await playing.open(0)
  near(await goesBy(playing, [[2100, () => playing.play(3)]]), { starts: [2000, 4000], left: 6000 }, 'a step of an object between')
})

test('a slide has been there from when it is in, not from when it comes', async () => {
  const playing = player(timed(null, null, 0, [], { transition: 1500 }))
  await playing.open(1, { from: { slide: 0, done: [0] } })
  assert.equal(playing.stayed(), 0)
  await frame(700)
  assert.equal(playing.stayed(), 0, 'on its way in')
  await frame(900)
  assert.equal(playing.stayed(), 0, 'in')
  await frame(400)
  assert.equal(playing.stayed(), 400)
})

test('a slide left says so before the next one comes', async () => {
  const told = []
  const playing = player(engine(), { opening: () => told.push('left'), entered: (slide) => told.push(slide) })
  await playing.open(0)
  await playing.open(1)
  playing.leave()
  assert.deepEqual(told, ['left', 0, 'left', 1, 'left'])
})

test('sounds play over each other', async () => {
  const sounds = new MotionSounds(atOnce())
  sounds.play(1)
  sounds.play(2)
  await settled()
  const playing = made.filter((element) => !element.paused)
  assert.deepEqual(playing.map((element) => element.src), ['blob:0', 'blob:1'])
  sounds.close()
  await settled()
  assert.ok(made.every((element) => element.paused))
  assert.deepEqual(addresses.taken, addresses.given)
})

test('a sound read too late does not play on the next slide', async () => {
  const doc = slowly()
  const sounds = new MotionSounds(doc)
  sounds.play(1)
  sounds.leave()
  sounds.play(2)
  doc.bytes[1]()
  doc.bytes[2]()
  await settled()
  assert.equal(made.flatMap((element) => element.played).length, 1)
  sounds.close()
})

test('sounds play to their end after the pictures are gone', async () => {
  for (const how of ['end', 'press']) {
    made = []
    addresses = { given: [], taken: [] }
    const sounds = new MotionSounds(atOnce())
    sounds.play(1)
    await settled()
    sounds.finish()
    const playing = made.find((element) => !element.paused)
    assert.ok(playing, 'it goes on')
    await settled()
    assert.deepEqual(addresses.taken, [])
    if (how === 'press') window.emit('pointerdown')
    else {
      playing.ended = true
      playing.paused = true
      playing.emit('ended')
    }
    await settled()
    assert.ok(playing.paused)
    assert.deepEqual(addresses.taken, addresses.given, how)
  }
})
