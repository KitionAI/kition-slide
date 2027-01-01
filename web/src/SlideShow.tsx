import { useCallback, useEffect, useRef, useState } from 'react'
import { IconButton, type KitEngine } from '@kition/base/editor'
import { ChevronLeftIcon, ChevronRightIcon, XIcon } from '@kition/tessera/icons/react'
import type { SlideShowOptions } from './useSlideView'
import { useSlides } from './slides'
import { readShowPlan, type ShowPlan } from './showPlan'
import { mainSteps, SlidePlayer, type Played } from './slidePlayer'
import { MotionSounds } from './motionSounds'
import { ShowMedia } from './showMedia'
import { CanvasMenu } from './ContextMenu'
import type { MenuEntry, MenuModel } from './contextMenus'
import { wheelNotches } from './zoom'
import { PAGE_DELAY_MS, PAGE_THRESHOLD, SWIPE_DISTANCE, SWIPE_END_MS } from './useSlideWheel'

/** How long the pointer rests before it and the control bar hide. */
export const CONTROLS_HIDE_MS = 2500
/** How long a typed slide number waits for its Enter. */
const TYPED_CLEAR_MS = 3000

type Screen = 'black' | 'white' | null

/**
 * The slide show: one slide at a time, full
 * screen, rendered at the screen's resolution. A click, Space, Right, Down, Return, Page Down and N
 * go on; Left, Up, Backspace, Page Up and P go back; Home and End go to the first and the last
 * slide; a typed number and Return go to that slide; B and W black or white the screen until a key
 * or a click; the wheel turns pages as in the editor. After the last slide a black end screen says
 * so, and one more step ends the show; Esc ends it at once. The right button opens a menu (Next,
 * Previous, First and Last Slide, Go to Slide, Screen, End Show). The pointer and a control bar at
 * the bottom left (Previous, Next, End Show) show while the pointer moves and hide after it rested
 * 2.5 s (not while it is on the bar). `onEnd` gets the slide shown last, where the editor goes.
 *
 * It goes through the slides Set Up Show picks (a custom show, a range) without the hidden ones, and
 * from the last to the first again where it loops. A slide comes in with its transition, from black
 * where the show starts, and going back plays the transition of the slide left backwards; a step on
 * while one plays ends it. Then the slide's animations play as the engine's `slidePlayback` steps
 * them (`SlidePlayer`): first what starts before any click; each step on plays the next click's step,
 * and a step on while one plays ends it at once; back takes the last played step away; a slide gone
 * back to shows fully built. A click on a shape that triggers animations plays its next step. A slide
 * with a time of its own goes on by itself as a film of it does: its clicks' steps play one after
 * another, and the next slide comes once its time has passed and they are over; one that does not go
 * on by a click waits for a key, the bar or its time. The sounds of transitions
 * and animations play with them, and the slide's audio and video as `ShowMedia` plays them: a click
 * on one of these plays or pauses it.
 */
