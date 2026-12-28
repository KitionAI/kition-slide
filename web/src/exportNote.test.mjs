// What the person reads of a PowerPoint file that does not hold all of the slides (exportNote.ts).
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { exportLeft, savedThreadNotice } from './exportNote.ts'

test('only a save without a place for the threads warns, once per thread', async () => {
  const ids = new Set()
  let missing = ['a']
  const read = async () => missing
  const notice = (keeps) => savedThreadNotice(said('en-US'), keeps, read, ids)
  assert.equal(await notice(true), null)
  assert.equal(await notice(false), 'The comments of a deleted slide are left out.')
  assert.equal(await notice(false), null)
  missing = ['a', 'b']
  assert.match(await notice(false), /2 threads/)
  missing = []
  assert.equal(await notice(false), null)
  missing = ['a']
  assert.match(await notice(false), /deleted slide/)
})

/** The strings of the two languages, read from the catalogs (`'key': 'words'`, English first). */
const source = readFileSync(new URL('./strings.ts', import.meta.url), 'utf8')
const said = (language) => (key, params = {}) => {
  const words = [...source.matchAll(new RegExp(`^  '${key.replaceAll('.', '\\.')}': '(.*)',$`, 'gm'))].map((match) => match[1])
  assert.equal(words.length, 2, `${key} is in both catalogs`)
  return words[language === 'en-US' ? 0 : 1].replace(/\{(\w+)\}/g, (_, name) => String(params[name]))
}
const answer = (note) => JSON.stringify({ data: '', extension: 'pptx', bytes: 0, ...(note ? { note } : {}) })

// The engine's words for one and for more of each (crates/engine/engine/tests/export_pptx.rs asserts them).
const ONE = 'The .pptx does not hold 1 comment thread of a deleted slide; the deleted object of 1 comment thread: the comments are on the slide; the account of who wrote 1 comment: the name is there; the pressure of 1 pen stroke; 1 pen dot; the saturation of 1 picture.'
const MORE = 'The .pptx does not hold 2 comment threads of deleted slides; the deleted object of 3 comment threads: the comments are on the slide; the account of who wrote 4 comments: the name is there; the pressure of 5 pen strokes; 6 pen dots; the saturation of 7 pictures.'

test('each thing the file does not hold is said in the person\'s language', () => {
  assert.equal(
    exportLeft(said('en-US'), answer(ONE)),
    'The comments of a deleted slide are left out. 1 comment thread of a deleted object is on its slide instead. 1 pen stroke has the same width all along. 1 pen dot is left out. 1 picture has its original saturation.',
  )
  const chinese = exportLeft(said('zh-CN'), answer(MORE))
  for (const count of [2, 3, 5, 6, 7]) assert.match(chinese, new RegExp(` ${count} `), chinese)
  assert.doesNotMatch(chinese, /[a-z]{2}/i, 'no English in the Chinese notice')
})

test('the charts other programs show as one of another type are said', () => {
  const note = (charts) => answer(`The .pptx does not hold the type of ${charts}: other programs show a column, bar, line, area or doughnut chart.`)
  assert.equal(exportLeft(said('en-US'), note('1 chart')), '1 chart is a column, bar, line, area or doughnut chart in other programs.')
  const chinese = exportLeft(said('zh-CN'), note('2 charts'))
  assert.match(chinese, / 2 /)
  assert.doesNotMatch(chinese, /[a-z]{2}/i, 'no English in the Chinese notice')
})

test('nothing is said of a file that holds everything, nor of what a person does not see', () => {
  assert.equal(exportLeft(said('en-US'), answer()), null)
  assert.equal(exportLeft(said('en-US'), null), null, 'an export that failed')
  assert.equal(exportLeft(said('en-US'), answer('The .pptx does not hold the account of who wrote 1 comment: the name is there.')), null)
})

test('what the editor has no words for is said as the engine says it', () => {
  assert.equal(exportLeft(said('en-US'), answer('The .pptx does not hold 1 pen dot; the sound of 2 clicks.')), '1 pen dot is left out. the sound of 2 clicks')
})
