// Comments from start to end in the editor, saved and opened again: node tests/comment-roundtrip.mjs
// [chromium|webkit]. On the comments test host (tests/comments/host.html), as the person the host
// runs commands for: two threads are added, one is replied to, edited and resolved, the editor goes
// to the other, a third is added and deleted; the frame's panel shows them; the document is saved
// through the host (and as a .pptx with modern comment parts) and opened again, and every thread,
// reply, edit and state is there.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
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
const until = async (check, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
/** Runs one of the editor's own commands as the host does for the person (origin "system"). */
const host = (name, params = {}) => page.evaluate(async ([c, p]) => (await window.commentsHost.connection.ai.run([{ command: c, params: p }], false, { origin: 'system' })).completed[0]?.result ?? null, [name, params])
const threads = async () => (await host('comment.list'))?.threads ?? []
const thread = async (id) => (await threads()).find((t) => t.id === id)

async function openAs(role) {
  await page.goto(`${origin}/tests/comments/host.html?modes=classic${role ? `&role=${role}` : ''}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(1500)
  return page.frameLocator('#kit')
}

try {
  let kit = await openAs(null)
  await kit.getByTestId('slides-slide-1').click()

  // Add, reply, edit, resolve.
  const [slide1, slide2] = (await host('file.inspect')).slides.map((slide) => slide.id)
  const first = await host('comment.add', { body: 'First thread', anchor: { page: slide2, point: { x: 100, y: 100 } } })
  const second = await host('comment.add', { body: 'Second thread', anchor: { page: slide1 } })
  step('adds threads', Boolean(first?.id && second?.id), JSON.stringify({ first, second }))
  await host('comment.reply', { id: first?.id, body: 'A reply' })
  await host('comment.edit', { id: (await thread(first?.id))?.comments?.[0]?.id, body: 'First thread, edited' })
  await host('comment.resolve', { id: first?.id })
  const one = await thread(first?.id)
  step(
    'replies, edits and resolves',
    one?.resolved === true && one?.comments?.map((c) => c.body).join('|') === 'First thread, edited|A reply',
    JSON.stringify(one),
  )

  // Go to the other thread: its slide.
  const went = await host('comment.goto', { id: second?.id })
  step('goes to a thread\'s slide', went?.page === slide1 && went?.id === second?.id, JSON.stringify(went))

  // Add and delete.
  const third = await host('comment.add', { body: 'Third thread', anchor: { page: slide1 } })
  await host('comment.delete', { id: third?.id })
  step('deletes a thread', (await threads()).length === 2 && !(await thread(third?.id)))

  // The frame's panel shows them.
  await kit.getByTestId('ribbon-tab-review').click()
  await kit.getByTestId('slides-show-comments').click()
  const panel = kit.getByTestId('slides-comments-panel')
  step('the panel shows the threads', await until(async () => {
    const text = (await panel.textContent()) ?? ''
    return text.includes('Second thread') && !text.includes('Third thread')
  }))

  // Saved as a .pptx: modern comment parts.
  const pptx = await host('file.saveBytes', { format: 'pptx' })
  const bytes = Buffer.from(pptx?.data ?? '', 'base64').toString('latin1')
  step('a .pptx holds modern comment parts', bytes.includes('ppt/comments/modernComment_') && bytes.includes('ppt/authors.xml'))

  // Saved through the host and opened again: all of it is there.
  const saved = await page.evaluate(() => window.commentsHost.connection.save())
  step('saves through the host', saved.saved === true, JSON.stringify(saved))
  await page.evaluate(() => window.commentsHost.reopen(null))
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await page.waitForTimeout(1500)
  kit = page.frameLocator('#kit')
  const reopened = await threads()
  const again = reopened.find((t) => t.comments?.[0]?.body === 'First thread, edited')
  step('opened again, the threads are there', reopened.length === 2 && reopened.some((t) => t.comments?.[0]?.body === 'Second thread'), JSON.stringify(reopened))
  step('with the reply, the edit and the resolution', again?.resolved === true && again?.comments?.[1]?.body === 'A reply', JSON.stringify(again))
} catch (error) {
  failures += 1
  console.log(`FAIL ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