export function SlideShow({ doc, from, slides, onEnd, hint, options }: { doc: KitEngine; from: number | null; slides: number; onEnd: (last: number) => void; hint: string; options: SlideShowOptions }) {
  const { query, run, t, facts, assets } = useSlides()
  /** The slide shown, from 0; `slides` is the end screen. */
  const [index, setIndex] = useState(from ?? 0)
  const [screen, setScreen] = useState<Screen>(null)
  const [typed, setTyped] = useState('')
  const [controls, setControls] = useState(false)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const stage = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const nextCanvas = useRef<HTMLCanvasElement>(null)
  const [notes, setNotes] = useState('')
  const entered = useRef(performance.now())
  /** Plays the shown slide on the canvas. */
  const player = useRef<SlidePlayer | null>(null)
  /** Plays the shown slide's audio and video over it. */
  const media = useRef<ShowMedia | null>(null)
  const [plan, setPlan] = useState<ShowPlan | null>(null)
  /** Where the shown slide is in the plan's slides, or -1 off them (a slide gone to by its number). */
  const place = useRef(-1)
  /** How the next slide comes in: from the one shown before it, and whether that is a step back. */
  const arrive = useRef<{ from?: Played | null; back?: boolean }>({ from: null })
  const [steps, setSteps] = useState({ done: 0, playing: false, arriving: false, settled: 0 })

  // What the listeners read: the latest values, so they are added once.
  const latest = useRef({ index, screen, typed, slides, onEnd, menu, plan })
  latest.current = { index, screen, typed, slides, onEnd, menu, plan }
  const menuOpen = useRef(false)
  /** When the menu last closed or an Escape took back a typed number (an Escape then does not end the show). */
  const layerEscape = useRef(-Infinity)
  const closeMenu = useCallback(() => {
    // Leaving full screen closes the menu too (the window resizes) before the browser says so.
    if (menuOpen.current) layerEscape.current = performance.now()
    menuOpen.current = false
    setMenu(null)
  }, [])
  const ended = useRef(false)
  /** Ends the show once, on the last slide shown (the last slide after the end screen). */
  const end = useCallback(() => {
    if (ended.current) return
    ended.current = true
    const { index: at, slides: count, onEnd: done } = latest.current
    done(Math.max(0, Math.min(at, count - 1)))
  }, [])
  /** Shows slide `to` (`slides`: the end screen), which comes in from the one shown now. */
  const turnTo = useCallback((to: number, { back = false, at = latest.current.plan?.slides.indexOf(to) ?? -1 } = {}) => {
    const { index: now, slides: count } = latest.current
    const shown = player.current?.shown
    entered.current = performance.now()
    place.current = at
    // From the end screen a slide comes back as it was, without its transition.
    arrive.current = now >= count ? { back } : { from: shown && shown.slide === now ? shown : null, back }
    // The same slide again (a show of one slide that loops) starts anew.
    if (to === now) player.current?.open(to, { from: arrive.current.from, still: latest.current.plan?.withoutAnimation })
    setIndex(to)
  }, [])
  /** The slide after (`by` 1) or before (-1) the shown one in the show, with its place; undefined past either end. */
  const beside = useCallback((by: 1 | -1): { to: number; at: number } | undefined => {
    const { index: now, plan: show, slides: count } = latest.current
    const order = show?.slides ?? []
    if (now >= count) return by < 0 && order.length ? { to: order[order.length - 1], at: order.length - 1 } : undefined
    if (order[place.current] === now) {
      const at = place.current + by
      return order[at] === undefined ? undefined : { to: order[at], at }
    }
    // Off the show's slides: the next one by number.
    const at = by > 0 ? order.findIndex((slide) => slide > now) : order.reduce((last, slide, place) => (slide < now ? place : last), -1)
    return at < 0 ? undefined : { to: order[at], at }
  }, [])
  const go = useCallback((to: number) => {
    setScreen(null)
    turnTo(Math.max(0, Math.min(to, latest.current.slides - 1)))
  }, [turnTo])
  /** The show's first or last slide. */
  const goToEnd = useCallback((last: boolean) => {
    const order = latest.current.plan?.slides ?? []
    const at = last ? order.length - 1 : 0
    setScreen(null)
    turnTo(order[at] ?? (last ? latest.current.slides - 1 : 0), { at })
  }, [turnTo])
  /** The slide is done with: the next one, the first again in a show that loops, or the end screen. */
  const leave = useCallback(() => {
    const { index: at, slides: count, plan: show } = latest.current
    const id = facts.slides[at]?.id
    if (options.rehearse && id) void run('transition.timing', { ids: [id], advanceAfter: Math.round(performance.now() - entered.current) })
    const next = beside(1) ?? (show?.loop && show.slides.length ? { to: show.slides[0], at: 0 } : { to: count, at: -1 })
    turnTo(next.to, { at: next.at })
  }, [beside, facts.slides, options.rehearse, run, turnTo])
  const advance = useCallback((by: 'click' | 'key' = 'key') => {
    const { index: at, slides: count, screen: blank, plan: show } = latest.current
    if (blank) return setScreen(null)
    if (at >= count) return end()
    const playing = player.current
    if (playing && playing.shown.slide === at) {
      if (playing.finish()) return
      const next = playing.next()
      if (next !== undefined) return playing.play(next)
      const transition = playing.playback?.transition
      const timed = show?.useTimings && transition?.advanceAfter != null
      if (by === 'click' && (transition?.advanceOnClick === false || (show?.kind === 'kiosk' && timed))) return playing.endRepeats()
    }
    leave()
  }, [end, leave])
  const back = useCallback(() => {
    const { index: at, screen: blank, slides: count } = latest.current
    if (blank) return setScreen(null)
    const playing = player.current
    if (playing && playing.shown.slide === at && at < count && !playing.arriving && playing.undo()) return
    const previous = beside(-1)
    if (previous) turnTo(previous.to, { at: previous.at, back: true })
  }, [beside, turnTo])
  const blank = useCallback((which: Exclude<Screen, null>) => setScreen((now) => (now === which ? null : which)), [])

  useEffect(() => {
    if (options.reading) return
    void stage.current?.requestFullscreen?.().catch(() => undefined)
    // The browser leaves full screen on Escape whatever the page does. An Escape that closed the
    // menu or took back a typed number does not end the show: it goes on in the window.
    const onFullscreen = () => {
      if (document.fullscreenElement) return
      if (menuOpen.current) return closeMenu()
      if (latest.current.typed) return setTyped('')
      if (performance.now() - layerEscape.current < 1000) return
      end()
    }
    document.addEventListener('fullscreenchange', onFullscreen)
    return () => {
      document.removeEventListener('fullscreenchange', onFullscreen)
      if (document.fullscreenElement) void document.exitFullscreen().catch(() => undefined)
    }
  }, [closeMenu, end, options.reading])

  useEffect(() => {
    if (!options.presenter) return
    let stale = false
    if (index >= slides) {
      setNotes('')
      return
    }
    void query<{ notes?: string }>('slide.inspect', { index, select: false }).then((slide) => { if (!stale) setNotes(slide?.notes ?? '') })
    const next = beside(1)
    if (next) void doc.invoke<Uint8Array>('renderSlide', next.to, 480).then((rgba) => {
      if (!stale && nextCanvas.current) {
        nextCanvas.current.width = 480; nextCanvas.current.height = rgba.length / 4 / 480
        nextCanvas.current.getContext('2d')?.putImageData(new ImageData(new Uint8ClampedArray(rgba), 480, rgba.length / 4 / 480), 0, 0)
      }
    })
    return () => { stale = true }
  }, [beside, doc, index, options.presenter, plan, query, slides])

  // The audio and video of the slides ahead, which the engine is handed as slides are shown.
  useEffect(() => void assets?.arrive().catch(() => 0), [assets])

  // What the show goes through; it starts on the first of these, or on the slide asked for, in the show or not.
  useEffect(() => {
    let stale = false
    void readShowPlan(doc, slides).then((show) => {
      if (stale) return
      if (!latest.current.plan) {
        const first = from ?? show.slides[0] ?? 0
        place.current = show.slides.indexOf(first)
        setIndex(first)
      }
      setPlan(show)
    })
    return () => {
      stale = true
    }
  }, [doc, from, slides])

  // What the show plays besides the slides' pictures, once it is known how it goes.
  const controlled = plan?.showMediaControls
  const narrated = plan?.withoutNarration === false
  useEffect(() => {
    if (controlled === undefined || !stage.current || !canvas.current) return
    const clips = new ShowMedia(doc, stage.current, canvas.current, { controls: controlled, narration: narrated, label: t('motion.playClip') })
    media.current = clips
    return () => {
      clips.close()
      media.current = null
    }
  }, [controlled, doc, narrated, t])
  useEffect(() => {
    const sounds = new MotionSounds(doc)
    const full = Math.round(Math.min(window.screen.width, 3840) * Math.min(window.devicePixelRatio || 1, 2))
    const playing = new SlidePlayer(doc, () => canvas.current, full, () => {
      const { done } = playing.shown
      setSteps({
        done: mainSteps(playing.playback).filter((step) => step > 0 && done.includes(step)).length,
        playing: playing.playing != null,
        arriving: playing.arriving,
        settled: playing.moving ? 0 : playing.since,
      })
    }, {
      opening: () => {
        media.current?.leave()
        sounds.leave()
      },
      entered: (slide, playback) => media.current?.enter(slide, playback),
      sound: (id) => sounds.play(id),
      cue: (cue) => (cue.sound !== undefined ? sounds.play(cue.sound) : media.current?.cue(cue)),
    })
    player.current = playing
    return () => {
      playing.close()
      sounds.close()
      player.current = null
    }
  }, [doc])
  const ready = plan != null
  useEffect(() => {
    if (!ready || index >= slides) return
    const { from: left, back: backwards } = arrive.current
    // Opened again on the same slide (someone else added one), it does not come in again.
    arrive.current = { back: backwards }
    void player.current?.open(index, { from: left, back: backwards, built: backwards, still: latest.current.plan?.withoutAnimation })
  }, [doc, index, ready, slides])

  // A slide with a time of its own goes on by itself: its clicks' steps one after another, then the
  // next slide. A step taken back waits for the slide's time again.
  useEffect(() => {
    const playing = player.current
    const { stay = null, transition } = playing?.playback ?? {}
    if (!playing || !steps.settled || screen || menu || options.rehearse || index >= slides || playing.shown.slide !== index) return
    if (stay === null || !latest.current.plan?.useTimings) return
    const next = playing.next()
    const wait = next === undefined ? stay : playing.held ? (transition?.advanceAfter ?? 0) : 0
    const timer = window.setTimeout(() => {
      if (next !== undefined) playing.play(next)
      else leave()
    }, Math.max(0, playing.since + wait - performance.now()))
    return () => window.clearTimeout(timer)
  }, [index, leave, menu, options.rehearse, screen, slides, steps])

  // A slide deleted by someone else while the show runs: the show stays inside the deck.
  useEffect(() => {
    if (index > slides) setIndex(slides)
  }, [index, slides])

  // A typed slide number waits 3 s for its Return.
  useEffect(() => {
    if (!typed) return
    const timer = window.setTimeout(() => setTyped(''), TYPED_CLEAR_MS)
    return () => window.clearTimeout(timer)
  }, [typed])

  // The keys are the show's while it runs: none reaches the editor behind it. An open menu has them.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.isComposing) return
      if (menuOpen.current) {
        if (event.key === 'Escape') layerEscape.current = performance.now()
        return
      }
      event.stopPropagation()
      if (event.metaKey || event.ctrlKey || event.altKey) return
      const { typed: number, slides: count } = latest.current
      const key = event.key
      if (/^[0-9]$/.test(key)) setTyped((value) => (value + key).slice(-4))
      else if (key === 'Enter' && number) {
        const to = Number(number)
        if (to >= 1 && to <= count) go(to - 1)
        setTyped('')
      } else if (key === 'Backspace' && number) setTyped(number.slice(0, -1))
      else if (key === 'Escape' && number) {
        layerEscape.current = performance.now()
        setTyped('')
      }
      else if (key === 'Escape') end()
      else if (['ArrowRight', 'ArrowDown', 'PageDown', ' ', 'Enter', 'n', 'N'].includes(key)) advance()
      else if (['ArrowLeft', 'ArrowUp', 'PageUp', 'Backspace', 'p', 'P'].includes(key)) back()
      else if (key === 'Home') goToEnd(false)
      else if (key === 'End') goToEnd(true)
      else if (key === 'b' || key === 'B' || key === '.') blank('black')
      else if (key === 'w' || key === 'W' || key === ',') blank('white')
      else if (key !== 'Tab') return
      event.preventDefault()
      if (key !== 'Enter' && key !== 'Backspace' && !/^[0-9]$/.test(key)) setTyped('')
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [advance, back, blank, end, go, goToEnd])

  // The wheel turns pages as in the editor (`useSlideWheel`): a mouse notch past 18 px, once per
  // 350 ms; a trackpad swipe once, after 60 px. It stops at the end screen: leaving takes a click or a key.
  useEffect(() => {
    const element = stage.current
    if (!element) return
    let lastPage = -Infinity
    let swipe = { distance: 0, turned: false, last: -Infinity }
    const turn = (forward: boolean) => {
      if (forward && latest.current.index >= latest.current.slides && !latest.current.screen) return
      if (forward) advance()
      else back()
    }
    const wheel = (event: WheelEvent) => {
      if (menuOpen.current || event.ctrlKey || event.metaKey) return
      event.preventDefault()
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? element.clientHeight : 1
      const dx = event.deltaX * unit
      const dy = event.deltaY * unit
      const now = performance.now()
      if (wheelNotches(event) === 0) {
        if (now - swipe.last > SWIPE_END_MS) swipe = { distance: 0, turned: false, last: now }
        swipe.last = now
        if (Math.abs(dy) < Math.abs(dx) || swipe.turned) return
        swipe.distance += dy
        if (Math.abs(swipe.distance) < SWIPE_DISTANCE) return
        swipe.turned = true
        lastPage = now
        turn(swipe.distance > 0)
      } else if (Math.abs(dy) > PAGE_THRESHOLD && Math.abs(dy) >= Math.abs(dx) && now - lastPage >= PAGE_DELAY_MS) {
        lastPage = now
        turn(dy > 0)
      }
    }
    element.addEventListener('wheel', wheel, { passive: false })
    return () => element.removeEventListener('wheel', wheel)
  }, [advance, back])

  // The pointer and the control bar show while the pointer moves (not in Reading View, where they
  // always show) and hide after it rested 2.5 s, unless it rests on the bar.
  const always = options.reading
  const hideTimer = useRef(0)
  const onBar = useRef(false)
  const lastPoint = useRef<{ x: number; y: number } | null>(null)
  const restartHide = useCallback(() => {
    window.clearTimeout(hideTimer.current)
    hideTimer.current = window.setTimeout(() => {
      if (!onBar.current) setControls(false)
    }, CONTROLS_HIDE_MS)
  }, [])
  useEffect(() => () => window.clearTimeout(hideTimer.current), [])
  const onPointerMove = (event: React.PointerEvent) => {
    const last = lastPoint.current
    lastPoint.current = { x: event.clientX, y: event.clientY }
    // A browser sends a move that is none as the show opens under a still pointer.
    const moved = event.movementX !== 0 || event.movementY !== 0 || (last != null && (last.x !== event.clientX || last.y !== event.clientY))
    if (!moved) return
    setControls(true)
    restartHide()
  }

  // A press that closes the menu does not also go on.
  const swallowClick = useRef(false)
  useEffect(() => {
    const down = () => {
      swallowClick.current = menuOpen.current
    }
    window.addEventListener('pointerdown', down, true)
    return () => window.removeEventListener('pointerdown', down, true)
  }, [])
  const openMenu = (event: React.MouseEvent) => {
    event.preventDefault()
    menuOpen.current = true
    setMenu({ x: event.clientX, y: event.clientY })
  }
  /** The step a click at the page point plays, when it is on a shape that triggers one. */
  const triggered = (x: number, y: number): number | undefined => {
    const box = canvas.current?.getBoundingClientRect()
    const info = player.current?.playback
    if (!box || !info?.triggers.length || box.width <= 0 || index >= slides) return undefined
    // The slide is drawn into the canvas box keeping its proportions (object-fit: contain).
    const ratio = (canvas.current?.height || 1) / (canvas.current?.width || 1)
    const width = Math.min(box.width, box.height / ratio)
    const left = box.left + (box.width - width) / 2
    const top = box.top + (box.height - width * ratio) / 2
    const scale = width / (info.size[0] || 1)
    const point = { x: (x - left) / scale, y: (y - top) / scale }
    const hit = [...info.triggers].reverse().find(({ frame: [fx, fy, fw, fh] }) => point.x >= fx && point.x <= fx + fw && point.y >= fy && point.y <= fy + fh)
    if (!hit) return undefined
    const own = info.steps.flatMap((step, at) => (step.trigger === hit.id ? [at] : []))
    return own.find((step) => !player.current?.shown.done.includes(step)) ?? own[0]
  }
  const onClick = (event: React.MouseEvent) => {
    if (event.button !== 0) return
    if (swallowClick.current) {
      swallowClick.current = false
      return
    }
    const step = latest.current.screen || player.current?.moving ? undefined : triggered(event.clientX, event.clientY)
    if (step !== undefined) return player.current?.play(step)
    advance('click')
  }

  // The end screen: what the last slide played is over with it, and what played across slides too.
  useEffect(() => {
    if (index < slides) return
    player.current?.leave()
    media.current?.clear()
  }, [index, slides])

  const atEnd = index >= slides
  // Nothing before the shown slide in the show.
  const first = !atEnd && !plan?.slides.slice(0, place.current >= 0 ? place.current : undefined).some((slide) => place.current >= 0 || slide < index)
  const model: MenuModel = {
    bar: [],
    entries: [
      { kind: 'item', id: 'next', label: t('show.next'), icon: ChevronRightIcon, shortcut: 'N', disabled: atEnd, run: () => advance() },
      { kind: 'item', id: 'previous', label: t('show.previous'), icon: ChevronLeftIcon, shortcut: 'P', disabled: first && !screen, run: back },
      { kind: 'item', id: 'first', label: t('show.first'), shortcut: 'Home', run: () => goToEnd(false) },
      { kind: 'item', id: 'last', label: t('show.last'), shortcut: 'End', run: () => goToEnd(true) },
      { kind: 'separator' },
      {
        kind: 'submenu',
        id: 'goTo',
        label: t('show.goTo'),
        entries: Array.from({ length: slides }, (_, at): MenuEntry => ({
          kind: 'item',
          id: `goTo-${at}`,
          label: t('link.slideItem', { slide: at + 1, title: facts.slides[at]?.title?.trim() || t('link.untitled') }),
          checked: at === index ? true : undefined,
          run: () => go(at),
        })),
      },
      {
        kind: 'submenu',
        id: 'screen',
        label: t('show.screen'),
        entries: [
          { kind: 'item', id: 'black', label: t('show.black'), shortcut: 'B', checked: screen === 'black' ? true : undefined, run: () => blank('black') },
          { kind: 'item', id: 'white', label: t('show.white'), shortcut: 'W', checked: screen === 'white' ? true : undefined, run: () => blank('white') },
        ],
      },
      { kind: 'separator' },
      { kind: 'item', id: 'end', label: t('show.end'), shortcut: 'Esc', run: end },
    ],
  }

  const shown = always || controls
  return (
    <div
      ref={stage}
      className="slides-show"
      data-reading={options.reading}
      data-presenter={options.presenter}
      data-slide={atEnd ? 'end' : index}
      data-step={atEnd ? undefined : steps.done}
      data-playing={steps.playing || undefined}
      data-arriving={steps.arriving || undefined}
      data-screen={screen ?? undefined}
      data-pointer={shown || menu ? 'shown' : 'hidden'}
      onClick={onClick}
      onContextMenu={openMenu}
      onPointerMove={onPointerMove}
      data-testid="slides-show"
      title={hint}
    >
      <canvas ref={canvas} className="slides-show-slide" hidden={atEnd} />
      {atEnd ? <div className="slides-show-ended" data-testid="slides-show-ended">{t('show.ended')}</div> : null}
      {options.presenter ? <aside className="slides-presenter"><h2>{t('nextSlide')}</h2><canvas ref={nextCanvas} hidden={!beside(1)} /><h2>{t('speakerNotes')}</h2><p>{notes || t('noNotes')}</p></aside> : null}
      {screen ? <div className="slides-show-screen" data-testid="slides-show-screen" /> : null}
      {typed ? <div className="slides-show-typed" data-testid="slides-show-typed">{t('show.typed', { slide: typed })}</div> : null}
      <div
        className="slides-show-controls"
        data-shown={shown}
        data-testid="slides-show-controls"
        onClick={(event) => event.stopPropagation()}
        onContextMenu={(event) => event.stopPropagation()}
        onPointerEnter={() => { onBar.current = true }}
        onPointerLeave={() => {
          onBar.current = false
          if (!always) restartHide()
        }}
      >
        <span>{atEnd ? t('show.endedShort') : t('slideOf', { slide: index + 1, slides })}</span>
        <IconButton icon={ChevronLeftIcon} label={t('show.previous')} data-testid="slides-show-previous" onClick={back} disabled={first && !screen} />
        <IconButton icon={ChevronRightIcon} label={t('show.next')} data-testid="slides-show-next" onClick={() => advance()} />
        <IconButton icon={XIcon} label={t('show.end')} data-testid="slides-show-end" onClick={end} />
      </div>
      {menu ? (
        <div onClick={(event) => event.stopPropagation()} onContextMenu={(event) => { event.preventDefault(); event.stopPropagation() }}>
          <CanvasMenu at={menu} model={model} label={t('show.menu')} onClose={closeMenu} testId="slides-show-menu" rowIds="slides-show-cm-" />
        </div>
      ) : null}
    </div>
  )
}
