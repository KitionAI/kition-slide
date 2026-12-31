import type { KitEngine, Strings } from '@kition/base/editor'
import { useCallback, useEffect, useMemo, useState } from 'react'
import { useSlides } from './slides'

/** A sound of the slides: its media id and its file's name. */
export type MotionSound = { id: number; name: string }

/** One animation of a slide as the engine's `slideMotion` reads it; times in milliseconds. */
export type SlideAnimation = {
  /** Its place in the slide's list, which the animation commands take. */
  index: number
  shape: number
  /** Its shape's name, the start of its text, and its box on the slide (x, y, width, height). */
  name: string
  text: string
  frame: [number, number, number, number] | null
  category: 'entrance' | 'emphasis' | 'exit' | 'path' | 'media'
  effect: string
  option: string
  start: 'onClick' | 'withPrevious' | 'afterPrevious'
  duration: number
  delay: number
  repeat: number | 'untilNextClick'
  rewind: boolean
  textBuild: 'asOne' | 'byParagraph' | 'byWord' | 'byLetter'
  /** The shape a click on which starts it; absent in the slide's own order. */
  trigger?: number
  amount?: number
  spokes?: number
  color?: StoredColor
  after?: 'dim' | 'hide' | 'hideOnNextClick'
  afterColor?: StoredColor
  sound: MotionSound | null
  smoothStart: number
  smoothEnd: number
  bounceEnd: number
  autoReverse: boolean
  /** The step it plays in (0: before any click), when in it and how long; null when its shape is gone. */
  step: number | null
  begin: number | null
  length: number | null
  loops: boolean
}

type StoredColor = { rgb?: string; theme?: string }

export type SlideTransition = { kind: string; option: string; duration: number; advanceOnClick: boolean; advanceAfter?: number; sound: MotionSound | null }

/** What moves on a slide, and the shapes a click on which can start an animation. */
export type SlideMotion = { slide: number; transition: SlideTransition | null; animations: SlideAnimation[]; shapes: { id: number; name: string; text: string }[] }

const STILL: SlideMotion = { slide: -1, transition: null, animations: [], shapes: [] }

/** The last answer per document: the tabs, the pane and the canvas ask for the same one. */
const read = new WeakMap<KitEngine, { key: string; answer: Promise<SlideMotion> }>()

function readMotion(doc: KitEngine, slide: number, revision: number): Promise<SlideMotion> {
  const key = `${slide}:${revision}`
  const last = read.get(doc)
  if (last?.key === key) return last.answer
  const answer = doc.invoke<string>('slideMotion', slide).then((json) => ({ ...(JSON.parse(json) as Omit<SlideMotion, 'slide'>), slide }))
  read.set(doc, { key, answer })
  return answer
}

/** What moves on the current slide, read again after every change (not for each step of a drag). */
export function useSlideMotion(): SlideMotion {
  const { session } = useSlides()
  const { doc, change } = session
  const slide = session.state?.current ?? 0
  const gesture = change.gesture === true
  const [motion, setMotion] = useState<SlideMotion>(STILL)
  useEffect(() => {
    if (!doc || gesture) return
    let stale = false
    void readMotion(doc, slide, change.revision).then(
      (next) => !stale && setMotion((was) => (JSON.stringify(was) === JSON.stringify(next) ? was : next)),
      () => !stale && setMotion(STILL),
    )
    return () => {
      stale = true
    }
  }, [doc, slide, change.revision, gesture])
  return motion.slide === slide ? motion : STILL
}

/** The ids (`slide:<n>`'s n) of the slides on which something moves. */
export function useMovingSlides(): ReadonlySet<number> {
  const { session } = useSlides()
  const { doc, change } = session
  const gesture = change.gesture === true
  const [moving, setMoving] = useState<ReadonlySet<number>>(() => new Set())
  useEffect(() => {
    if (!doc || gesture) return
    let stale = false
    void doc.invoke<Uint32Array>('movingSlides').then(
      (ids) => !stale && setMoving((was) => (was.size === ids.length && [...ids].every((id) => was.has(id)) ? was : new Set(ids))),
      () => undefined,
    )
    return () => {
      stale = true
    }
  }, [doc, change.revision, gesture])
  return moving
}

export type EffectInfo = { id: string; label: string; category: SlideAnimation['category']; options: string[]; spokes?: number[] }

/** Every effect the animation commands take (`animation.list`). */
export function useEffects(): EffectInfo[] {
  const { query } = useSlides()
  const [effects, setEffects] = useState<EffectInfo[]>([])
  useEffect(() => {
    void query<EffectInfo[]>('animation.list').then((list) => list && setEffects(list))
  }, [query])
  return effects
}

/**
 * The animations chosen by hand, in the pane or by their marks on the slide: they count while the
 * slide's selected shapes are theirs. `from` is the selection they were chosen at, until it is theirs.
 */
