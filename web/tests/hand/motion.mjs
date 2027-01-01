// Transitions and animations by hand: a transition or an effect chosen plays on the canvas over the
// slide and gives it back; the option, sound and trigger menus say what is set by name and change
// it; the animation pane lists the slide's animations in their order, a drag moves one, its bar sets
// its time, the right button and Delete act on it; the marks on the slide and the star beside it;
// and a show plays the slide's audio as it comes in, on an animation's cue and by a click on it. A
// person's mouse and keys only; what was set is read from the engine.
// node tests/hand/motion.mjs [chromium|webkit] [segment…]
import assert from 'node:assert/strict'
import { open, segments } from './harness.mjs'

const id = (e, name) => e.kit.getByTestId(name)
const tab = async (e, name) => {
  await id(e, `ribbon-tab-${name}`).click()
  await e.wait(150)
}
const press = async (e, key, ms = 250) => {
  await e.page.keyboard.press(key)
  await e.wait(ms)
}
const animations = async (e) => (await e.ask('animation.get')) ?? []
const transition = async (e) => (await e.ask('slide.inspect', { index: (await e.state()).slide, select: false })).transition ?? null
/** The preview shows, then ends by itself and the slide is there again. */
async function previews(e, what) {
  assert(await e.until(() => id(e, 'slides-motion-preview').isVisible(), 40, 50), `${what}: the canvas plays it`)
  assert(await e.until(async () => (await id(e, 'slides-motion-preview').count()) === 0, 100), `${what}: and ends`)
}

/** Three seconds of a quiet tone, as a file. */
function tone() {
  const rate = 8000, samples = rate * 3, wav = Buffer.alloc(44 + samples * 2)
  wav.write('RIFF', 0); wav.writeUInt32LE(36 + samples * 2, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22)
  wav.writeUInt32LE(rate, 24); wav.writeUInt32LE(rate * 2, 28); wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(samples * 2, 40)
  for (let at = 0; at < samples; at += 1) wav.writeInt16LE(Math.round(600 * Math.sin(at / 6)), 44 + at * 2)
  return wav
}

let boxes = null
/** An empty second slide with a box, an oval and a star, nothing animated, nothing selected. */
async function prepare(e) {
  if (await id(e, 'slides-show').isVisible().catch(() => false)) await press(e, 'Escape', 600)
  if (!boxes) {
    await e.setUp([{ command: 'slide.new', params: { at: 2, layout: 'blank' } }])
    await e.goto(1)
    const made = []
    for (const [preset, x] of [['rect', 100], ['ellipse', 400], ['star5', 700]]) made.push((await e.ask('shape.insert', { preset, frame: { x, y: 200, width: 160, height: 120 } })).id)
    boxes = { box: made[0], oval: made[1], star: made[2] }
  }
  await e.goto(1)
  await e.setUp([{ command: 'animation.clear', params: {} }, { command: 'transition.set', params: { kind: 'none' } }, { command: 'transition.sound', params: { sound: null } }])
  await press(e, 'Escape')
  await e.click(480, 480)
  await e.until(async () => (await e.state()).selected === 0)
  return boxes
}
/** Presses the middle of an object: it is the one selected. */
const choose = async (e, x) => {
  await e.click(x + 80, 260)
  assert(await e.until(async () => (await e.state()).selected === 1), 'the object is selected')
}
const row = (e, index) => id(e, `slides-animation-row-${index}`)

/** Each animation's object, effect and start, in order. */
const steps = async (e) => (await animations(e)).map(({ shape, effect, start }) => [shape, effect, start])
const effects = async (e) => (await animations(e)).map(({ effect }) => effect)
/** Gives the slide these animations, each on a click: [object, effect]. */
const animate = (e, given) => e.setUp(given.map(([shape, effect]) => ({ command: 'animation.add', params: { effect, ids: [shape] } })))
async function openPane(e, rows) {
  await tab(e, 'animations')
  if (!(await id(e, 'slides-pane-animation').isVisible())) await id(e, 'slides-animation-pane').click()
  assert(await e.until(() => row(e, rows - 1).isVisible()), `the pane lists the ${rows}`)
}
const closePane = (e) => id(e, 'slides-animation-pane').click()
/** The places of the rows chosen in the pane. */
const rowsChosen = (e) => e.kit.locator('.slides-animation-row').evaluateAll((rows) => rows.flatMap((one, at) => (one.getAttribute('aria-selected') === 'true' ? [at] : [])))

