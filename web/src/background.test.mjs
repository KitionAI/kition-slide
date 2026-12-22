// The engine's background work goes to it one by one (background.ts), without a browser.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { inBackground } from './background.ts'

test('at most one request of the background waits in the engine, whoever asks', async () => {
  const engine = {}
  let waiting = 0
  let most = 0
  const done = []
  const work = (name) => async () => {
    waiting += 1
    most = Math.max(most, waiting)
    await new Promise((answer) => setTimeout(answer, 1))
    waiting -= 1
    done.push(name)
    return name
  }
  const answers = await Promise.all(['picture', 'photo', 'media', 'picture 2'].map((name) => inBackground(engine, work(name))))
  assert.equal(most, 1)
  assert.deepEqual(done, ['picture', 'photo', 'media', 'picture 2'])
  assert.deepEqual(answers, done)
})

test('work that fails tells the one who asked and does not stop the next', async () => {
  const engine = {}
  const failed = inBackground(engine, () => Promise.reject(new Error('gone')))
  const next = inBackground(engine, async () => 'next')
  await assert.rejects(failed, /gone/)
  assert.equal(await next, 'next')
})

test('one document does not wait for another', async () => {
  const never = inBackground({}, () => new Promise(() => undefined))
  assert.ok(never)
  assert.equal(await inBackground({}, async () => 'drawn'), 'drawn')
})
