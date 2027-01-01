// The slide show by hand: N and P, a
// typed number and Return, B and W, Home and End, the wheel and the right-click menu move through
// the show; after the last slide a black end screen, and one more step ends it; the editor is then
// on the slide shown last with the keyboard; the pointer and a control bar at the bottom left show
// while the pointer moves and hide after it rested. A person's mouse and keys only; the show's
// slide is read from its element, the editor's from the engine.
// node tests/hand/slideshow.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const press = async (e, key, ms = 250) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
const show = (e) => e.kit.getByTestId('slides-show')
const showing = (e) => show(e).isVisible().catch(() => false)
/** The slide the show shows (from 0), or 'end' on the end screen, or null with no show. */
const shown = async (e) => {
  if (!(await showing(e))) return null
  const at = await show(e).getAttribute('data-slide')
  return at === 'end' ? 'end' : Number(at)
}
const screen = async (e) => (await show(e).getAttribute('data-screen')) ?? null
const barShown = async (e) => (await e.kit.getByTestId('slides-show-controls').getAttribute('data-shown')) === 'true'
const cursor = (e) => e.frame().evaluate(() => getComputedStyle(document.querySelector('[data-testid=slides-show]')).cursor)

/** Clicks the pasteboard beside the slide (nothing there): nothing selected, the editor has the keyboard. */
async function clickBeside(e) {
  const box = await e.surface()
  await e.page.mouse.click(box.x + 8, box.y + box.height / 2)
  await e.wait(300)
  await e.until(async () => (await e.state()).selected === 0)
}

let prepared = false
/** Six slides; the person on slide `at`, nothing selected. */
async function prepare(e, at = 0) {
  // A segment that failed may have left its show open.
  if (await showing(e)) await press(e, 'Escape', 600)
  if (!prepared) {
    const have = (await e.state()).slides
    await e.setUp(Array.from({ length: 6 - have }, (_, k) => ({ command: 'slide.new', params: { at: have + k + 1, layout: 'titleOnly', title: `Slide ${have + k + 1}` } })))
    await e.until(async () => (await e.kit.locator('.slides-slide').count()) === 6)
    prepared = true
  }
  await e.goto(at)
  await clickBeside(e)
}

/** Starts the show with `key` (F5 from the first slide, Shift+F5 from the current one). */
async function start(e, key = 'F5') {
  await press(e, key, 700)
  assert(await e.until(() => showing(e)), `${key} starts the show`)
}

/** The middle of the show's stage on the page. */
async function middle(e) {
  const box = await show(e).boundingBox()
  return { x: box.x + box.width / 2, y: box.y + box.height / 2, box }
}

