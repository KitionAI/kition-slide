// The comments panel, driven as a person drives it: node tests/comment-panel.mjs [chromium|webkit].
// On the comments test host (tests/comments/host.html), which finds people to mention
// (`people.mention`) and records whom it is told to tell (`people.notify`):
// - four threads by three people are in the slides (written with the engine, each by its author); the panel's search narrows the list to the
//   threads whose text or author matches, each filter (open, resolved, all, mine: written by the
//   person or mentioning them) lists its threads, and the sort lists them newest first or in the
//   slides' order;
// - a thread is started, replied to and edited in the panel, each time mentioning someone picked
//   after typing "@": `comment.list` has the mentions, the panel marks them, and the host is told
//   once per post about the people it adds; the thread is resolved, the panel goes to another
//   thread's slide, and a thread is deleted there;
// - saved as a .pptx, the comment text says "@Name" and Kition's mentions extension holds each
//   name and range, with no user id; the document saved through the host and the .pptx are each
//   opened again and `comment.list` gives the same threads and mentions (the .pptx alone by name),
//   which the panel marks again.
import fs from 'node:fs'
import { inflateRawSync } from 'node:zlib'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import init, { SlideDocument } from '../public/engine/kition_slide_kit.js'

const which = process.argv[2] ?? 'chromium'
await init({ module_or_path: fs.readFileSync(new URL('../public/engine/kition_slide_kit_bg.wasm', import.meta.url)) })
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 80) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
/** Runs one of the editor's own commands as the host does for the person (origin "system"). */
const host = (name, params = {}) => page.evaluate(async ([c, p]) => (await window.commentsHost.connection.ai.run([{ command: c, params: p }], false, { origin: 'system' })).completed[0]?.result ?? null, [name, params])
const threads = async () => (await host('comment.list'))?.threads ?? []
const notified = () => page.evaluate(() => window.commentsHost.notified)
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
/** A comment's mentions, each with its members in one order. */
const mentionsOf = (comment) => (comment?.mentions ?? []).map(({ person, name, start, length }) => ({ person, name, start, length }))

/** The files of a zip package, by name, as text. */
function unzip(bytes) {
  const files = new Map()
  let end = bytes.length - 22
  while (end >= 0 && bytes.readUInt32LE(end) !== 0x06054b50) end -= 1
  if (end < 0) return files
  let at = bytes.readUInt32LE(end + 16)
  for (let i = 0; i < bytes.readUInt16LE(end + 10); i += 1) {
    const method = bytes.readUInt16LE(at + 10)
    const size = bytes.readUInt32LE(at + 20)
    const nameLength = bytes.readUInt16LE(at + 28)
    const extra = bytes.readUInt16LE(at + 30)
    const comment = bytes.readUInt16LE(at + 32)
    const local = bytes.readUInt32LE(at + 42)
    const name = bytes.subarray(at + 46, at + 46 + nameLength).toString('utf8')
    const start = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28)
    const data = bytes.subarray(start, start + size)
    files.set(name, (method === 8 ? inflateRawSync(data) : data).toString('utf8'))
    at += 46 + nameLength + extra + comment
  }
  return files
}

/** The sample deck with four threads by three people in it. */
const REVIEWED = 'Reviewed.kslide'

/**
 * Makes [`REVIEWED`] with the engine alone, each comment written by its author at its time: only a
 * person's own session names them. Answers the file (base64), the second slide's id and the threads.
 */
function reviewed() {
  const doc = SlideDocument.open('Sample.kslide', fs.readFileSync(new URL('../public/sample/Sample.kslide', import.meta.url)))
  const run = (command, params = {}) => JSON.parse(doc.execute(command, JSON.stringify(params)))
  const [slide1, slide2] = run('file.inspect').slides.map((slide) => slide.id)
  const by = (me, name, params) => {
    doc.setIdentity(me, name)
    return run('comment.add', params)
  }
  const mine = by('user:local', 'Local User', { body: 'Budget numbers need a source', anchor: { page: slide1 }, created: '2026-12-01T09:00:00Z' })
  const colours = by('user:grace', 'Grace Hopper', { body: 'Swap the chart colours', anchor: { page: slide2 }, created: '2026-12-03T09:00:00Z' })
  const ask = by('user:alan', 'Alan Turing', {
    body: 'Ask @Local User about the budget',
    mentions: [{ person: 'user:local', name: 'Local User', start: 4, length: 11 }],
    anchor: { page: slide2 },
    created: '2026-12-02T09:00:00Z',
  })
  const typo = by('user:alan', 'Alan Turing', { body: 'Typo in the title', anchor: { page: slide1 }, created: '2026-11-30T09:00:00Z' })
  run('comment.resolve', { id: typo.id })
  const { data } = run('file.saveBytes', { format: 'kslide' })
  doc.free()
  return { data, slide2, mine, colours, ask, typo }
}

