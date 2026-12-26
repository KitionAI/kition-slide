// The notes field's own state (notesDraft.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { notesToWrite, shownNotes } from './notesDraft.ts'

test('a field nobody typed in shows the notes as they are, and leaving it writes nothing', () => {
  assert.equal(shownNotes(null, 'slide:256', 'Revenue Q1'), 'Revenue Q1')
  // Someone else changes them while the field has the keyboard.
  assert.equal(shownNotes(null, 'slide:256', 'Revenue Q2'), 'Revenue Q2')
  assert.equal(notesToWrite(null, 'slide:256', 'Revenue Q2'), null)
})

test('what was typed is shown and written, once', () => {
  const draft = { slide: 'slide:256', text: 'Revenue Q3', written: false }
  assert.equal(shownNotes(draft, 'slide:256', 'Revenue Q2'), 'Revenue Q3')
  assert.deepEqual(notesToWrite(draft, 'slide:256', 'Revenue Q2'), { id: 'slide:256', text: 'Revenue Q3' })
  assert.equal(notesToWrite({ ...draft, written: true }, 'slide:256', 'Revenue Q2'), null)
  assert.equal(notesToWrite(draft, 'slide:256', 'Revenue Q3'), null, 'typed back to what it was')
})

test('what was typed goes to the slide it was typed for', () => {
  const draft = { slide: 'slide:256', text: 'For the first', written: false }
  assert.equal(shownNotes(draft, 'slide:257', 'The second'), 'The second')
  assert.deepEqual(notesToWrite(draft, 'slide:257', 'For the first'), { id: 'slide:256', text: 'For the first' })
  // Typed before the editor knew the slide's id.
  assert.deepEqual(notesToWrite({ text: 'New', written: false }, 'slide:258', ''), { id: 'slide:258', text: 'New' })
})
