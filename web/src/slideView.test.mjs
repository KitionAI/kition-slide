// The person's view of the slides as the host keeps it (slideView.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { keptSlide, parseViewState } from './slideView.ts'

test('a kept view is read only in its own version and shape', () => {
  assert.deepEqual(parseViewState({ v: 1, slide: 'slide:7', index: 2, zoom: 1.5 }), { v: 1, slide: 'slide:7', index: 2, zoom: 1.5 })
  assert.equal(parseViewState({ v: 2, slide: 'slide:7' }), null)
  assert.equal(parseViewState(null), null)
  assert.equal(parseViewState('v1'), null)
  assert.deepEqual(parseViewState({ v: 1, slide: 'x', index: -1, zoom: 0 }), { v: 1 })
  assert.deepEqual(parseViewState({ v: 1, zoom: 99 }), { v: 1, zoom: 4 }, 'the zoom within the canvas limits')
})

test('the kept slide is found by its id, and a slide that is gone shows nothing else', () => {
  const slides = [{ id: 'slide:3' }, { id: 'slide:9' }, { id: 'slide:12' }]
  assert.equal(keptSlide({ v: 1, slide: 'slide:12', index: 0 }, slides), 2, 'by id, wherever it moved')
  assert.equal(keptSlide({ v: 1, slide: 'slide:40', index: 1 }, slides), null, 'gone: the file opens where it opens')
  assert.equal(keptSlide({ v: 1, index: 1 }, slides), 1, 'no id: by place')
  assert.equal(keptSlide({ v: 1, index: 5 }, slides), null)
  assert.equal(keptSlide(null, slides), null)
})