async function openAs(role, path) {
  await page.evaluate(([r, p]) => window.commentsHost.reopen(r, p), [role, path])
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(1500)
  return page.frameLocator('#kit')
}

try {
  await page.goto(`${origin}/tests/comments/host.html?modes=classic`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  const { data, slide2, mine, colours, ask, typo } = reviewed()
  await page.evaluate(([p, bytes]) => window.commentsHost.put(p, bytes), [REVIEWED, data])
  let kit = await openAs(null, REVIEWED)
  const panel = kit.getByTestId('slides-comments-panel')
  const listed = () => panel.locator('[data-testid="slides-comments-panel-thread"]').evaluateAll((all) => all.map((each) => each.getAttribute('data-thread')))
  const card = (id) => panel.locator(`[data-testid="slides-comments-panel-thread"][data-thread="${id}"]`)

  // Four threads by three people; the person is user:local ("Local User").
  const order = (await threads()).map((t) => t.id)
  step('opens four threads', order.length === 4 && [mine, colours, ask, typo].every((t) => order.includes(t?.id)), JSON.stringify(order))

  await kit.getByTestId('ribbon-tab-review').click()
  await kit.getByTestId('slides-show-comments').click()
  step('the panel lists every thread in the slides\' order', await until(async () => same(await listed(), order)), JSON.stringify(await listed().catch(() => null)))

  // (a) Search: the threads whose text or author matches.
  const search = kit.getByTestId('slides-comments-panel-search')
  step('the panel has a search field', (await search.count()) === 1)
  await search.fill('chart')
  step('search narrows the list to the matching thread', await until(async () => same(await listed(), [colours.id])), JSON.stringify(await listed()))
  await search.fill('alan')
  step('search finds threads by their author', await until(async () => same(await listed(), order.filter((id) => id === ask.id || id === typo.id))), JSON.stringify(await listed()))
  await search.fill('budget source')
  step('every word of the search must match', await until(async () => same(await listed(), [mine.id])), JSON.stringify(await listed()))
  await search.fill('')
  step('an empty search lists every thread', await until(async () => same(await listed(), order)))

  // (b) Filters.
  const filter = (name) => kit.getByTestId(`slides-comments-panel-filter-${name}`)
  const filtered = async (name, wanted) => {
    await filter(name).click()
    return until(async () => same(await listed(), order.filter((id) => wanted.includes(id))))
  }
  step('the panel offers the open, resolved, all and mine filters', (await Promise.all(['open', 'resolved', 'all', 'mine'].map((name) => filter(name).count()))).every((n) => n === 1))
  step('open lists the unresolved threads', await filtered('open', [mine.id, colours.id, ask.id]), JSON.stringify(await listed()))
  step('resolved lists the resolved thread', await filtered('resolved', [typo.id]), JSON.stringify(await listed()))
  step('mine lists the person\'s own thread and the one mentioning them', await filtered('mine', [mine.id, ask.id]), JSON.stringify(await listed()))
  step('all lists every thread', await filtered('all', order), JSON.stringify(await listed()))

  // (c) Sort.
  const sort = kit.getByTestId('slides-comments-panel-sort')
  step('the panel sorts in the slides\' order at first', (await sort.inputValue()) === 'position')
  await sort.selectOption('newest')
  step('newest first reorders the threads', await until(async () => same(await listed(), [colours.id, ask.id, mine.id, typo.id])), JSON.stringify(await listed()))
  await sort.selectOption('position')
  step('the slides\' order comes back', await until(async () => same(await listed(), order)), JSON.stringify(await listed()))

  // (d) Mentions in a new thread, a reply and an edit, through the panel.
  await kit.getByTestId('slides-slide-1').click()
  await until(async () => (await kit.getByTestId('slides-status').textContent())?.startsWith('Slide 2 of'))
  /**
   * Types `before`, then "@" + `query`, picks `person` from the people the field offers (its list
   * `${field's test id without -input}-people`), then types `after`; an edit's field is focused
   * already, with the caret after its text.
   */
  const mention = async (field, before, query, person, after = '', { click = true } = {}) => {
    if (click) await field.click()
    await field.pressSequentially(`${before}@${query}`, { delay: 20 })
    const people = (await field.getAttribute('data-testid')).replace(/-input$/, '-people')
    const offered = kit.getByTestId(people).getByRole('option', { name: person, exact: true })
    const found = await until(async () => (await offered.count()) === 1)
    if (found) await offered.click()
    if (after) await field.pressSequentially(after, { delay: 20 })
    return found
  }
  await kit.getByTestId('slides-comments-panel-new').click()
  const composer = kit.getByTestId('slides-comments-panel-composer-input')
  step('typing "@" in a new comment offers the people the host finds', await mention(composer, 'Please check ', 'Ad', 'Ada Lovelace', 'the totals'))
  await kit.getByTestId('slides-comments-panel-composer-send').click()
  const newBody = 'Please check @Ada Lovelace the totals'
  let posted = null
  await until(async () => (posted = (await threads()).find((t) => t.comments?.[0]?.body === newBody)) !== undefined)
  const ada = { person: 'user:ada', name: 'Ada Lovelace', start: 13, length: 13 }
  step('the new thread lists its mention', same(mentionsOf(posted?.comments?.[0]), [ada]), JSON.stringify(posted))
  step('the new thread is on the current slide', posted?.anchor?.page === slide2, JSON.stringify(posted?.anchor))
  step('the host is told once, about Ada', await until(async () => (await notified()).length === 1), JSON.stringify(await notified()))
  const told = await notified()
  step('with her id and the comment\'s text', same(told[0]?.people, ['user:ada']) && told[0]?.message === newBody, JSON.stringify(told))
  const marked = card(posted?.id).locator('.kui-comment-mention[data-person="user:ada"]')
  step('the panel marks the mention', await until(async () => (await marked.first().textContent()) === '@Ada Lovelace'))

  await card(posted.id).getByTestId('slides-comments-panel-thread-body').first().click()
  const reply = card(posted.id).getByTestId('slides-comments-panel-thread-reply-input')
  step('typing "@" in a reply offers people', await mention(reply, 'Thanks ', 'Gr', 'Grace Hopper'))
  await card(posted.id).getByTestId('slides-comments-panel-thread-reply-send').click()
  const grace = { person: 'user:grace', name: 'Grace Hopper', start: 7, length: 13 }
  let replied = null
  await until(async () => (replied = (await threads()).find((t) => t.id === posted.id))?.comments?.length === 2)
  step('the reply lists its mention', replied?.comments?.[1]?.body === 'Thanks @Grace Hopper' && same(mentionsOf(replied?.comments?.[1]), [grace]), JSON.stringify(replied))
  step('the host is told about Grace alone', await until(async () => (await notified()).length === 2) && same((await notified())[1]?.people, ['user:grace']), JSON.stringify(await notified()))

  await card(posted.id).getByTestId('slides-comments-panel-thread-edit').first().click()
  const editor = card(posted.id).getByTestId('slides-comments-panel-thread-editor-input')
  await until(async () => (await editor.evaluate((element) => element === document.activeElement && element.selectionStart === element.value.length)) === true)
  step('typing "@" in an edit offers people', await mention(editor, ' with ', 'Al', 'Alan Turing', '', { click: false }))
  await card(posted.id).getByTestId('slides-comments-panel-thread-editor-send').click()
  const editedBody = `${newBody} with @Alan Turing`
  const alan = { person: 'user:alan', name: 'Alan Turing', start: editedBody.indexOf('@Alan'), length: 12 }
  let edited = null
  await until(async () => (edited = (await threads()).find((t) => t.id === posted.id))?.comments?.[0]?.body === editedBody)
  step('the edit keeps Ada and adds Alan', same(mentionsOf(edited?.comments?.[0]), [ada, alan]), JSON.stringify(edited))
  step('the host is told about Alan alone', await until(async () => (await notified()).length === 3) && same((await notified())[2]?.people, ['user:alan']), JSON.stringify(await notified()))
  step('the panel marks both mentions', await until(async () => (await card(posted.id).locator('.kui-comment-mention').count()) >= 3))

  // (e) The rest of a thread's life in the panel: resolve, go to another thread, delete.
  await card(posted.id).getByTestId('slides-comments-panel-thread-resolve').first().click()
  step('resolves the thread', await until(async () => (await threads()).find((t) => t.id === posted.id)?.resolved === true))
  await card(mine.id).getByTestId('slides-comments-panel-thread-body').first().click()
  step('a thread pressed in the panel shows its slide', await until(async () => (await kit.getByTestId('slides-status').textContent())?.startsWith('Slide 1 of')))
  await card(typo.id).getByTestId('slides-comments-panel-thread-delete').first().click()
  step('deletes a thread', await until(async () => !(await threads()).some((t) => t.id === typo.id)) && await until(async () => (await card(typo.id).count()) === 0))
  const before = await threads()
  step('the host was told once per post', (await notified()).length === 3, JSON.stringify(await notified()))

  // Saved as a .pptx: "@Name" in the text, the names and ranges in Kition's extension, no user id.
  const pptx = await host('file.saveBytes', { format: 'pptx' })
  const parts = unzip(Buffer.from(pptx?.data ?? '', 'base64'))
  const commentParts = [...parts].filter(([name]) => /^ppt\/comments\/[^/]+\.xml$/.test(name)).map(([, xml]) => xml)
  const xml = commentParts.join('\n')
  const mentionTag = (m) => new RegExp(`<k:mention name="${m.name}" start="${m.start}" length="${m.length}"\\s*/>`)
  step('a .pptx says "@Name" in the comment text', xml.includes(`>${editedBody}<`) && xml.includes('>Thanks @Grace Hopper<'), commentParts.map((part) => part.slice(0, 300)).join(' | '))
  step('and holds the mentions in Kition\'s extension', xml.includes('uri="https://kition.ai/ns/slide/mentions/1"') && [ada, alan, grace].every((m) => mentionTag(m).test(xml)), xml.match(/<k:mentions[\s\S]*?<\/k:mentions>/g)?.join(' | ') ?? 'none')
  step('and no user id of the host', !/user:/.test(xml), xml.match(/user:[^"<]*/g)?.join(' | ') ?? '')

  // Saved through the host and opened again: the threads and mentions are there and marked.
  const saved = await page.evaluate(() => window.commentsHost.connection.save())
  step('saves through the host', saved.saved === true, JSON.stringify(saved))
  kit = await openAs(null, REVIEWED)
  // A slide's threads read from a file come oldest first; the seeded ones were dated out of order,
  // so the threads are compared by their text, not their place in the list.
  const strip = (list) =>
    list
      .map((t) => ({ resolved: t.resolved, comments: t.comments.map((c) => ({ body: c.body, mentions: mentionsOf(c) })) }))
      .sort((a, b) => a.comments[0].body.localeCompare(b.comments[0].body))
  const reopened = await threads()
  step('opened again, comment.list gives the same threads and mentions', same(strip(reopened), strip(before)), JSON.stringify(reopened))
  await kit.getByTestId('ribbon-tab-review').click()
  await kit.getByTestId('slides-show-comments').click()
  step('and the panel marks the mentions', await until(async () => (await kit.getByTestId('slides-comments-panel').locator('.kui-comment-mention[data-person="user:ada"]').count()) >= 1))

  // The .pptx opened alone: the same mentions, each named by its name (the file holds no user id).
  await page.evaluate(([p, data]) => window.commentsHost.put(p, data), ['Mentions.pptx', pptx?.data ?? ''])
  kit = await openAs(null, 'Mentions.pptx')
  const fromPptx = await threads()
  const byName = (list) => strip(list).map((t) => ({ ...t, comments: t.comments.map((c) => ({ ...c, mentions: c.mentions.map((m) => ({ ...m, person: m.name })) })) }))
  step('the .pptx opened again gives the same threads and mentions by name', same(strip(fromPptx), byName(before)), JSON.stringify(fromPptx))
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