const list = [
  ['keys', async (e) => {
    await prepare(e)
    await start(e)
    assert.equal(await shown(e), 0, 'F5 starts on the first slide')
    await press(e, 'n')
    assert.equal(await shown(e), 1, 'N goes on')
    await press(e, 'p')
    assert.equal(await shown(e), 0, 'P goes back')
    for (const [key, at] of [['Space', 1], ['ArrowRight', 2], ['ArrowDown', 3], ['Enter', 4], ['PageDown', 5]]) {
      await press(e, key)
      assert.equal(await shown(e), at, `${key} goes on`)
    }
    for (const [key, at] of [['ArrowLeft', 4], ['ArrowUp', 3], ['Backspace', 2], ['PageUp', 1]]) {
      await press(e, key)
      assert.equal(await shown(e), at, `${key} goes back`)
    }
    await press(e, 'End')
    assert.equal(await shown(e), 5, 'End goes to the last slide')
    await press(e, 'Home')
    assert.equal(await shown(e), 0, 'Home goes to the first slide')
    // A typed number and Return go to that slide; a number past the deck goes nowhere.
    await press(e, '4', 150)
    assert.match(await e.kit.getByTestId('slides-show-typed').textContent(), /4/, 'the typed number shows')
    await press(e, 'Enter')
    assert.equal(await shown(e), 3, '4 and Return go to slide 4')
    await press(e, '9', 100)
    await press(e, 'Enter')
    assert.equal(await shown(e), 3, '9 and Return (past the deck) stay')
    await press(e, '1', 100)
    await press(e, '2', 100)
    await press(e, 'Backspace', 100)
    await press(e, 'Enter')
    assert.equal(await shown(e), 0, 'Backspace takes back a typed digit: 1 and Return')
    await press(e, '3', 100)
    await press(e, 'Escape')
    assert(await showing(e), 'Escape takes back a typed number first, the show stays')
    assert.equal(await e.kit.getByTestId('slides-show-typed').count(), 0, 'the typed number is gone')
    await press(e, 'Enter')
    assert.equal(await shown(e), 1, 'Return then goes on')
    // B and W black and white the screen, again brings the slide back.
    await press(e, 'b')
    assert.equal(await screen(e), 'black', 'B blacks the screen')
    await press(e, 'b')
    assert.equal(await screen(e), null, 'B again brings the slide back')
    await press(e, 'w')
    assert.equal(await screen(e), 'white', 'W whites the screen')
    await press(e, 'b')
    assert.equal(await screen(e), 'black', 'B on the white screen blacks it')
    await press(e, 'ArrowRight')
    assert.equal(await screen(e), null, 'a step brings the slide back')
    assert.equal(await shown(e), 1, 'without going on')
    // The editor's keys stay behind the show.
    const slides = (await e.state()).slides
    await press(e, 'ControlOrMeta+d')
    assert.equal((await e.state()).slides, slides, 'Cmd+D in the show duplicates nothing')
    await press(e, 'Escape', 600)
    assert(!(await showing(e)), 'Escape ends the show')
  }],
  ['wheel', async (e) => {
    await prepare(e)
    await start(e)
    const at = await middle(e)
    await e.page.mouse.move(at.x, at.y)
    await e.page.mouse.wheel(0, 100)
    await e.wait(500)
    assert.equal(await shown(e), 1, 'a wheel notch down goes on')
    await e.page.mouse.wheel(0, 100)
    await e.wait(500)
    assert.equal(await shown(e), 2, 'and another')
    await e.page.mouse.wheel(0, -100)
    await e.wait(500)
    assert.equal(await shown(e), 1, 'a notch up goes back')
    await press(e, 'End')
    await e.page.mouse.wheel(0, 100)
    await e.wait(500)
    assert.equal(await shown(e), 'end', 'past the last slide the end screen')
    await e.page.mouse.wheel(0, 100)
    await e.wait(500)
    assert.equal(await shown(e), 'end', 'the wheel does not leave the end screen')
    await press(e, 'Escape', 600)
  }],
  ['menu', async (e) => {
    await prepare(e)
    await start(e)
    const menu = e.kit.getByTestId('slides-show-menu')
    const at = await middle(e)
    await e.page.mouse.click(at.x, at.y, { button: 'right' })
    await e.wait(300)
    assert(await menu.isVisible(), 'a right-click opens the show\'s menu')
    assert.equal(await shown(e), 0, 'and does not go back or on')
    for (const id of ['next', 'previous', 'first', 'last', 'goTo', 'screen', 'end']) assert(await e.kit.getByTestId(`slides-show-cm-${id}`).isVisible(), `the menu has ${id}`)
    await e.kit.getByTestId('slides-show-cm-next').click()
    await e.wait(300)
    assert.equal(await shown(e), 1, 'Next goes on')
    assert(!(await menu.isVisible().catch(() => false)), 'and closes the menu')
    assert(await showing(e), 'the show goes on')
    // Go to Slide ▸ lists the slides.
    await e.page.mouse.click(at.x, at.y, { button: 'right' })
    await e.wait(300)
    await e.kit.getByTestId('slides-show-cm-goTo').hover()
    await e.wait(200)
    await e.kit.getByTestId('slides-show-cm-goTo-4').click()
    await e.wait(300)
    assert.equal(await shown(e), 4, 'Go to Slide ▸ 5 goes to slide 5')
    // A press beside the menu closes it and does not go on.
    await e.page.mouse.click(at.x, at.y, { button: 'right' })
    await e.wait(300)
    await e.page.mouse.click(at.x - 200, at.y - 150)
    await e.wait(300)
    assert(!(await menu.isVisible().catch(() => false)), 'a click beside the menu closes it')
    assert.equal(await shown(e), 4, 'and does not go on')
    // Keys in the menu are the menu's.
    await e.page.mouse.click(at.x, at.y, { button: 'right' })
    await e.wait(300)
    await press(e, 'ArrowDown')
    assert.equal(await shown(e), 4, 'Down in the menu moves in the menu, not the show')
    await press(e, 'Escape')
    assert(!(await menu.isVisible().catch(() => false)), 'Escape closes the menu')
    assert(await showing(e), 'and not the show')
    // Screen ▸ Black Screen.
    await e.page.mouse.click(at.x, at.y, { button: 'right' })
    await e.wait(300)
    await e.kit.getByTestId('slides-show-cm-screen').hover()
    await e.wait(200)
    await e.kit.getByTestId('slides-show-cm-black').click()
    await e.wait(300)
    assert.equal(await screen(e), 'black', 'Screen ▸ Black Screen blacks it')
    await e.page.mouse.click(at.x, at.y)
    await e.wait(300)
    assert.equal(await screen(e), null, 'a click brings the slide back')
    assert.equal(await shown(e), 4, 'without going on')
    // End Show: the editor is on the slide shown.
    await e.page.mouse.click(at.x, at.y, { button: 'right' })
    await e.wait(300)
    await e.kit.getByTestId('slides-show-cm-end').click()
    await e.wait(600)
    assert(!(await showing(e)), 'End Show ends it')
    assert(await e.until(async () => (await e.state()).slide === 4), 'the editor is on the slide shown last')
  }],
  ['show-exit-slide', async (e) => {
    // From the current slide (2): two steps on and Escape leave the editor on slide 4.
    await prepare(e, 1)
    await start(e, 'Shift+F5')
    assert.equal(await shown(e), 1, 'Shift+F5 starts on the current slide')
    await press(e, 'ArrowRight')
    await press(e, 'ArrowRight')
    assert.equal(await shown(e), 3)
    await press(e, 'Escape', 600)
    assert(!(await showing(e)), 'Escape ends the show')
    assert(await e.until(async () => (await e.state()).slide === 3), `the editor is on the slide shown last (${(await e.state()).slide})`)
    assert.equal(await e.active(), 'div.kui-app', 'the editor has the keyboard')
    await press(e, 'PageDown', 400)
    assert.equal((await e.state()).slide, 4, 'PageDown works right after the show')
    // After the last slide: the black end screen; back returns to the last slide; one more step ends it.
    await start(e)
    await press(e, 'End')
    await press(e, 'ArrowRight')
    assert.equal(await shown(e), 'end', 'a step after the last slide shows the end screen')
    assert(await e.kit.getByTestId('slides-show-ended').isVisible(), 'which says the show has ended')
    await press(e, 'ArrowLeft')
    assert.equal(await shown(e), 5, 'back from the end screen is the last slide')
    await press(e, 'Space')
    assert.equal(await shown(e), 'end')
    await press(e, 'Space', 600)
    assert(!(await showing(e)), 'one more step ends the show')
    assert(await e.until(async () => (await e.state()).slide === 5), 'the editor is on the last slide')
    assert.equal(await e.active(), 'div.kui-app', 'the editor has the keyboard')
    // A click on the end screen ends it too.
    await clickBeside(e)
    await start(e)
    await press(e, 'End')
    await press(e, 'n')
    const at = await middle(e)
    await e.page.mouse.click(at.x, at.y)
    await e.wait(600)
    assert(!(await showing(e)), 'a click on the end screen ends the show')
  }],
  ['controls', async (e) => {
    await prepare(e)
    await start(e)
    assert(!(await barShown(e)), 'the control bar is hidden as the show starts')
    assert.equal(await cursor(e), 'none', 'and so is the pointer')
    const at = await middle(e)
    await e.page.mouse.move(at.x, at.y)
    await e.page.mouse.move(at.x + 40, at.y + 20, { steps: 5 })
    await e.wait(200)
    assert(await barShown(e), 'moving the pointer shows the control bar')
    assert.notEqual(await cursor(e), 'none', 'and the pointer')
    const bar = await e.kit.getByTestId('slides-show-controls').boundingBox()
    assert(bar.x - at.box.x < at.box.width / 4 && at.box.y + at.box.height - (bar.y + bar.height) < at.box.height / 4, 'the bar is at the bottom left')
    await e.wait(2900)
    assert(!(await barShown(e)), 'the bar hides after the pointer rested 2.5 s')
    assert.equal(await cursor(e), 'none', 'and the pointer')
    // On the bar: it stays while the pointer rests there; its buttons go back, on and end.
    const next = await e.kit.getByTestId('slides-show-next').boundingBox()
    await e.page.mouse.move(next.x + next.width / 2, next.y + next.height / 2, { steps: 6 })
    await e.wait(2900)
    assert(await barShown(e), 'the bar stays while the pointer rests on it')
    await e.page.mouse.click(next.x + next.width / 2, next.y + next.height / 2)
    await e.wait(300)
    assert.equal(await shown(e), 1, 'its Next goes on')
    await e.kit.getByTestId('slides-show-previous').click()
    await e.wait(300)
    assert.equal(await shown(e), 0, 'its Previous goes back')
    await e.kit.getByTestId('slides-show-next').click()
    await e.kit.getByTestId('slides-show-end').click()
    await e.wait(600)
    assert(!(await showing(e)), 'its End Show ends the show')
    assert(await e.until(async () => (await e.state()).slide === 1), 'the editor is on the slide shown last')
  }],
  // A slide's animations play: a step on plays the next click's step on the same slide, Back takes it
  // away, the slide only goes on after its last step, and going back to it shows it built.
  ['show-animations', async (e) => {
    await prepare(e, 1)
    const [red] = await e.setUp([
      { command: 'drawing.insert', params: { kind: 'shape', frame: { x: 380, y: 300, width: 200, height: 120 }, geometry: { preset: 'rect' }, fill: { color: { rgb: '#DC1414' } }, stroke: { none: true } } },
    ])
    const [blue] = await e.setUp([
      { command: 'drawing.insert', params: { kind: 'shape', frame: { x: 60, y: 300, width: 200, height: 120 }, geometry: { preset: 'rect' }, fill: { color: { rgb: '#1414DC' } }, stroke: { none: true } } },
    ])
    await e.setUp([
      { command: 'animation.add', params: { ids: [red.id], effect: 'appear', start: 'onClick' } },
      { command: 'animation.add', params: { ids: [blue.id], effect: 'fade', start: 'onClick', duration: 1500 } },
    ])
    await clickBeside(e)
    try {
      await press(e, 'Shift+F5', 900)
      assert(await e.until(() => showing(e)), 'Shift+F5 starts the show on the slide')
      /** The colour drawn at slide point (x, y) (the slide is 960 points wide). */
      const color = (x, y) =>
        e.frame().evaluate(([x, y]) => {
          const canvas = document.querySelector('.slides-show-slide')
          const scale = canvas.width / 960
          return [...canvas.getContext('2d').getImageData(Math.round(x * scale), Math.round(y * scale), 1, 1).data]
        }, [x, y])
      const isRed = async () => { const [r, g, b] = await color(480, 360); return r > 180 && g < 80 && b < 80 }
      const isBlue = async () => { const [r, g, b] = await color(160, 360); return b > 180 && r < 80 && g < 80 }
      const step = async () => Number(await show(e).getAttribute('data-step'))
      assert.equal(await shown(e), 1, 'the show is on the slide')
      assert(!(await isRed()) && !(await isBlue()), 'shapes that come in on a click are not there yet')
      await press(e, 'ArrowRight', 400)
      assert.equal(await shown(e), 1, 'a step on stays on the slide')
      assert.equal(await step(), 1, 'and plays its first click')
      assert(await e.until(() => isRed()), 'which shows the red shape')
      assert(!(await isBlue()), 'and not yet the blue one')
      await press(e, 'ArrowRight', 300)
      assert.equal(await show(e).getAttribute('data-playing'), 'true', 'the 1.5 s fade plays')
      // Over the white slide a half-faded blue still has much of the white's red.
      const [partway] = await color(160, 360)
      assert(partway > 80, `part of the way in, the blue shape is not yet solid (red ${partway})`)
      await press(e, 'ArrowRight', 400)
      assert.equal(await shown(e), 1, 'a step on while it plays ends it, on the same slide')
      assert(await e.until(() => isBlue()), 'the blue shape shows in full')
      await press(e, 'ArrowLeft', 400)
      assert.equal(await step(), 1, 'Back takes the last click away')
      assert(await e.until(async () => !(await isBlue())), 'the blue shape is gone again')
      assert(await isRed(), 'the red one stays')
      await press(e, 'ArrowRight', 1900)
      await press(e, 'ArrowRight', 500)
      assert.equal(await shown(e), 2, 'after its last click the show goes on to the next slide')
      await press(e, 'ArrowLeft', 500)
      assert.equal(await shown(e), 1, 'Back returns to the slide')
      assert.equal(await step(), 2, 'built')
      assert(await e.until(() => isBlue()) && (await isRed()), 'with both shapes shown')
      await press(e, 'Escape', 600)
    } finally {
      // The other segments step through slides without animations.
      if (await showing(e)) await press(e, 'Escape', 600)
      await e.goto(1)
      await e.setUp([{ command: 'drawing.delete', params: { ids: [red.id, blue.id] } }])
    }
  }],
  // A slide comes in with its transition: part of the way both slides show, a step on ends it at
  // once, and Back plays it the other way round.
  ['show-transitions', async (e) => {
    await prepare(e, 3)
    const ids = (await e.inspected()).slides.map((slide) => slide.id)
    await e.setUp([
      { command: 'slide.background', params: { color: { rgb: '#1414DC' }, id: ids[3] } },
      { command: 'transition.set', params: { kind: 'push', option: 'up', duration: 2000, ids: [ids[3]] } },
      { command: 'slide.background', params: { color: { rgb: '#DC1414' }, id: ids[2] } },
    ])
    await e.goto(2)
    await clickBeside(e)
    try {
      await press(e, 'Shift+F5', 900)
      assert(await e.until(() => showing(e)), 'Shift+F5 starts the show on the slide')
      /** Whether the slide is red or blue at (x, y), as parts of it. */
      const colorAt = (x, y) =>
        e.frame().evaluate(([x, y]) => {
          const canvas = document.querySelector('.slides-show-slide')
          const [r, g, b] = canvas.getContext('2d').getImageData(Math.round(x * canvas.width), Math.round(y * canvas.height), 1, 1).data
          return r > 180 && b < 80 ? 'red' : b > 180 && r < 80 ? 'blue' : `${r} ${g} ${b}`
        }, [x, y])
      const both = async () => [await colorAt(0.98, 0.03), await colorAt(0.98, 0.97)].join(', ')
      const arriving = async () => (await show(e).getAttribute('data-arriving')) === 'true'
      /** How much of the slide's right edge is red, from its top down: where the two slides meet. */
      const meets = () =>
        e.frame().evaluate(() => {
          const canvas = document.querySelector('.slides-show-slide')
          const { data } = canvas.getContext('2d').getImageData(Math.round(0.98 * canvas.width), 0, 1, canvas.height)
          let rows = 0
          while (rows < canvas.height && data[rows * 4] > 180 && data[rows * 4 + 2] < 80) rows++
          return rows / canvas.height
        })
      /** Where the two slides meet, three times while the one pushes the other. */
      const meeting = async () => {
        const places = []
        await e.until(async () => {
          const at = await meets()
          if (at > 0.02 && at < 0.98 && at !== places.at(-1)) places.push(at)
          return places.length === 3
        }, 60, 25)
        return places
      }
      assert(await e.until(async () => (await both()) === 'red, red'), 'the red slide shows')
      await press(e, 'ArrowRight', 0)
      assert.equal(await shown(e), 3, 'a step on goes to the next slide')
      assert(await e.until(async () => (await arriving()) && (await both()) === 'red, blue', 60, 25), 'which comes in from below, pushing the red one up')
      const up = await meeting()
      assert(up.length === 3 && up[0] > up[1] && up[1] > up[2], `further up at each moment: ${up}`)
      assert(await e.until(async () => !(await arriving()) && (await both()) === 'blue, blue'), 'until it is there')
      await press(e, 'ArrowLeft', 0)
      assert.equal(await shown(e), 2, 'Back returns to the red slide')
      assert(await e.until(async () => (await arriving()) && (await both()) === 'red, blue', 60, 25), 'the way the blue one came')
      const down = await meeting()
      assert(down.length === 3 && down[0] < down[1] && down[1] < down[2], `and the red one comes down, further at each moment: ${down}`)
      assert(await e.until(async () => !(await arriving()) && (await both()) === 'red, red'), 'until the red one is there')
      await press(e, 'ArrowRight', 200)
      assert(await arriving(), 'the transition plays again')
      await press(e, 'ArrowRight', 200)
      assert(!(await arriving()), 'a step on while it plays ends it')
      assert.equal(await shown(e), 3, 'on the same slide')
      assert(await e.until(async () => (await both()) === 'blue, blue'), 'which shows in full')
      await press(e, 'Escape', 600)
    } finally {
      if (await showing(e)) await press(e, 'Escape', 600)
      // The other segments step through slides that come up at once.
      await e.setUp([{ command: 'transition.set', params: { kind: 'none', ids: [ids[3]] } }])
    }
  }],
  // The show goes through what is set up for it: not the hidden slides, on by itself after a slide's
  // time, a custom show's slides in its order, and from the last to the first where it loops.
  ['show-setup', async (e) => {
    await prepare(e, 0)
    const ids = (await e.inspected()).slides.map((slide) => slide.id)
    try {
      await e.setUp([{ command: 'slide.hide', params: { ids: [ids[1]], hidden: true } }])
      await start(e)
      assert.equal(await shown(e), 0, 'the show starts on the first slide')
      await press(e, 'ArrowRight')
      assert.equal(await shown(e), 2, 'and passes the hidden second one')
      await press(e, 'ArrowLeft')
      assert.equal(await shown(e), 0, 'going back too')
      await press(e, '2', 100)
      await press(e, 'Enter')
      assert.equal(await shown(e), 1, 'its number still goes to it')
      await press(e, 'Escape', 600)

      await e.setUp([{ command: 'transition.timing', params: { ids: [ids[2]], advanceAfter: 900, advanceOnClick: false } }])
      await start(e)
      await press(e, 'ArrowRight', 0)
      assert(await e.until(async () => (await shown(e)) === 2), 'the timed slide')
      const at = await middle(e)
      await e.page.mouse.click(at.x, at.y)
      await e.wait(200)
      assert.equal(await shown(e), 2, 'a click does not go on where the slide says so')
      assert(await e.until(async () => (await shown(e)) === 3, 30), 'its time does')
      await e.wait(1200)
      assert.equal(await shown(e), 3, 'a slide without a time waits')
      await press(e, 'Escape', 600)

      await e.setUp([
        { command: 'show.customShow', params: { name: 'Short', slides: [ids[4], ids[0]] } },
        { command: 'show.setup', params: { customShow: 'Short', loop: true } },
      ])
      await start(e)
      assert.equal(await shown(e), 4, 'a custom show starts on its first slide')
      await press(e, 'ArrowRight')
      assert.equal(await shown(e), 0, 'and goes on in its order')
      await press(e, 'ArrowRight')
      assert.equal(await shown(e), 4, 'round again after its last')
      await press(e, 'End')
      assert.equal(await shown(e), 0, 'End goes to its last slide')
      await press(e, 'Home')
      assert.equal(await shown(e), 4, 'Home to its first')
      await press(e, 'Escape', 600)
    } finally {
      if (await showing(e)) await press(e, 'Escape', 600)
      await e.setUp([
        { command: 'show.setup', params: { customShow: null, loop: false } },
        { command: 'show.customShow', params: { name: 'Short', delete: true } },
        { command: 'slide.hide', params: { ids: [ids[1]], hidden: false } },
        { command: 'transition.timing', params: { ids: [ids[2]], advanceAfter: null, advanceOnClick: true } },
      ])
    }
  }],
  // From the current slide is from that slide, the first one too, in the custom show set up or not;
  // All Slides takes the custom show and the range back.
  ['show-starts', async (e) => {
    await prepare(e, 0)
    const ids = (await e.inspected()).slides.map((slide) => slide.id)
    try {
      await e.setUp([
        { command: 'show.customShow', params: { name: 'Short', slides: [ids[4], ids[2]] } },
        { command: 'show.setup', params: { customShow: 'Short' } },
      ])
      await start(e, 'Shift+F5')
      assert.equal(await shown(e), 0, 'Shift+F5 on the first slide starts on it')
      await press(e, 'Escape', 600)
      await start(e)
      assert.equal(await shown(e), 4, 'F5 on the first of the custom show')
      await press(e, 'Escape', 600)

      await e.setUp([{ command: 'show.setup', params: { customShow: null, range: { first: 3, last: 4 } } }])
      await start(e)
      assert.equal(await shown(e), 2, 'a range starts on its first slide')
      await press(e, 'Escape', 600)
      await e.kit.getByTestId('ribbon-tab-slideShow').click()
      await e.kit.getByTestId('slides-custom-show').click()
      const all = e.kit.getByTestId('slides-custom-show-none')
      assert.notEqual(await all.getAttribute('aria-checked'), 'true', 'with a range it is not all the slides')
      await all.click()
      await e.wait(300)
      await e.kit.getByTestId('slides-custom-show').click()
      assert(await e.until(async () => (await all.getAttribute('aria-checked')) === 'true'), 'All Slides is')
      await press(e, 'Escape')
      await clickBeside(e)
      await start(e)
      assert.equal(await shown(e), 0, 'the show has all of them again')
      await press(e, 'Escape', 600)
    } finally {
      if (await showing(e)) await press(e, 'Escape', 600)
      await e.setUp([{ command: 'show.setup', params: { customShow: null, range: null } }, { command: 'show.customShow', params: { name: 'Short', delete: true } }])
    }
  }],
  // A slide with a time of its own plays its clicks' steps by itself and goes on once both are over;
  // without animations its objects are there as they stand.
  ['show-by-itself', async (e) => {
    await prepare(e, 2)
    const ids = (await e.inspected()).slides.map((slide) => slide.id)
    const [red] = await e.setUp([
      { command: 'drawing.insert', params: { kind: 'shape', frame: { x: 380, y: 300, width: 200, height: 120 }, geometry: { preset: 'rect' }, fill: { color: { rgb: '#DC1414' } }, stroke: { none: true } } },
    ])
    const isRed = () =>
      e.frame().evaluate(() => {
        const canvas = document.querySelector('.slides-show-slide')
        const [r, g, b] = canvas.getContext('2d').getImageData(Math.round(canvas.width / 2), Math.round(canvas.width * 0.375), 1, 1).data
        return r > 180 && g < 80 && b < 80
      })
    try {
      await e.setUp([
        { command: 'animation.add', params: { ids: [red.id], effect: 'spin', start: 'onClick', duration: 400 } },
        { command: 'animation.add', params: { ids: [red.id], effect: 'fadeOut', start: 'onClick', duration: 400 } },
        { command: 'transition.timing', params: { ids: [ids[2]], advanceAfter: 2500 } },
      ])
      await clickBeside(e)
      // When the show came up on the slide, each step was over and the slide was left, as the page sees it.
      await e.frame().evaluate(() => {
        window.__turns = []
        window.__watch = new MutationObserver(() => {
          const stage = document.querySelector('[data-testid=slides-show]')
          const at = stage && `${stage.dataset.slide}/${stage.dataset.step}`
          if (at && at !== window.__turns.at(-1)?.at) window.__turns.push({ at, ms: performance.now() })
        })
        window.__watch.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-slide', 'data-step'] })
      })
      await press(e, 'Shift+F5', 0)
      assert(await e.until(async () => (await shown(e)) === 3, 100), 'the slide goes on by itself')
      const turns = await e.frame().evaluate(() => (window.__watch.disconnect(), window.__turns))
      const left = turns.findIndex(({ at }) => at.startsWith('3/'))
      assert.deepEqual(turns.slice(0, left).map(({ at }) => at), ['2/0', '2/1', '2/2'], 'both steps play without a click before it')
      // 1700 ms are left beside the steps: a third of them before each and after the last.
      const [came, ...passed] = turns.slice(0, left + 1).map(({ ms }) => ms)
      for (const [at, least] of [966, 1933, 2500].entries()) assert(passed[at] - came > least - 20, `spread over the slide's time: ${passed.map((ms) => Math.round(ms - came))}`)
      await press(e, 'Escape', 600)

      await e.setUp([{ command: 'show.setup', params: { withoutAnimation: true } }, { command: 'transition.timing', params: { ids: [ids[2]], advanceAfter: null } }])
      await e.goto(2)
      await clickBeside(e)
      await start(e, 'Shift+F5')
      assert(await e.until(() => isRed()), 'without animation an object that would go is there')
      await press(e, 'ArrowRight')
      assert.equal(await shown(e), 3, 'and one step leaves the slide')
      await press(e, 'Escape', 600)
    } finally {
      if (await showing(e)) await press(e, 'Escape', 600)
      await e.goto(2)
      await e.setUp([
        { command: 'show.setup', params: { withoutAnimation: false } },
        { command: 'transition.timing', params: { ids: [ids[2]], advanceAfter: null } },
        { command: 'drawing.delete', params: { ids: [red.id] } },
      ])
    }
  }],
  // A rehearsed time is from when the slide is in, as a show then counts it: not its transition too.
  ['rehearse', async (e) => {
    await prepare(e, 2)
    const ids = (await e.inspected()).slides.map((slide) => slide.id)
    const timing = async () => (await e.ask('slide.inspect', { index: 2, select: false })).transition?.advanceAfter
    try {
      await e.setUp([{ command: 'transition.set', params: { kind: 'push', option: 'up', duration: 4000, ids: [ids[2]] } }])
      await e.kit.getByTestId('ribbon-tab-slideShow').click()
      await e.wait(300)
      await e.kit.getByTestId('slides-rehearse').click()
      await e.kit.getByTestId('slides-rehearse-current').click()
      const arriving = async () => (await show(e).getAttribute('data-arriving')) === 'true'
      assert(await e.until(async () => (await showing(e)) && (await arriving())), 'the rehearsal starts with the transition')
      assert(await e.until(async () => !(await arriving())), 'which ends')
      await e.wait(500)
      await press(e, 'ArrowRight', 0)
      assert(await e.until(async () => (await shown(e)) === 3), 'a step on leaves the slide')
      await press(e, 'Escape', 600)
      const time = await timing()
      assert(time >= 500 && time < 3500, `its time is without the 4000 ms of its transition: ${time}`)
    } finally {
      if (await showing(e)) await press(e, 'Escape', 600)
      await e.setUp([
        { command: 'transition.set', params: { kind: 'none', ids: [ids[2]] } },
        { command: 'transition.timing', params: { ids: [ids[2]], advanceAfter: null } },
      ])
      await e.kit.getByTestId('ribbon-tab-home').click()
    }
  }],
  // On the end screen nothing of the last slide goes on: no picture is drawn and no clip plays.
  ['show-end-is-still', async (e) => {
    await prepare(e, 5)
    const rate = 8000, wav = Buffer.alloc(44 + rate * 2)
    wav.write('RIFF', 0); wav.writeUInt32LE(36 + rate * 2, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22)
    wav.writeUInt32LE(rate, 24); wav.writeUInt32LE(rate * 2, 28); wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(rate * 2, 40)
    const clip = (await e.ask('audio.insert', { name: 'tone.wav', data: wav.toString('base64'), frame: { x: 60, y: 300, width: 60, height: 60 } })).id
    const [red] = await e.setUp([
      { command: 'drawing.insert', params: { kind: 'shape', frame: { x: 380, y: 300, width: 200, height: 120 }, geometry: { preset: 'rect' }, fill: { color: { rgb: '#DC1414' } }, stroke: { none: true } } },
    ])
    try {
      await e.setUp([
        { command: 'media.options', params: { ids: [clip], autoplay: true, loop: true, acrossSlides: true } },
        { command: 'animation.add', params: { ids: [red.id], effect: 'spin', start: 'withPrevious', duration: 300 } },
        { command: 'animation.timing', params: { index: 0, repeat: 'untilNextClick' } },
      ])
      await e.frame().evaluate(() => {
        window.__drawn = 0
        for (const name of ['putImageData', 'drawImage']) {
          const draw = CanvasRenderingContext2D.prototype[name]
          CanvasRenderingContext2D.prototype[name] = function (...args) {
            if (this.canvas.className === 'slides-show-slide') window.__drawn += 1
            return draw.apply(this, args)
          }
        }
      })
      await clickBeside(e)
      await start(e, 'Shift+F5')
      const drawn = () => e.frame().evaluate(() => window.__drawn)
      const before = await drawn()
      assert(await e.until(async () => (await drawn()) > before + 3), 'the last slide goes on turning')
      assert.equal(await e.kit.locator('.slides-show-clip').count(), 1, 'with its sound')
      await press(e, 'ArrowRight', 400)
      assert.equal(await shown(e), 'end', 'a step on is the end screen')
      assert.equal(await e.kit.locator('.slides-show-clip').count(), 0, 'its sound is over, though it plays across slides')
      const still = await drawn()
      await e.wait(500)
      assert.equal(await drawn(), still, 'and nothing is drawn')
      await press(e, 'ArrowLeft', 400)
      assert.equal(await shown(e), 5, 'back is the last slide again')
      await press(e, 'Escape', 600)
    } finally {
      if (await showing(e)) await press(e, 'Escape', 600)
      await e.goto(5)
      await e.setUp([{ command: 'drawing.delete', params: { ids: [red.id] } }, { command: 'edit.select', params: { ids: [clip] } }, { command: 'edit.delete', params: {} }])
    }
  }],
]

await segments('slideshow', list, (which) => open({ which }))
