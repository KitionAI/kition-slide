// The File menu's rows for the slides' other format (copyRows.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { SAVE_AS_KSLIDE, copyPath, copyRows } from './copyRows.ts'

const t = (key) => key

test('a .pptx offers Save as Kition Presentation, a .kslide no row: the export dialog writes its .pptx', () => {
  assert.deepEqual(copyRows('Decks/Plan.pptx', t), [{ label: 'saveAsKslide', command: 'file.saveAsKslide' }])
  assert.deepEqual(copyRows('Plan.KSLIDE', t), [])
  assert.deepEqual(copyRows('notes.txt', t), [])
  assert.equal(SAVE_AS_KSLIDE, 'file.saveAsKslide')
  for (const path of ['Plan.pptx', 'Plan.potx', 'Plan.ppsx', 'Plan.kslide']) {
    assert.ok(copyRows(path, t).every((row) => row.command === SAVE_AS_KSLIDE), `${path}: no row exports a format of its own`)
  }
})

test('the copy is written beside the slides, named after them', () => {
  assert.equal(copyPath('Decks/Plan.pptx', 'Plan.pptx', 'kslide'), 'Decks/Plan.kslide')
  assert.equal(copyPath('Plan.kslide', 'Plan.kslide', 'pptx'), 'Plan.pptx')
  assert.equal(copyPath('', 'Untitled slide', 'pptx'), 'Untitled slide.pptx')
})
