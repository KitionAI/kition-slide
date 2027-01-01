import type { KitEngine } from '@kition/base/editor'
import { transitionPainter, type Pictures, type SourceName } from './transitionPainter.ts'

/** The transition a slide comes in with; `duration` and `advanceAfter` in milliseconds, `parts`: it moves the contents over the backdrops. */
export type Transition = { kind: string; option: string; duration: number; parts: boolean; advanceOnClick: boolean; advanceAfter: number | null; sound: number | null }

/** What happens at a moment (`at`, ms) of a step besides the picture: a sound starts, a clip (by its shape) plays, pauses or stops. */
export type Cue = { step: number; at: number; sound?: number; play?: number; pause?: number; stop?: number }

/** An audio or video on a slide and how it plays; `frame` on the slide in points, times in milliseconds. */
export type Clip = {
  id: number
  media: number
  contentType: string
  video: boolean
  frame: [number, number, number, number] | null
  autoplay: boolean
  loop: boolean
  rewind: boolean
  acrossSlides: boolean
  hide: boolean
  fullScreen: boolean
  volume: number
  trimStart: number
  trimEnd: number
  fadeIn: number
  fadeOut: number
}

/** A slide's animation steps, cues, clips and transition (the engine's `slidePlayback`). */
export type Playback = {
  size: [number, number]
  /** `loops`: something in it repeats until the next click, after its `length` too. */
  steps: { trigger: number | null; length: number; loops: boolean }[]
  triggers: { id: number; frame: [number, number, number, number] }[]
  cues: Cue[]
  clips: Clip[]
  transition: Transition
  /** How long each click's step waits after the step before it when nobody clicks, as in a film (ms); null: it waits for a click. */
  gap: number | null
}

/** What a player tells besides its picture: cues as they come due, a transition's sound, and a slide shown and then in. */
export type PlayerEvents = {
  cue?: (cue: Cue) => void
  sound?: (media: number) => void
  opening?: () => void
  entered?: (slide: number, playback: Playback) => void
}

/** A slide with the animation steps it has played, or `still`: as it stands, without its animations. */
export type Played = { slide: number; done: number[]; still?: boolean }

/** The steps of the slide's own sequence (not a trigger's), from 0. */
export const mainSteps = (playback: Playback | null) => (playback?.steps ?? []).flatMap((step, at) => (step.trigger == null ? [at] : []))

/** A frame drawn slower than this draws the next ones smaller while something plays. */
const SLOW_FRAME_MS = 45
/** The narrowest frame drawn while something plays. */
const MIN_FRAME_WIDTH = 640
/** The widest pictures a transition moves. */
const MAX_TRANSITION_WIDTH = 2560

/** A transition under way: from one slide to another, or `back` to the slide before, the way it came. */
type Coming = { from: Played | null; to: Played; back: boolean; transition: Transition; since: number | null; width: number; painted: boolean }

const asArray = (steps: number[]) => new Uint32Array(steps)
/** The steps the engine draws a slide with; undefined: without its animations. */
const stepsOf = (played: Played) => (played.still ? undefined : asArray(played.done))
/** None of a slide's animations. */
const NONE = asArray([])

/**
 * Plays slides on a canvas: a slide with its animation steps, and the transition a slide comes in
 * with. One frame is drawn at a time, by the machine's graphics while a transition moves the slides'
 * pictures (`transitionPainter`), else by the engine: smaller while frames come slowly, in full
 * once nothing moves. The slide show and the editor's preview each have one.
 */
export class SlidePlayer {
  /** The shown slide's steps and transition, once the engine answered. */
  playback: Playback | null = null
  /** The shown slide, the steps it has played and the one playing since `since` (ms). */
  shown: Played = { slide: -1, done: [] }
  playing: { step: number; since: number } | null = null
  /** A played step of which something repeats until the next click. */
  private looping: { step: number; since: number } | null = null
  /** When the shown slide had come in (its transition over); null: it has not. */
  private entered: number | null = null
  /** From when the time of a slide that goes on by itself counts: it came in, or its last click was taken back. */
  private since = 0
  /** When the last step of the slide's own sequence was over, or the slide came in. */
  private rested = 0
  /** Its last click was taken back: a slide that goes on by itself waits for its time again. */
  private held = false
  private coming: Coming | null = null
  private closed = false
  private busy = false
  private again = false
  private frame = 0
  private small: number
  /** Counts the slides opened, so that an answer for one left meanwhile is let go. */
  private opened = 0
  /** The animations played alone, without a click (the editor's preview); null: the slide's as they are. */
  private only: Uint32Array | null = null
  /** The cues of the step under way still to come, each with its timer. */
  private readonly due = new Map<Cue, number>()
  private readonly doc: KitEngine
  private readonly canvas: () => HTMLCanvasElement | null
  private readonly full: number
  private readonly changed: () => void
  private readonly events: PlayerEvents

