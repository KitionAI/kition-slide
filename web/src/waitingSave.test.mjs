// A save that waits for media on its way (waitingSave.ts).
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { waitingSave } from './waitingSave.ts'

function late() {
  let come
  const arrived = new Promise((resolve) => { come = resolve })
  return { arrive: () => arrived, come }
}

test('the slides are saved once what is on its way came, and once for all pauses in typing', async () => {
  const saves = []
  const { arrive, come } = late()
  const save = waitingSave(async (options) => void saves.push(options), arrive, () => false)
  const all = Promise.all([save({ auto: true }), save({ auto: true }), save({ auto: true })])
  await new Promise((resolve) => setTimeout(resolve, 5))
  assert.deepEqual(saves, [], 'waits')
  come()
  await all
  assert.deepEqual(saves, [{ auto: true }])
  await save({ auto: true })
  assert.equal(saves.length, 2, 'the next pause saves again')
})

test('a wait that fails, and a page going away, hold no save back', async () => {
  let saves = 0
  const save = async () => void saves++
  await waitingSave(save, async () => { throw new Error('the engine is gone') }, () => false)()
  assert.equal(saves, 1)
  void waitingSave(save, () => new Promise(() => {}), () => true)()
  assert.equal(saves, 2, 'at once')
})

test('a save that fails says so', async () => {
  const failed = waitingSave(async () => { throw new Error('the disk is full') }, async () => 0, () => false)
  await assert.rejects(failed({ auto: true }), /the disk is full/)
  await assert.rejects(failed(), /the disk is full/)
})

test('a save that waited answers what the save answers', async () => {
  const save = waitingSave(async () => 'not all of it is kept', async () => 0, () => false)
  assert.equal(await save(), 'not all of it is kept')
  assert.equal(await save({ auto: true }), 'not all of it is kept')
})
