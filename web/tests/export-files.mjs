// Which exports write several files, so that the export dialog's Choose… asks the host for a folder
// and not for one file: node tests/export-files.mjs. Prints PASS or FAIL per step.
import { exportsSeveralFiles, rangeSlideCount } from '../src/exportFiles.ts'

let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

// The ranges the engine reads in `pages`: each slide once, an empty range the current slide.
step('a movie of a range asks for one file', !exportsSeveralFiles('mp4', 'range', '1-2', 3))
step('a movie of the deck asks for one file', !exportsSeveralFiles('mp4', 'deck', undefined, 3))
const counts = [['', 1], ['  ', 1], [undefined, 1], ['3', 1], [' 2 ', 1], ['1-2', 2], ['1-3,5', 4], ['2-4, 3', 3], ['4,4', 1], ['2-2', 1]]
for (const [pages, count] of counts) step(`the range ${JSON.stringify(pages)} names ${count} slide${count === 1 ? '' : 's'}`, rangeSlideCount(pages) === count, String(rangeSlideCount(pages)))
for (const pages of ['3-1', 'a', '1-', '1-2-3', '0', '1,,2', '1.5']) step(`the malformed range ${JSON.stringify(pages)} names no slide`, rangeSlideCount(pages) === 0, String(rangeSlideCount(pages)))

// A folder for a picture of each of several slides.
for (const format of ['png', 'jpg']) {
  step(`All slides of a deck of 3 as ${format} asks for a folder`, exportsSeveralFiles(format, 'all', '1-3', 3))
  step(`a range of two slides as ${format} asks for a folder`, exportsSeveralFiles(format, 'range', '1-2', 3))
  step(`a range of slides 1-3,5 as ${format} asks for a folder`, exportsSeveralFiles(format, 'range', '1-3,5', 5))
}
// A file for one picture, and for a format that writes one file.
for (const format of ['png', 'jpg']) {
  step(`the current slide as ${format} asks for a file`, !exportsSeveralFiles(format, 'current', '2', 3))
  step(`a range of one slide as ${format} asks for a file`, !exportsSeveralFiles(format, 'range', '2', 3))
  step(`an empty range as ${format} (the current slide) asks for a file`, !exportsSeveralFiles(format, 'range', '', 3))
  step(`All slides of a deck of one as ${format} asks for a file`, !exportsSeveralFiles(format, 'all', '1-1', 1))
}
for (const [format, scope, pages] of [['pdf', 'deck', undefined], ['pdf', 'range', '1-3'], ['pdf', 'current', '1'], ['txt', undefined, undefined]]) {
  step(`${format} (${scope ?? 'the whole deck'}) is one file and asks for a file`, !exportsSeveralFiles(format, scope, pages, 3))
}

process.exit(failures ? 1 : 0)
