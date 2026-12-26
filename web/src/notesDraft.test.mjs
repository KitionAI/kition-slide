// The notes field's own state (notesDraft.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { NotesDrafts } from './notesDraft.ts'

const FIRST = 'slide:256'
const SECOND = 'slide:257'

/** A field over an engine that takes the notes written, or refuses them while `refuses`. */
function field() {
  const engine = { calls: [], refuses: false, wait: null }
  const drafts = new NotesDrafts(async (call) => {
    engine.calls.push(call)
    await engine.wait
    return !engine.refuses
  })
  return { engine, drafts }
}

test('a field nobody typed in shows the notes as they are, and leaving it writes nothing', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: 'Revenue Q1' })
  assert.equal(drafts.shown(FIRST), 'Revenue Q1')
  // Someone else changes them while the field has the keyboard.
  drafts.read({ slide: FIRST, text: 'Revenue Q2' })
  assert.equal(drafts.shown(FIRST), 'Revenue Q2')
  await drafts.write()
  assert.deepEqual(engine.calls, [])
})

test('what was typed is shown and written, once', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: 'Revenue Q2' })
  drafts.type(FIRST, 'Revenue Q3')
  assert.equal(drafts.shown(FIRST), 'Revenue Q3')
  await drafts.write()
  await drafts.write()
  assert.deepEqual(engine.calls, [{ id: FIRST, text: 'Revenue Q3' }])
  assert.equal(drafts.shown(FIRST), 'Revenue Q3', 'until the slide\'s notes are read again')
  drafts.read({ slide: FIRST, text: 'Revenue Q3' })
  drafts.read({ slide: FIRST, text: 'Revenue Q4' })
  assert.equal(drafts.shown(FIRST), 'Revenue Q4', 'then the slide\'s own are')
})

test('what was typed back to what it was is not written, unless something was in between', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: 'A' })
  drafts.type(FIRST, 'A')
  await drafts.write()
  assert.deepEqual(engine.calls, [])
  drafts.type(FIRST, 'B')
  await drafts.write()
  drafts.type(FIRST, 'A')
  await drafts.write()
  assert.deepEqual(engine.calls.map(({ text }) => text), ['B', 'A'], 'the slide has B by then')
})

test('what was typed goes to the slide it was typed on, whichever is shown', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: '' })
  drafts.type(FIRST, 'For the first')
  assert.equal(drafts.shown(SECOND), null, 'nothing is typed on a slide whose notes are not read')
  drafts.read({ slide: SECOND, text: 'The second' })
  assert.equal(drafts.shown(SECOND), 'The second')
  await drafts.write()
  assert.deepEqual(engine.calls, [{ id: FIRST, text: 'For the first' }])
})

test('what the engine refused is kept, and written the next time', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: '' })
  drafts.read({ slide: SECOND, text: '' })
  drafts.type(FIRST, 'Say hello')
  engine.refuses = true
  await drafts.write()
  assert.equal(drafts.shown(FIRST), 'Say hello')
  // Another slide is typed on meanwhile: both are there still.
  drafts.type(SECOND, 'And goodbye')
  engine.refuses = false
  await drafts.write()
  assert.deepEqual(engine.calls.map(({ id }) => id), [FIRST, FIRST, SECOND])
  await drafts.write()
  assert.equal(engine.calls.length, 3)
})

test('what was typed while the last was written is written too', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: '' })
  let go
  engine.wait = new Promise((resolve) => { go = resolve })
  drafts.type(FIRST, 'One')
  const written = drafts.write()
  drafts.type(FIRST, 'One two')
  go()
  await written
  drafts.read({ slide: FIRST, text: 'One' })
  assert.equal(drafts.shown(FIRST), 'One two')
  await drafts.write()
  assert.deepEqual(engine.calls.map(({ text }) => text), ['One', 'One two'])
})

test('what was typed on a slide the deck no longer has is forgotten', async () => {
  const { engine, drafts } = field()
  drafts.read({ slide: FIRST, text: '' })
  drafts.type(FIRST, 'Gone')
  drafts.keepThose([SECOND])
  await drafts.write()
  assert.deepEqual(engine.calls, [])
})