export type ChosenAnimations = { slide: number; count: number; indexes: number[]; shapes: string; from: string | null }

const shapesKey = (ids: readonly number[]) => [...new Set(ids)].sort((a, b) => a - b).join()

/**
 * The current slide's animations with the ones the tabs, the pane and the marks work on: those
 * chosen by hand, else every animation of the selected shapes. `choose` also selects their shapes;
 * `added` chooses those just given to the selected shapes, or moved, the slide now having `count`;
 * `change` runs a command on them, in one step when they are all of their shapes'.
 */
export function useAnimations() {
  const { run, facts, view } = useSlides()
  const motion = useSlideMotion()
  const { animations } = motion
  const { chosen: byHand, setChosen } = view
  const selected = facts.selection?.shapes
  const key = shapesKey(selected ?? [])
  const held = byHand && byHand.slide === motion.slide && byHand.count === animations.length && (byHand.shapes === key || byHand.from === key) ? byHand : null
  useEffect(() => {
    if (byHand && byHand.from !== null && byHand.shapes === key) setChosen({ ...byHand, from: null })
  }, [byHand, key, setChosen])
  const chosen = useMemo(
    () => (held ? animations.filter((animation) => held.indexes.includes(animation.index)) : animations.filter((animation) => selected?.includes(animation.shape))),
    [animations, held, selected],
  )
  const choose = useCallback(
    (indexes: number[]) => {
      const shapes = [...new Set(indexes.flatMap((at) => animations[at]?.shape ?? []))]
      const theirs = shapesKey(shapes)
      setChosen({ slide: motion.slide, count: animations.length, indexes, shapes: theirs, from: theirs === key ? null : key })
      if (theirs !== key && shapes.length) void run('edit.select', { ids: shapes })
    },
    [animations, key, motion.slide, run, setChosen],
  )
  const added = useCallback((indexes: number[], count: number) => setChosen({ slide: motion.slide, count, indexes, shapes: key, from: null }), [key, motion.slide, setChosen])
  const change = useCallback(
    async (command: string, params: Record<string, unknown>) => {
      const shapes = new Set(chosen.map((animation) => animation.shape))
      // Every animation of the selected shapes: the command takes the selection, in one step.
      if (animations.filter((animation) => shapes.has(animation.shape)).length === chosen.length) return void (await run(command, params))
      // From the last on, so that taking one away leaves the others' places.
      for (const { index } of [...chosen].reverse()) await run(command, { ...params, index })
    },
    [animations, chosen, run],
  )
  return { motion, animations, chosen, choose, added, change }
}

/** The sides an entrance comes from and an exit goes to; a path's `left` is where it leads. */
const SIDES = new Set(['bottom', 'bottomLeft', 'left', 'topLeft', 'top', 'topRight', 'right', 'bottomRight'])
const LEAVING = new Set(['flyOut', 'peekOut'])
const ZOOMS = new Set(['zoom', 'zoomOut', 'flythrough'])

/** The name of an effect's `option`; `category` is an animation's, or `transition`. */
export function optionName(t: Strings, effect: string, category: string, option: string): string {
  if (SIDES.has(option) && category !== 'path' && category !== 'transition') return t(`motionOption.${LEAVING.has(effect) ? 'to' : 'from'}.${option}`)
  if ((option === 'in' || option === 'out') && ZOOMS.has(effect)) return t(`motionOption.zoom.${option}`)
  return t(`motionOption.${option || 'plain'}`)
}

/** What an animation is of, as the pane names it: its text, else its shape's name. */
export const animationName = (animation: { name: string; text: string }) => animation.text || animation.name

/** The effects that change a colour, and those with an amount (degrees, or a share shown in percent). */
export const COLORED: ReadonlySet<string> = new Set(['colorPulse', 'objectColor', 'fillColor', 'lineColor', 'fontColor'])
export const AMOUNTS: Readonly<Record<string, { unit: 'degrees' | 'percent'; usual: number; min: number; max: number }>> = {
  spin: { unit: 'degrees', usual: 360, min: -36000, max: 36000 },
  growShrink: { unit: 'percent', usual: 1.5, min: 0.01, max: 100 },
  transparency: { unit: 'percent', usual: 0.5, min: 0, max: 1 },
}

/** The kit's own sounds (`transition.sound`, `animation.sound`). */
export const SOUNDS = ['applause', 'arrow', 'breeze', 'camera', 'cashRegister', 'chime', 'click', 'drumRoll', 'explosion', 'hammer', 'laser', 'push', 'suction', 'typewriter', 'voltage', 'whoosh'] as const

/** A sound's name as the menus show it: the kit's own by theirs, another by its file's. */
export function soundName(t: Strings, sound: MotionSound | null): string {
  if (!sound) return t('sound.none')
  const own = SOUNDS.find((name) => sound.name === `${name}.wav`)
  return own ? t(`sound.${own}`) : sound.name
}