  /** `full` is the width of a full frame in pixels; `changed` is told after a step or a transition began or ended. */
  constructor(doc: KitEngine, canvas: () => HTMLCanvasElement | null, full: number, changed: () => void, events: PlayerEvents = {}) {
    this.doc = doc
    this.canvas = canvas
    this.full = full
    this.changed = changed
    this.events = events
    this.small = full
  }

  /** Whether a transition is under way. */
  get arriving() {
    return this.coming != null
  }

  /** Whether anything moves. */
  get moving() {
    return this.coming != null || this.playing != null
  }

  close() {
    this.closed = true
    this.opened += 1
    this.dropCues()
    window.cancelAnimationFrame(this.frame)
  }

  /** The cues of `step`, which starts now, each at its moment. */
  private startCues(step: number) {
    this.dropCues()
    for (const cue of this.playback?.cues ?? []) {
      if (cue.step !== step) continue
      if (cue.at <= 0) this.events.cue?.(cue)
      else this.due.set(cue, window.setTimeout(() => {
        this.due.delete(cue)
        this.events.cue?.(cue)
      }, cue.at))
    }
  }

  /** The step is over: a clip it was still to play, pause or stop is, and so with `sounds` are its sounds (not of a step cut short). */
  private endCues(sounds: boolean) {
    for (const [cue, timer] of [...this.due].sort(([a], [b]) => a.at - b.at)) {
      window.clearTimeout(timer)
      if (sounds || cue.sound === undefined) this.events.cue?.(cue)
    }
    this.due.clear()
  }

  private dropCues() {
    for (const timer of this.due.values()) window.clearTimeout(timer)
    this.due.clear()
  }

  /**
   * Shows `slide`: `built` with all its steps played, else with the step before any click playing
   * once the slide has come in (`still`: it is shown as it stands, without its animations and what
   * starts them). With `from`, the slide shown before (null: black), its transition plays; `back` plays
   * the transition of the slide left, backwards. `only` plays those of the slide's animations
   * one after another without a click, the others left as they are at rest.
   */
  async open(slide: number, { from, back = false, built = false, still = false, only }: { from?: Played | null; back?: boolean; built?: boolean; still?: boolean; only?: readonly number[] } = {}) {
    this.clear()
    const turn = this.opened
    this.only = still ? NONE : only ? asArray([...only]) : null
    this.shown = { slide, done: [], still }
    // How slowly the last slide was drawn says nothing of this one.
    this.small = this.full
    const seed = Math.floor(Math.random() * 0xffffffff)
    const read = (index: number) =>
      this.doc
        .invoke<string>('slidePlayback', index, seed, this.only ?? undefined)
        .then((json) => JSON.parse(json) as Playback)
        .catch(() => null)
    const [playback, left] = await Promise.all([read(slide), back && from ? read(from.slide) : null])
    if (this.closed || turn !== this.opened) return
    this.playback = playback
    if (built || still) this.shown = { slide, done: mainSteps(playback), still }
    const transition = (back ? left : playback)?.transition
    const sound = from !== undefined && !back ? (transition?.sound ?? null) : null
    if (from !== undefined && transition && transition.kind !== 'none' && transition.duration > 0) {
      const [a, b]: [Played | null, Played | null] = back ? [this.shown, from] : [from, this.shown]
      if (b) this.coming = { from: a, to: b, back, transition, since: null, width: Math.min(this.small, MAX_TRANSITION_WIDTH), painted: false }
    }
    const coming = this.coming
    if (!coming) {
      if (sound !== null) this.events.sound?.(sound)
      return this.begin()
    }
    await this.prepare(coming)
    // A step on while its pictures were drawn ended it.
    if (this.closed || turn !== this.opened || this.coming !== coming) return
    coming.since = performance.now()
    if (sound !== null) this.events.sound?.(sound)
    this.changed()
    this.draw()
  }

  /** What was shown is left, and nothing of it goes on. */
  private clear() {
    this.opened += 1
    this.events.opening?.()
    this.dropCues()
    window.cancelAnimationFrame(this.frame)
    this.coming = null
    this.playing = null
    this.looping = null
    this.held = false
    this.entered = null
    this.playback = null
  }

  /** Shows no slide any more: the show is at its end screen. */
  leave() {
    this.clear()
    this.shown = { slide: -1, done: [] }
    this.changed()
  }

