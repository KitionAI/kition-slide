// The File menu's rows for the slides' other format (copyRows.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { COPY_ROWS, copyPath, copyRows } from './copyRows.ts'

const t = (key) => key

test('a .pptx offers Save as Kition Presentation, a .kslide Export › PowerPoint', () => {
  assert.deepEqual(copyRows('Decks/Plan.pptx', t), [{ label: 'saveAsKslide', command: 'file.saveAsKslide' }])
  assert.deepEqual(copyRows('Plan.KSLIDE', t), [{ label: 'exportAs', rows: [{ label: 'powerPointPresentation', command: 'file.exportPptx' }] }])
  assert.deepEqual(copyRows('notes.txt', t), [])
  assert.equal(COPY_ROWS.get('file.saveAsKslide'), 'kslide')
  assert.equal(COPY_ROWS.get('file.exportPptx'), 'pptx')
})

test('the copy is written beside the slides, named after them', () => {
  assert.equal(copyPath('Decks/Plan.pptx', 'Plan.pptx', 'kslide'), 'Decks/Plan.kslide')
  assert.equal(copyPath('Plan.kslide', 'Plan.kslide', 'pptx'), 'Plan.pptx')
  assert.equal(copyPath('', 'Untitled slide', 'pptx'), 'Untitled slide.pptx')
})
