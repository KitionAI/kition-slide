// The built engine reads the page's clock and the browser's time zone (kition-sdk's clock, platform
// E24), with no browser: the date a new date field is saved with, the date it is drawn with, and the
// time of a comment. The test sets both, so it does not depend on the day it runs
// (case regressions/issue-date-field-without-a-date). Needs `pnpm engine`.
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import init, { SlideDocument } from '../public/engine/kition_slide_kit.js'

const web = fileURLToPath(new URL('..', import.meta.url))
await init({ module_or_path: fs.readFileSync(path.join(web, 'public/engine/kition_slide_kit_bg.wasm')) })
const { files } = JSON.parse(fs.readFileSync(path.join(web, '../resources.lock.json'), 'utf8'))
const run = (doc, command, params = {}) => JSON.parse(doc.execute(command, JSON.stringify(params)))

/** The page's clock at `utc`, `west` minutes west of UTC as getTimezoneOffset answers it. */
function page(utc, west) {
  Date.now = () => Date.parse(utc)
  Date.prototype.getTimezoneOffset = () => west
}

/** A deck with one text box that holds a date field of `format`, and the box's id. */
function dated(format) {
  const doc = SlideDocument.create('Clock.kslide', 0, 0)
  const { id } = run(doc, 'textBox.insert', { frame: { x: 80, y: 80, width: 800, height: 120 }, text: 'Due: ' })
  run(doc, 'text.edit', { id, end: true })
  run(doc, 'field.insertDateTime', format ? { format } : {})
  run(doc, 'text.exit')
  return doc
}
const saved = (doc) => run(doc, 'slide.inspect').shapes.map((shape) => shape.text ?? '').join('|')

// Shanghai: already the next day there. New York: still the old year.
for (const [utc, west, short, long] of [
  ['2031-03-04T22:30:00Z', -480, '3/5/2031', 'March 5, 2031 06:30'],
  ['2032-01-01T03:00:00Z', 300, '12/31/2031', 'December 31, 2031 22:00'],
  // A time zone whose offset counts seconds.
  ['2031-03-04T22:30:00Z', -116.93333333333334, '3/5/2031', 'March 5, 2031 00:26'],
]) {
  page(utc, west)
  assert.ok(saved(dated()).includes(`Due: ${short}`), saved(dated()))
  assert.ok(saved(dated('MMMM d, yyyy HH:mm')).includes(`Due: ${long}`), saved(dated('MMMM d, yyyy HH:mm')))
}

// The field shows the day it is, not the day it was saved: on 5 March what a slide told that day shows.
page('2031-03-04T12:00:00Z', 0)
const doc = dated()
for (let asked; (asked = JSON.parse(doc.packageResources())).length; ) {
  for (const file of asked) {
    const { sha256 } = files.find((entry) => entry.path === file)
    SlideDocument.addPackageResource(file, fs.readFileSync(path.join(web, 'public/resources/fonts', `${sha256}${path.extname(file)}`)))
  }
}
const drawn = (year = 0, month = 0, day = 0) => Buffer.from(doc.renderSlideClean(0, 960, 540, year, month, day))
const today = drawn()
assert.deepEqual(today, drawn(2031, 3, 4))
assert.notDeepEqual(today, drawn(2031, 3, 5))
page('2031-03-05T12:00:00Z', 0)
assert.deepEqual(drawn(), drawn(2031, 3, 5))
doc.free()

// A comment says when it was written, in UTC.
page('2031-03-04T22:30:00Z', -480)
const reviewed = SlideDocument.create('Clock.kslide', 0, 0)
run(reviewed, 'comment.add', { body: 'Check this' })
assert.match(JSON.stringify(run(reviewed, 'comment.list')), /2031-03-04T22:30:00/)
reviewed.free()

console.log("clock: the page's date and time, in its time zone")
