// The order the slide panel's pictures are drawn in (thumbnailOrder.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { nextThumbnail, restAfter } from './thumbnailOrder.ts'

/** The order a panel draws `count` slides in; `scroll` changes what is in view after a number of them. */
function drawn(count, current, inView, scroll = {}) {
  const left = Array.from({ length: count }, (_, at) => at)
  const order = []
  let view = new Set(inView)
  for (let next = nextThumbnail(left, current, view); next; next = nextThumbnail(left, current, view)) {
    order.push(next.inView ? next.at : `rest ${next.at}`)
    left.splice(left.indexOf(next.at), 1)
    if (scroll[order.length]) view = new Set(scroll[order.length])
  }
  return order
}

test('the current slide is drawn first, then those in view, then the rest', () => {
  assert.deepEqual(drawn(7, 4, [2, 3, 4]), [4, 2, 3, 'rest 0', 'rest 1', 'rest 5', 'rest 6'])
})

test('slides scrolled into view go ahead of those nobody sees', () => {
  assert.deepEqual(drawn(7, 0, [0, 1], { 3: [5, 6] }), [0, 1, 'rest 2', 5, 6, 'rest 3', 'rest 4'])
})

test('the engine rests as long as a slow picture took it, and not after a quick one', () => {
  assert.equal(restAfter(12), 0)
  assert.equal(restAfter(190), 190)
  assert.equal(restAfter(4000), 500)
})