  /** The slide is in: what starts before any click plays. */
  private begin() {
    this.coming = null
    this.entered = this.since = this.rested = performance.now()
    if (this.playback) this.events.entered?.(this.shown.slide, this.playback)
    const first = this.playback?.steps[0]
    if (!this.shown.done.includes(0)) {
      if (first && first.length > 0) this.playing = { step: 0, since: performance.now() }
      else this.shown = { ...this.shown, done: [0] }
      this.startCues(0)
    }
    this.changed()
    this.draw()
  }

  /** Plays `step` of the shown slide from its start. */
  play(step: number) {
    this.shown = { ...this.shown, done: this.shown.done.filter((d) => d !== step) }
    this.looping = null
    if (this.own(step)) this.held = false
    this.playing = { step, since: performance.now() }
    this.startCues(step)
    this.changed()
    this.draw()
  }

  /** Ends what is under way at once: the transition is over, the step playing is played, and nothing of it repeats. False: nothing was. */
  finish(): boolean {
    if (this.coming) {
      this.begin()
      return true
    }
    if (!this.playing) return false
    this.endCues(false)
    this.settle()
    this.endRepeats()
    return true
  }

  /** What repeats until the next click ends with the step it is of. */
  endRepeats() {
    this.looping = null
    this.draw()
  }

  /** The step playing is played; what repeats in it goes on until the next. */
  private settle() {
    if (!this.playing) return
    const { step, since } = this.playing
    // It was over at its time, not at the picture that shows it, unless a click ended it before.
    if (this.own(step)) this.rested = Math.min(performance.now(), since + (this.playback?.steps[step]?.length ?? 0))
    this.endCues(true)
    this.shown = { ...this.shown, done: [...this.shown.done, step] }
    this.looping = this.playback?.steps[step]?.loops ? this.playing : null
    this.playing = null
    this.changed()
  }

  /** Takes back the step playing, or else the last click's. False: no click's step is left. */
  undo(): boolean {
    const { done } = this.shown
    // What was taken back stays so for the slide's own time again.
    if (this.playing) this.playing = null
    else {
      const last = mainSteps(this.playback).filter((step) => step > 0 && done.includes(step)).pop()
      if (last === undefined) return false
      this.shown = { ...this.shown, done: done.filter((d) => d !== last) }
    }
    this.looping = null
    this.held = true
    this.dropCues()
    this.since = performance.now()
    this.changed()
    this.draw()
    return true
  }

  /** Whether `step` is of the slide's own sequence, not of a click on an object. */
  private own(step: number) {
    return this.playback?.steps[step]?.trigger == null
  }

  /** How long the shown slide has been in, in milliseconds: none of it while it comes in. */
  stayed(): number {
    return this.entered === null ? 0 : performance.now() - this.entered
  }

  /**
   * What a slide that goes on by itself does next, and when: its next step, or without one left it is
   * left. Each step waits for the gap after the one before it, also where that one was played by a
   * click; the slide is left at its time, or once its steps are over. Undefined: something still
   * moves, or the slide waits for a click.
   */
  goesOn(): { step?: number; at: number } | undefined {
    const { gap = null, transition } = this.playback ?? {}
    if (gap === null || this.entered === null || this.moving) return undefined
    const step = this.next()
    if (step !== undefined && !this.held) return { step, at: this.rested + gap }
    return { step, at: this.since + (transition?.advanceAfter ?? 0) }
  }

  /** The next step of the slide's own sequence, if one is left. */
  next(): number | undefined {
    return mainSteps(this.playback).find((step) => !this.shown.done.includes(step))
  }

  /** Loads the pictures of a transition into the painter; without one the engine draws its frames. */
  private async prepare(coming: Coming) {
    const { from, to, transition, width } = coming
    const painter = transition.kind === 'morph' && from ? null : transitionPainter()
    if (!painter) return
    const picture = async (rgba: Promise<Uint8Array>) => {
      const pixels = await rgba
      return new ImageData(new Uint8ClampedArray(pixels.buffer as ArrayBuffer, pixels.byteOffset, pixels.byteLength), width)
    }
    const whole = (slide: Played) => picture(this.doc.invoke<Uint8Array>('renderSlidePlayed', slide.slide, width, asArray(slide.done), -1, 0, slide.still ? NONE : undefined))
    const part = (slide: Played, content: boolean) => picture(this.doc.invoke<Uint8Array>('renderSlidePart', slide.slide, width, stepsOf(slide), content))
    const wanted: [SourceName, Promise<ImageData> | null][] = transition.parts
      ? [
          ['old', from && whole(from)],
          ['new', whole(to)],
          ['oldBack', from && part(from, false)],
          ['newBack', part(to, false)],
          ['oldContent', from && part(from, true)],
          ['newContent', part(to, true)],
        ]
      : [['old', from && whole(from)], ['new', whole(to)]]
    try {
      const pictures = Object.fromEntries(await Promise.all(wanted.map(async ([name, picture]) => [name, await picture] as const))) as Pictures
      if (this.closed || this.coming !== coming || !painter.alive) return
      const { height } = pictures.new as ImageData
      painter.load(pictures, width, height)
      coming.painted = painter.alive
    } catch {
      // The engine draws the frames.
    }
  }

