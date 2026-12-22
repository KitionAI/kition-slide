// How long the slides wait before they save themselves (saveDelay.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { saveDelay } from './saveDelay.ts'

test('a document that saves quickly is saved a second after its last change', () => {
  assert.equal(saveDelay(null), 1000)
  assert.equal(saveDelay(40), 1000)
})

test('one that takes long to save is saved less often, and never later than half a minute', () => {
  assert.equal(saveDelay(1000), 8000)
  assert.equal(saveDelay(60_000), 30_000)
})