const list = [
  ['transitions', async (e) => {
    await prepare(e)
    await tab(e, 'transitions')
    assert(await id(e, 'slides-transition-preview').isDisabled(), 'nothing to preview without a transition')
    await id(e, 'slides-transition-push').click()
    await previews(e, 'a transition chosen')
    assert.equal((await transition(e)).kind, 'push', 'Push is set')
    await id(e, 'slides-transition-options').click()
    const options = await e.kit.locator('[data-testid^=slides-transition-option-]').allTextContents()
    assert.deepEqual(options.map((text) => text.trim()), ['Up', 'Down', 'Left', 'Right'], 'its options by name')
    assert.equal(await id(e, 'slides-transition-option-up').getAttribute('aria-checked'), 'true', 'the one it has is checked')
    await id(e, 'slides-transition-option-left').click()
    await previews(e, 'an option chosen')
    assert.equal((await transition(e)).option, 'left')

    await id(e, 'slides-transition-sound').click()
    await id(e, 'slides-transition-sound-chime').click()
    assert(await e.until(async () => (await transition(e)).sound != null), 'a sound is set')
    assert(await e.until(async () => (await id(e, 'slides-transition-sound').textContent()).includes('Chime')), 'the menu says which')
    await e.until(async () => (await id(e, 'slides-motion-preview').count()) === 0, 100)

    // On by itself at once is not the same as not by itself.
    await id(e, 'slides-transition-auto').click()
    assert(await e.until(async () => (await transition(e)).advanceAfter === 0), 'checked: on by itself at once')
    await id(e, 'slides-transition-auto').click()
    assert(await e.until(async () => (await transition(e)).advanceAfter == null), 'unchecked: not by itself')
    assert(await id(e, 'slides-transition-on-click').isChecked())

    // Without Auto Preview a choice only sets; Preview still plays it, and a press ends it.
    await id(e, 'slides-transition-auto-preview').click()
    await id(e, 'slides-transition-fade').click()
    assert(await e.until(async () => (await transition(e)).kind === 'fade'))
    await e.wait(300)
    assert.equal(await id(e, 'slides-motion-preview').count(), 0, 'nothing plays by itself')
    await e.setUp([{ command: 'transition.timing', params: { duration: 5000 } }])
    await id(e, 'slides-transition-preview').click()
    assert(await e.until(() => id(e, 'slides-motion-preview').isVisible(), 40, 50), 'Preview plays it')
    await press(e, 'Escape')
    assert.equal(await id(e, 'slides-motion-preview').count(), 0, 'Escape ends it')
    await id(e, 'slides-transition-auto-preview').click()
  }],

  ['effects', async (e) => {
    const { box, star } = await prepare(e)
    await tab(e, 'animations')
    await choose(e, 100)
    assert.equal(await id(e, 'ribbon-tab-animations').getAttribute('aria-selected'), 'true', 'the Animations tab stays as an object is selected')
    await id(e, 'slides-animation-fly').click()
    await previews(e, 'an effect chosen')
    assert.deepEqual((await animations(e)).map(({ shape, effect, option }) => [shape, effect, option]), [[box, 'fly', 'bottom']])
    await id(e, 'slides-animation-options').click()
    assert.equal((await id(e, 'slides-animation-option-topLeft').textContent()).trim(), 'From Top Left', 'an option by its name')
    await id(e, 'slides-animation-option-left').click()
    assert(await e.until(async () => (await animations(e))[0].option === 'left'))
    await e.until(async () => (await id(e, 'slides-motion-preview').count()) === 0, 100)

    // Another effect is added after it, and the timing is the new one's alone.
    await id(e, 'slides-animations-add').click()
    await id(e, 'slides-animation-add-spin').click()
    await previews(e, 'an added effect')
    await id(e, 'slides-animation-start').selectOption('afterPrevious')
    assert(await e.until(async () => (await animations(e))[1]?.start === 'afterPrevious'))
    assert.deepEqual((await animations(e)).map(({ effect, start }) => [effect, start]), [['fly', 'onClick'], ['spin', 'afterPrevious']])
    await id(e, 'slides-animation-trigger').click()
    await id(e, `slides-animation-trigger-${star}`).click()
    assert(await e.until(async () => (await animations(e))[1].trigger === star), 'a click on the star starts it')

    // The marks on the slide: the click it plays on, or a flash; a press chooses it.
    assert.equal((await id(e, 'slides-animation-mark-0').textContent()).trim(), '1')
    assert.equal(await id(e, 'slides-animation-mark-1').locator('svg').count(), 1, 'a triggered one has a flash')
    await e.click(480, 480)
    await id(e, 'slides-animation-mark-0').click()
    assert(await e.until(async () => (await e.state()).selected === 1), 'its object is selected')
    await id(e, 'slides-animation-remove').click()
    assert(await e.until(async () => (await animations(e)).length === 1), 'only the chosen one is removed')
    assert.equal((await animations(e))[0].effect, 'spin')
    assert(await e.kit.getByTestId('slides-slide-star-1').isVisible(), 'a star beside the slide says it moves')
    await id(e, 'slides-slide-star-1').click()
    await previews(e, 'the star')
  }],

  ['pane', async (e) => {
    const { box, oval, star } = await prepare(e)
    await e.setUp([
      { command: 'animation.add', params: { effect: 'fade', ids: [box] } },
      { command: 'animation.add', params: { effect: 'spin', ids: [oval], start: 'withPrevious', delay: 500, duration: 1000 } },
      { command: 'animation.add', params: { effect: 'flyOut', ids: [star] } },
    ])
    const order = async () => (await animations(e)).map((animation) => animation.shape)
    await tab(e, 'animations')
    await id(e, 'slides-animation-pane').click()
    assert(await e.until(() => row(e, 2).isVisible()), 'the pane lists the three')
    assert.deepEqual(await e.kit.locator('.slides-animation-step').allTextContents(), ['1', '', '2'], 'the click each plays on')

    // A drag of a row moves it; the engine has the new order.
    const middle = async (locator) => {
      const at = await locator.boundingBox()
      return { x: at.x + 90, y: at.y + at.height / 2, box: at }
    }
    const from = await middle(row(e, 2)), to = await middle(row(e, 0))
    await e.page.mouse.move(from.x, from.y)
    await e.page.mouse.down()
    await e.page.mouse.move(from.x, from.y - 20, { steps: 3 })
    await e.page.mouse.move(to.x, to.box.y + 3, { steps: 4 })
    await e.page.mouse.up()
    assert(await e.until(async () => (await order()).join() === [star, box, oval].join()), 'the dragged one plays first')
    assert(await e.until(async () => (await row(e, 0).getAttribute('aria-selected')) === 'true'), 'and stays chosen')

    // The bar: its middle sets the delay, its end the duration.
    const drag = async (name, by) => {
      const at = await id(e, name).boundingBox()
      const x = at.x + at.width / 2, y = at.y + at.height / 2
      await e.page.mouse.move(x, y)
      await e.page.mouse.down()
      await e.page.mouse.move(x + by / 2, y, { steps: 2 })
      await e.page.mouse.move(x + by, y, { steps: 2 })
      await e.page.mouse.up()
      await e.wait(250)
    }
    await drag('slides-animation-bar-2', 20)
    const [, , moved] = await animations(e)
    assert(moved.delay > 500 && moved.delay % 100 === 0 && moved.duration === 1000, `the bar dragged sets the delay (${moved.delay})`)
    await drag('slides-animation-bar-end-2', -15)
    const [, , shorter] = await animations(e)
    assert(shorter.duration < 1000 && shorter.duration >= 100 && shorter.delay === moved.delay, `its end the duration (${shorter.duration})`)

    // The right button's menu, the settings below, and the keys.
    await row(e, 1).click({ button: 'right' })
    await id(e, 'slides-animation-menu-afterPrevious').click()
    assert(await e.until(async () => (await animations(e))[1].start === 'afterPrevious'), 'the menu sets how it starts')
    await row(e, 2).click()
    await id(e, 'slides-animation-set-after').selectOption('hideOnNextClick')
    assert(await e.until(async () => (await animations(e))[2].after === 'hideOnNextClick'), 'what comes after it')
    await id(e, 'slides-animation-set-repeat').selectOption('untilNextClick')
    assert(await e.until(async () => (await animations(e))[2].repeat === 'untilNextClick'), 'how often it plays')
    await id(e, 'slides-animation-set-auto-reverse').click()
    assert(await e.until(async () => (await animations(e))[2].autoReverse === true), 'that it turns back')
    await id(e, 'slides-animation-set-sound').click()
    await id(e, 'slides-animation-set-sound-whoosh').click()
    assert(await e.until(async () => (await animations(e))[2].sound != null), 'its sound')
    await row(e, 0).click()
    await e.wait(250)
    await press(e, 'ArrowDown')
    assert(await e.until(async () => (await row(e, 1).getAttribute('aria-selected')) === 'true'), 'Down goes to the next')
    await press(e, 'Delete')
    assert(await e.until(async () => (await order()).join() === [star, oval].join()), 'Delete takes the animation, not the object')
    const shapes = (await e.ask('slide.inspect', { index: 1, select: false })).shapes.map((shape) => shape.id)
    assert([box, oval, star].every((shape) => shapes.includes(shape)), 'the objects are all there')
    await id(e, 'slides-animation-play').click()
    await previews(e, 'Play From')
    await id(e, 'slides-animation-pane').click()
    assert.equal(await id(e, 'slides-pane-animation').count(), 0, 'the button closes the pane')
  }],

  // One of an object's animations is that one: another effect, a time or Delete leaves the others.
  ['pane-choice', async (e) => {
    const { box, star } = await prepare(e)
    await animate(e, [[box, 'fade'], [box, 'spin'], [star, 'flyOut'], [box, 'pulse']])
    const before = await steps(e)
    await openPane(e, 4)
    await row(e, 1).click()
    assert(await e.until(async () => (await rowsChosen(e)).join() === '1'), 'the one pressed is chosen, not all of its object\'s')
    await id(e, 'slides-animations-all').click()
    await id(e, 'slides-animation-all-wipe').click()
    await previews(e, 'another effect')
    assert.deepEqual(await effects(e), ['fade', 'wipe', 'flyOut', 'pulse'], 'only the chosen one has the new effect')
    assert.deepEqual(await rowsChosen(e), [1], 'and is still chosen')
    await press(e, 'ControlOrMeta+z', 400)
    assert.deepEqual(await steps(e), before, 'one undo gives the old one back')

    // Two of the object's three: each change of both is one step to undo.
    await row(e, 0).click()
    await row(e, 3).click({ modifiers: ['ControlOrMeta'] })
    assert(await e.until(async () => (await rowsChosen(e)).join() === '0,3'), 'two are chosen')
    await id(e, 'slides-animation-start').selectOption('afterPrevious')
    assert(await e.until(async () => (await steps(e)).filter(([, , start]) => start === 'afterPrevious').length === 2), 'both start after the one before')
    await e.click(480, 480)
    await press(e, 'ControlOrMeta+z', 400)
    assert.deepEqual(await steps(e), before, 'one undo for both')
    await row(e, 0).click()
    await row(e, 3).click({ modifiers: ['ControlOrMeta'] })
    assert(await e.until(async () => (await rowsChosen(e)).join() === '0,3'), 'the two are chosen again')
    await press(e, 'Delete', 400)
    assert.deepEqual(await effects(e), ['spin', 'flyOut'], 'both are gone, the third is not')
    await press(e, 'ControlOrMeta+z', 400)
    assert.deepEqual(await steps(e), before, 'one undo for both, again')
    await closePane(e)
  }],

  // The animation dragged is the one chosen, where it goes and when an undo takes it back.
  ['pane-drag-undo', async (e) => {
    const { box, oval } = await prepare(e)
    await animate(e, [[box, 'fade'], [box, 'spin'], [oval, 'wipe']])
    const before = await steps(e)
    await openPane(e, 3)
    // Not chosen first: the press chooses it, and the drag leaves it alone chosen.
    const [from, to] = [await row(e, 0).boundingBox(), await row(e, 2).boundingBox()]
    await e.page.mouse.move(from.x + 90, from.y + from.height / 2)
    await e.page.mouse.down()
    await e.page.mouse.move(from.x + 90, from.y + from.height, { steps: 3 })
    await e.page.mouse.move(from.x + 90, to.y + to.height - 3, { steps: 4 })
    await e.page.mouse.up()
    assert(await e.until(async () => (await effects(e)).join() === 'spin,wipe,fade'), 'it goes to the end')
    await e.wait(300)
    assert.deepEqual(await rowsChosen(e), [2], 'it is chosen, its object\'s other one is not')
    await press(e, 'ControlOrMeta+z', 400)
    assert.deepEqual(await steps(e), before, 'undo takes it back')
    assert.deepEqual(await rowsChosen(e), [0], 'it is chosen where it is again')
    await press(e, 'Delete', 400)
    assert.deepEqual(await effects(e), ['spin', 'wipe'], 'Delete takes that one')
    await closePane(e)
  }],

  // The list keeps the keyboard when its last animation goes.
  ['delete-twice', async (e) => {
    const { box } = await prepare(e)
    await animate(e, [[box, 'fade']])
    await openPane(e, 1)
    await row(e, 0).click()
    await e.wait(250)
    await press(e, 'Delete', 400)
    assert.deepEqual(await effects(e), [], 'the first Delete takes the animation')
    await press(e, 'Delete', 400)
    const shapes = (await e.ask('slide.inspect', { index: 1, select: false })).shapes.map((shape) => shape.id)
    assert(shapes.includes(box), 'the second does not take the object')
    await closePane(e)
  }],

  // A sound longer than the pictures of a preview plays on after them, until a press or a key.
  ['preview-sound', async (e) => {
    const { box } = await prepare(e)
    await animate(e, [[box, 'fade']])
    await e.setUp([
      { command: 'animation.timing', params: { index: 0, duration: 200 } },
      { command: 'animation.sound', params: { index: 0, name: 'tone.wav', data: tone().toString('base64') } },
    ])
    await e.frame().evaluate(() => {
      window.__players = new Set()
      const { play } = HTMLMediaElement.prototype
      HTMLMediaElement.prototype.play = function (...args) {
        if (!this.isConnected && this.src) window.__players.add(this)
        return play.apply(this, args)
      }
      window.__unwatch = () => { HTMLMediaElement.prototype.play = play }
    })
    const heard = () => e.frame().evaluate(() => [...window.__players].filter((player) => !player.paused && !player.ended).length)
    await openPane(e, 1)
    await id(e, 'slides-animation-play').click()
    const plays = await e.until(async () => (await heard()) === 1, 20, 50)
    assert(plays || e.which === 'webkit', 'the sound plays with the preview')
    assert(await e.until(async () => (await id(e, 'slides-motion-preview').count()) === 0, 40, 50), 'which ends by itself')
    if (plays) {
      await e.wait(300)
      assert.equal(await heard(), 1, 'the sound goes on to its end')
      await press(e, 'Escape')
      assert.equal(await heard(), 0, 'or to a key')
    }
    await e.frame().evaluate(() => window.__unwatch())
    await closePane(e)
  }],

  // Play From leaves out what comes before the one chosen, and draws the slide as it goes.
  ['play-from', async (e) => {
    const { box, oval } = await prepare(e)
    await animate(e, [[box, 'fade'], [oval, 'spin']])
    await e.setUp([{ command: 'animation.timing', params: { index: 0, duration: 6000 } }, { command: 'animation.timing', params: { index: 1, duration: 600 } }])
    await openPane(e, 2)
    await row(e, 1).click()
    await e.until(async () => (await rowsChosen(e)).join() === '1')
    const began = Date.now()
    await id(e, 'slides-animation-play').click()
    // The oval's middle, in the slide's 960 by 540 points.
    const drawn = () => e.frame().evaluate(() => {
      const canvas = document.querySelector('.slides-motion-preview')
      if (!canvas?.width) return null
      const at = canvas.width / 960
      const [r, g, b, a] = canvas.getContext('2d').getImageData(Math.round(480 * at), Math.round(260 * at), 1, 1).data
      return a === 255 && Math.min(r, g, b) < 235
    })
    assert(await e.until(async () => (await drawn()) === true, 40, 50), 'the slide is drawn with its object')
    assert(await e.until(async () => (await id(e, 'slides-motion-preview').count()) === 0, 60, 50), 'and ends')
    assert(Date.now() - began < 5000, 'without the six seconds of the one before')
    await closePane(e)
  }],

  // Where the slides are an overview or a page of notes, Preview shows the slide and plays it there.
  ['preview-from-overview', async (e) => {
    const { box } = await prepare(e)
    await animate(e, [[box, 'fade']])
    const view = async (mode) => {
      await tab(e, 'view')
      await id(e, `slides-view-${mode}`).click()
    }
    const sorter = () => id(e, 'slides-sorter').isVisible()
    try {
      for (const mode of ['sorter', 'notesPage']) {
        await view(mode)
        assert(await e.until(async () => (await e.kit.locator('.kui-canvas-surface').count()) === 0), `${mode}: no canvas`)
        await tab(e, 'animations')
        await id(e, 'slides-animation-preview').click()
        await previews(e, `Preview from ${mode}`)
      }
      // One chosen for the slides of the overview does not leave it.
      await view('sorter')
      assert(await e.until(sorter))
      await tab(e, 'transitions')
      await id(e, 'slides-transition-push').click()
      assert(await e.until(async () => (await transition(e))?.kind === 'push'))
      await e.wait(400)
      assert(await sorter(), 'the overview stays')
      await id(e, 'slides-transition-preview').click()
      await previews(e, 'Preview of a transition')
      assert(!(await sorter()), 'on the slide')
    } finally {
      await view('normal')
    }
  }],

  ['show-media', async (e) => {
    const { box } = await prepare(e)
    // One plays as the slide comes in, one on the second click.
    const wav = tone()
    const clip = async (x) => (await e.ask('audio.insert', { name: 'tone.wav', data: wav.toString('base64'), frame: { x, y: 400, width: 60, height: 60 } })).id
    const first = await clip(100), second = await clip(400)
    try {
      await e.setUp([
        { command: 'media.options', params: { ids: [first], autoplay: true } },
        { command: 'media.options', params: { ids: [second], autoplay: false } },
        { command: 'animation.add', params: { effect: 'fade', ids: [box] } },
        { command: 'animation.sound', params: { index: 0, sound: 'click' } },
        { command: 'animation.add', params: { effect: 'play', category: 'media', ids: [second] } },
        { command: 'animation.add', params: { effect: 'stop', category: 'media', ids: [second] } },
      ])
      await e.frame().evaluate(() => {
        window.__sounds = 0
        const { play } = HTMLMediaElement.prototype
        HTMLMediaElement.prototype.play = function (...args) {
          if (!this.isConnected && this.src) window.__sounds += 1
          return play.apply(this, args)
        }
      })
      await e.click(480, 480)
      await press(e, 'Shift+F5', 700)
      const state = (clip) => id(e, `slides-show-clip-${clip}`).getAttribute('data-state')
      // WebKit lets a sound start only during a press or a key: there it starts with the next one.
      const atOnce = await e.until(async () => (await state(first)) === 'playing', 20)
      assert(atOnce || e.which === 'webkit', 'the first plays as the slide comes in')
      assert.equal(await state(second), 'ready', 'the second waits')
      await press(e, 'ArrowRight')
      assert(await e.until(() => e.frame().evaluate(() => window.__sounds === 1)), 'an animation\'s sound plays with it')
      assert(await e.until(async () => (await state(first)) === 'playing'), 'the first goes on')
      // The step under way is over: the next press goes on, it does not only end this one.
      assert(await e.until(async () => (await id(e, 'slides-show').getAttribute('data-playing')) === null))
      await press(e, 'ArrowRight')
      assert(await e.until(async () => (await state(second)) === 'playing'), 'a click\'s step plays the second')
      const at = await id(e, `slides-show-clip-${second}`).boundingBox()
      await e.page.mouse.click(at.x + at.width / 2, at.y + at.height / 2)
      assert(await e.until(async () => (await state(second)) === 'paused'), 'a click on it pauses it')
      assert.equal(await id(e, 'slides-show').getAttribute('data-step'), '2', 'and does not go on')
      await press(e, 'ArrowRight')
      assert(await e.until(async () => (await state(second)) === 'ready'), 'the next step stops it')
      await press(e, 'ArrowRight', 500)
      assert.equal(await id(e, `slides-show-clip-${first}`).count(), 0, 'the slide left, its clips are gone')
      await press(e, 'Escape', 600)
      assert.equal(await id(e, 'slides-show-media').count(), 0, 'nothing plays after the show')
    } finally {
      if (await id(e, 'slides-show').isVisible().catch(() => false)) await press(e, 'Escape', 600)
      await e.goto(1)
      await e.setUp([{ command: 'edit.select', params: { ids: [first, second] } }, { command: 'edit.delete', params: {} }])
    }
  }],
]

await segments('motion', list, (which) => open({ which }))