  /** The canvas at its full size, for a frame `height` pixels high at `width`: a smaller frame is scaled up to it. */
  private context(width: number, height: number) {
    const canvas = this.canvas()
    if (!canvas) return null
    const fullHeight = Math.round((height * this.full) / width)
    if (canvas.width !== this.full || canvas.height !== fullHeight) {
      canvas.width = this.full
      canvas.height = fullHeight
    }
    return canvas.getContext('2d')
  }

  private put(rgba: Uint8Array, width: number) {
    const height = Math.round(rgba.length / 4 / width)
    const image = new ImageData(new Uint8ClampedArray(rgba.buffer as ArrayBuffer, rgba.byteOffset, rgba.byteLength), width, height)
    const context = this.context(width, height)
    if (width === this.full) return context?.putImageData(image, 0, 0)
    const drawn = document.createElement('canvas')
    drawn.width = width
    drawn.height = height
    drawn.getContext('2d')?.putImageData(image, 0, 0)
    context?.drawImage(drawn, 0, 0, this.full, context.canvas.height)
  }

  /** Draws the slide as it is now, and goes on while something moves. */
  private draw() {
    if (this.closed) return
    if (this.busy) {
      this.again = true
      return
    }
    this.busy = true
    const began = performance.now()
    void this.drawNow(began)
      .catch(() => false)
      .then((slow) => {
        this.busy = false
        if (this.closed) return
        if (slow && performance.now() - began > SLOW_FRAME_MS) this.small = Math.max(MIN_FRAME_WIDTH, Math.round(this.small * 0.7))
        if (!this.again && !this.moving && !this.looping) return
        this.again = false
        this.frame = window.requestAnimationFrame(() => this.draw())
      })
  }

  /** Draws one frame; true: by the engine while something moves, so that its time counts. */
  private async drawNow(now: number): Promise<boolean> {
    const turn = this.opened
    const coming = this.coming
    if (coming) {
      if (coming.since == null) return false
      const t = (now - coming.since) / coming.transition.duration
      if (t >= 1) {
        // The last frame is the slide itself, drawn with what plays first on it.
        this.begin()
        return false
      }
      await this.drawTransition(coming, coming.back ? 1 - t : t)
      return !coming.painted
    }
    const length = this.playing ? (this.playback?.steps[this.playing.step]?.length ?? 0) : 0
    if (this.playing && now - this.playing.since >= length) this.settle()
    const { shown } = this
    if (shown.slide < 0) return false
    const playing = this.playing ?? this.looping
    const done = playing ? shown.done.filter((step) => step !== playing.step) : shown.done
    const width = playing ? this.small : this.full
    const rgba = await this.doc.invoke<Uint8Array>('renderSlidePlayed', shown.slide, width, asArray(done), playing ? playing.step : -1, playing ? now - playing.since : 0, this.only ?? undefined)
    if (this.closed || turn !== this.opened) return false
    this.put(rgba, width)
    return playing != null
  }

  private async drawTransition(coming: Coming, t: number) {
    const { from, to, transition } = coming
    const turn = this.opened
    const painter = coming.painted ? transitionPainter() : null
    if (painter?.alive) {
      const { width, height } = painter.canvas
      const mesh = await this.doc.invoke<Float32Array>('transitionMesh', transition.kind, transition.option, t, width / height)
      if (this.closed || turn !== this.opened || this.coming !== coming) return
      painter.draw(mesh)
      const context = this.context(width, height)
      context?.drawImage(painter.canvas, 0, 0, this.full, context.canvas.height)
      return
    }
    coming.painted = false
    const width = Math.min(this.small, MAX_TRANSITION_WIDTH)
    const rgba = await this.doc.invoke<Uint8Array>('renderTransition', from?.slide ?? -1, from ? stepsOf(from) : undefined, to.slide, stepsOf(to), width, transition.kind, transition.option, t)
    if (this.closed || turn !== this.opened || this.coming !== coming) return
    this.put(rgba, width)
  }
}

