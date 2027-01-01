/**
 * The animation pane: the slide's animations in the order they play, each with the click it plays
 * on, how it starts, its effect, its object and a bar for its time; the ones a click on a shape
 * starts are listed under that shape. A press chooses one (Shift a run, Cmd or Ctrl adds), a drag
 * moves it, its bar's middle sets the delay and its end the duration, the right button opens a menu,
 * Up and Down go along the list and Delete removes. What the chosen ones do is changed below the list.
 */
import { useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent, type ReactNode } from 'react'
import { Button, Checkbox, Choice, IconButton, isMac, useReadOnly } from '@kition/base/editor'
import { ArrowDownIcon, ArrowUpIcon, ClockIcon, MousePointerClickIcon, PaletteIcon, PlayIcon, TrashIcon, ZapIcon, StepForwardIcon } from '@kition/tessera/icons/react'
import { CanvasMenu } from './ContextMenu'
import type { MenuModel } from './contextMenus'
import { useListKeyboard } from './focus'
import { AMOUNTS, COLORED, animationName, optionName, useAnimations, useEffects, type EffectInfo, type SlideAnimation, type SlideMotion } from './motion'
import { ColorPicker, RibbonMenu, RibbonNumber, type PickedColor } from './ribbon/common'
import { animationIcon } from './ribbon/motionIcons'
import { SoundMenu, TEXT_BUILDS } from './ribbon/motionMenus'
import { useSlides } from './slides'

const STARTS = ['onClick', 'withPrevious', 'afterPrevious'] as const
const START_ICONS = { onClick: MousePointerClickIcon, withPrevious: StepForwardIcon, afterPrevious: ClockIcon }
const AFTERS = ['none', 'dim', 'hide', 'hideOnNextClick'] as const
const REPEATS = [1, 2, 3, 4, 5, 10]
/** A bar dragged goes by tenths of a second. */
const BAR_STEP_MS = 100
/** The shortest time the list's bars are drawn against. */
const LEAST_SPAN_MS = 2000
/** How far the pointer goes before a press is a drag. */
const DRAG_PX = 4

const seconds = (ms: number) => String(Math.round(ms / 10) / 100)
const toStep = (ms: number) => Math.max(0, Math.round(ms / BAR_STEP_MS) * BAR_STEP_MS)

/** One animation's bar: from when it begins in its step to when it ends, against `span` ms. */
function TimeBar({ animation, span, onTime }: { animation: SlideAnimation; span: number; onTime: ((change: { delay?: number; duration?: number }) => void) | null }) {
  const { t } = useSlides()
  const track = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<{ end: boolean; by: number } | null>(null)
  const begin = animation.begin ?? 0
  const length = animation.length ?? 0
  // A repeated animation's bar is as long as all its rounds: a drag of its end changes each.
  const rounds = animation.duration > 0 && length > 0 ? length / animation.duration : 1
  const delay = drag && !drag.end ? toStep(animation.delay + drag.by) : animation.delay
  const duration = drag?.end ? Math.max(BAR_STEP_MS, toStep(animation.duration + drag.by / rounds)) : animation.duration
  const left = begin - animation.delay + delay
  const long = drag?.end ? duration * rounds : length
  const press = (event: ReactPointerEvent, end: boolean) => {
    if (!onTime || event.button !== 0 || event.ctrlKey) return
    event.stopPropagation()
    const width = track.current?.getBoundingClientRect().width ?? 1
    const from = event.clientX
    let by = 0
    const move = (moved: PointerEvent) => {
      by = ((moved.clientX - from) / width) * span
      setDrag({ end, by })
    }
    const done = (up: PointerEvent) => {
      window.removeEventListener('pointermove', move, true)
      window.removeEventListener('pointerup', done, true)
      window.removeEventListener('pointercancel', done, true)
      setDrag(null)
      if (up.type !== 'pointerup' || !by) return
      const next = end ? Math.max(BAR_STEP_MS, toStep(animation.duration + by / rounds)) : toStep(animation.delay + by)
      if (next !== (end ? animation.duration : animation.delay)) onTime(end ? { duration: next } : { delay: next })
    }
    window.addEventListener('pointermove', move, true)
    window.addEventListener('pointerup', done, true)
    window.addEventListener('pointercancel', done, true)
  }
  const text = t('motion.bar', { begin: seconds(left), length: seconds(long) })
  return (
    <div ref={track} className="slides-animation-track" title={text}>
      <span
        className="slides-animation-bar"
        data-category={animation.category}
        data-loops={animation.loops}
        data-dragged={drag ? true : undefined}
        style={{ left: `${(left / span) * 100}%`, width: `max(5px, ${(Math.min(long, span) / span) * 100}%)` }}
        onPointerDown={(event) => press(event, false)}
        data-testid={`slides-animation-bar-${animation.index}`}
      >
        {onTime && animation.duration > 0 ? <span className="slides-animation-bar-end" onPointerDown={(event) => press(event, true)} data-testid={`slides-animation-bar-end-${animation.index}`} /> : null}
      </span>
      {drag ? <output className="slides-animation-bar-time">{seconds(drag.end ? duration : delay)}</output> : null}
    </div>
  )
}

/** A colour of the animation: its swatch opens the colour menu. */
function ColorField({ label, color, disabled, onPick, testId }: { label: string; color: SlideAnimation['color']; disabled: boolean; onPick: (color: PickedColor) => void; testId: string }) {
  return <RibbonMenu icon={PaletteIcon} label={label} swatch={color?.rgb} disabled={disabled} testId={testId}><ColorPicker onPick={onPick} testId={`${testId}-colors`} /></RibbonMenu>
}

type Pair = readonly [string, string]

/** What the chosen animations do; a value is the first one's, and a number they differ in is left blank. */
function Settings({ chosen, effect, shapes, readOnly, change }: { chosen: SlideAnimation[]; effect: EffectInfo | undefined; shapes: SlideMotion['shapes']; readOnly: boolean; change: (command: string, params: Record<string, unknown>) => Promise<unknown> }) {
  const { t } = useSlides()
  const [first] = chosen
  const options = (params: Record<string, unknown>) => void change('animation.options', params)
  const timing = (params: Record<string, unknown>) => void change('animation.timing', params)
  const mixed = (read: (animation: SlideAnimation) => unknown) => chosen.some((animation) => read(animation) !== read(first))
  const choice = (label: string, value: string, choices: readonly Pair[], onChange: (value: string) => void, id: string): ReactNode => (
    <div className="slides-animation-field"><Choice label={label} value={value} choices={choices} disabled={readOnly} onChange={onChange} width={132} testId={`slides-animation-set-${id}`} /></div>
  )
  const number = (label: string, read: (animation: SlideAnimation) => number, [min, max, step]: [number, number, number], onCommit: (value: number) => void, id: string): ReactNode => (
    <div className="slides-animation-field"><RibbonNumber label={label} value={read(first)} mixed={mixed(read)} min={min} max={max} step={step} precision={2} disabled={readOnly} onCommit={onCommit} testId={`slides-animation-set-${id}`} /></div>
  )
  const check = (label: string, on: boolean, onChange: (on: boolean) => void, id: string): ReactNode => (
    <div className="slides-animation-field" data-check><Checkbox label={label} checked={on} disabled={readOnly} onChange={onChange} testId={`slides-animation-set-${id}`} /></div>
  )
  const media = first.category === 'media'
  const amount = AMOUNTS[first.effect]
  const shown = amount?.unit === 'percent' ? 100 : 1
  const same = !mixed((animation) => animation.effect)
  const repeats = typeof first.repeat === 'number' && first.repeat > 1 && !REPEATS.includes(first.repeat) ? [...REPEATS, first.repeat].sort((a, b) => a - b) : REPEATS
  const ease = (key: 'smoothStart' | 'smoothEnd' | 'bounceEnd') => number(t(`motion.${key}`), (animation) => Math.round((animation[key] ?? 0) * 100), [0, 100, 5], (value) => options({ [key]: value / 100 }), key)
  return (
    <section className="slides-animation-settings" aria-label={t(`animation.${first.effect}`)} data-testid="slides-animation-settings">
      <h3>{t(`animation.${first.effect}`)} <small>{t(`animationClass.${first.category}`)}</small></h3>
      {choice(t('start'), first.start, STARTS.map((start) => [start, t(start)]), (start) => timing({ start }), 'start')}
      {same && effect?.options.length ? choice(t('motion.option'), first.option, effect.options.map((option) => [option, optionName(t, first.effect, first.category, option)]), (option) => options({ option }), 'option') : null}
      {same && effect?.spokes ? choice(t('effectOptions'), String(first.spokes ?? 1), effect.spokes.map((count) => [String(count), count === 1 ? t('motion.spoke') : t('motion.spokes', { count })]), (count) => options({ spokes: Number(count) }), 'spokes') : null}
      {same && amount ? number(t(amount.unit === 'degrees' ? 'motion.degrees' : first.effect === 'growShrink' ? 'motion.size' : 'motion.transparency'), (animation) => (animation.amount ?? amount.usual) * shown, [amount.min * shown, amount.max * shown, amount.unit === 'degrees' ? 45 : 10], (value) => options({ amount: value / shown }), 'amount') : null}
      {same && COLORED.has(first.effect) ? <div className="slides-animation-field"><ColorField label={t('motion.color')} color={first.color} disabled={readOnly} onPick={(color) => options({ color })} testId="slides-animation-set-color" /></div> : null}
      {media ? null : number(t('motion.duration'), (animation) => animation.duration / 1000, [0, 600, 0.25], (value) => timing({ duration: Math.round(value * 1000) }), 'duration')}
      {number(t('motion.delay'), (animation) => animation.delay / 1000, [0, 600, 0.25], (value) => timing({ delay: Math.round(value * 1000) }), 'delay')}
      {media ? null : <>
        {choice(t('motion.repeat'), first.repeat === 'untilNextClick' ? first.repeat : String(Math.max(1, first.repeat)), [...repeats.map((count): Pair => [String(count), count === 1 ? t('motion.repeat.once') : t('motion.repeat.times', { count })]), ['untilNextClick', t('motion.repeat.untilNextClick')]], (count) => timing({ repeat: count === 'untilNextClick' ? count : Number(count) }), 'repeat')}
        {check(t('motion.rewind'), first.rewind, (rewind) => timing({ rewind }), 'rewind')}
        {check(t('motion.autoReverse'), first.autoReverse, (autoReverse) => options({ autoReverse }), 'auto-reverse')}
        {first.text ? choice(t('motion.text'), first.textBuild, TEXT_BUILDS.map((build) => [build, t(`motion.text.${build}`)]), (textBuild) => options({ textBuild }), 'text') : null}
        {choice(t('motion.afterwards'), first.after ?? 'none', AFTERS.map((after) => [after, t(`motion.after.${after}`)]), (after) => options({ after: after === 'none' ? null : after }), 'after')}
        {first.after === 'dim' ? <div className="slides-animation-field"><ColorField label={t('motion.afterColor')} color={first.afterColor} disabled={readOnly} onPick={(afterColor) => options({ afterColor })} testId="slides-animation-set-after-color" /></div> : null}
      </>}
      {choice(t('trigger'), String(first.trigger ?? ''), [['', t('motion.noTrigger')], ...shapes.map((shape): Pair => [String(shape.id), t('motion.onClickOf', { name: shape.text || shape.name })])], (trigger) => timing({ trigger: trigger ? Number(trigger) : null }), 'trigger')}
      <div className="slides-animation-field"><span>{t('motion.sound')}</span><SoundMenu sound={first.sound} named disabled={readOnly} onPick={(params) => void change('animation.sound', params)} testId="slides-animation-set-sound" /></div>
      {media ? null : <>{ease('smoothStart')}{ease('smoothEnd')}{ease('bounceEnd')}</>}
    </section>
  )
}

export function AnimationPane() {
  const { view, t, run, session } = useSlides()
  const { motion, animations, chosen, choose, keep, change } = useAnimations()
  const effects = useEffects()
  const readOnly = useReadOnly()
  const slide = session.state?.current ?? 0
  const list = useRef<HTMLDivElement>(null)
  useListKeyboard(list, session.state?.editingText === true)
  /** Where a run of rows starts: the row last pressed alone. */
  const anchor = useRef<string | null>(null)
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  /** A row dragged, and the row it would go before (`end`: after it). */
  const [drop, setDrop] = useState<{ index: number; before: number; end: boolean } | null>(null)

  // The slide's own order, then what each trigger starts.
  const groups: { trigger: number | null; items: SlideAnimation[] }[] = [{ trigger: null, items: [] }]
  for (const animation of animations) {
    const trigger = animation.trigger ?? null
    const group = groups.find((one) => one.trigger === trigger)
    if (group) group.items.push(animation)
    else groups.push({ trigger, items: [animation] })
  }
  const order = groups.flatMap((group) => group.items.map((animation) => animation.index))
  const picked = new Set(chosen.map((animation) => animation.index))
  const [first] = chosen
  const span = Math.max(LEAST_SPAN_MS, ...animations.map((animation) => (animation.begin ?? 0) + (animation.length ?? 0)))
  const triggerName = (id: number) => {
    const shape = motion.shapes.find((one) => one.id === id)
    return shape ? shape.text || shape.name : t('link.untitled')
  }

  const pick = (index: number, event: { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }) => {
    if (event.shiftKey) {
      const [from, to] = [order.findIndex((at) => animations[at].id === anchor.current), order.indexOf(index)]
      return choose(order.slice(Math.min(from < 0 ? to : from, to), Math.max(from, to) + 1).sort((a, b) => a - b))
    }
    anchor.current = animations[index].id
    if (isMac() ? event.metaKey : event.ctrlKey) return choose((picked.has(index) ? [...picked].filter((at) => at !== index) : [...picked, index]).sort((a, b) => a - b))
    choose([index])
  }
  const remove = () => !readOnly && chosen.length > 0 && void change('animation.remove', {})
  const moveTo = (index: number, to: number) => {
    if (!readOnly && to !== index && to >= 0 && to < animations.length) void run('animation.move', { index, to })
  }
  /** Moves the first chosen one `by` places; it alone is chosen then. */
  const step = (by: number) => {
    keep([first.id])
    moveTo(first.index, first.index + by)
  }
  const playFrom = () => {
    const start = first ? order.indexOf(first.index) : 0
    view.play(slide, { animations: chosen.length > 1 ? [...picked] : order.slice(Math.max(0, start)) })
  }

  /** A press on a row: it is chosen, and a drag moves it among those of its group. */
  const press = (event: ReactPointerEvent<HTMLDivElement>, animation: SlideAnimation, group: SlideAnimation[]) => {
    if (event.button !== 0 || (isMac() && event.ctrlKey)) return
    const { index } = animation
    const plain = !event.shiftKey && !event.metaKey && !event.ctrlKey
    if (!plain || !picked.has(index) || picked.size > 1) pick(index, event)
    if (readOnly || !plain || group.length < 2) return
    const startY = event.clientY
    let target: { index: number; before: number; end: boolean } | null = null
    const move = (moved: PointerEvent) => {
      if (!target && Math.abs(moved.clientY - startY) < DRAG_PX) return
      const rows = group.map((one) => ({ at: one.index, box: list.current?.querySelector(`[data-index="${one.index}"]`)?.getBoundingClientRect() }))
      const next = rows.find(({ box }) => box && moved.clientY < box.top + box.height / 2)
      target = { index, before: next?.at ?? rows[rows.length - 1].at, end: !next }
      setDrop(target)
    }
    const done = (up: PointerEvent) => {
      window.removeEventListener('pointermove', move, true)
      window.removeEventListener('pointerup', done, true)
      window.removeEventListener('pointercancel', done, true)
      setDrop(null)
      if (up.type !== 'pointerup' || !target) return
      const gap = target.end ? target.before + 1 : target.before
      moveTo(index, gap > index ? gap - 1 : gap)
    }
    window.addEventListener('pointermove', move, true)
    window.addEventListener('pointerup', done, true)
    window.addEventListener('pointercancel', done, true)
  }

  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const command = isMac() ? event.metaKey : event.ctrlKey
    if ((event.key === 'ArrowDown' || event.key === 'ArrowUp') && !command && !event.altKey) {
      const down = event.key === 'ArrowDown'
      const now = first ? order.indexOf((down ? chosen[chosen.length - 1] : first).index) : down ? -1 : order.length
      const next = order[Math.max(0, Math.min(order.length - 1, now + (down ? 1 : -1)))]
      if (next !== undefined) {
        anchor.current = animations[next].id
        choose([next])
      }
    } else if ((event.key === 'Delete' || event.key === 'Backspace') && !command) remove()
    else if (command && event.key.toLowerCase() === 'a') choose([...order].sort((a, b) => a - b))
    else return
    // The slide's own keys (an arrow moves the object, Delete deletes it) are not for the list.
    event.preventDefault()
    event.stopPropagation()
  }

  const row = (animation: SlideAnimation, group: SlideAnimation[], at: number) => {
    const Effect = animationIcon(animation.effect)
    const Start = animation.trigger != null && at === 0 ? ZapIcon : START_ICONS[animation.start]
    const name = animationName(animation)
    const effect = t(`animation.${animation.effect}`)
    // The click it plays on is written where that click's animations begin.
    const opens = animation.trigger == null && (at === 0 || group[at - 1].step !== animation.step)
    const { index } = animation
    return (
      <div
        key={animation.id}
        className="slides-animation-row"
        role="option"
        aria-selected={picked.has(index)}
        aria-label={`${name}: ${effect}`}
        data-index={index}
        data-drop={drop?.before === index ? (drop.end ? 'after' : 'before') : undefined}
        data-dragged={drop?.index === index || undefined}
        data-testid={`slides-animation-row-${index}`}
        onPointerDown={(event) => press(event, animation, group)}
        onContextMenu={(event) => {
          event.preventDefault()
          if (!picked.has(index)) pick(index, { shiftKey: false, metaKey: false, ctrlKey: false })
          setMenu({ x: event.clientX, y: event.clientY })
        }}
      >
        <span className="slides-animation-step">{opens ? animation.step : ''}</span>
        <span className="slides-animation-start" title={t(`motion.startShort.${animation.start}`)}><Start size={13} aria-hidden="true" /></span>
        <span className="slides-animation-effect" data-category={animation.category} title={`${effect} (${t(`animationClass.${animation.category}`)})`}><Effect size={16} aria-hidden="true" /></span>
        <span className="slides-animation-name">{name}</span>
        <TimeBar animation={animation} span={span} onTime={readOnly ? null : (time) => void run('animation.timing', { index, ...time })} />
      </div>
    )
  }

  const at = first?.index ?? -1
  const model: MenuModel = {
    bar: [],
    entries: [
      ...STARTS.map((start) => ({ kind: 'item' as const, id: start, label: t(start), icon: START_ICONS[start], checked: chosen.length > 0 && chosen.every((animation) => animation.start === start) ? true : undefined, disabled: readOnly, run: () => void change('animation.timing', { start }) })),
      { kind: 'separator' },
      { kind: 'item', id: 'play', label: t(chosen.length > 1 ? 'motion.playChosen' : 'motion.playFrom'), icon: PlayIcon, run: playFrom },
      { kind: 'item', id: 'earlier', label: t('moveEarlier'), icon: ArrowUpIcon, disabled: readOnly || at <= 0, run: () => step(-1) },
      { kind: 'item', id: 'later', label: t('moveLater'), icon: ArrowDownIcon, disabled: readOnly || at < 0 || at >= animations.length - 1, run: () => step(1) },
      { kind: 'separator' },
      { kind: 'item', id: 'remove', label: t('delete'), icon: TrashIcon, disabled: readOnly, run: remove },
    ],
  }

  return (
    <div className="slides-animation-pane">
      <div className="slides-animation-tools">
        <Button size="sm" onClick={playFrom} disabled={!animations.length} data-testid="slides-animation-play"><PlayIcon size={14} aria-hidden="true" />{t(!first ? 'motion.playAll' : chosen.length > 1 ? 'motion.playChosen' : 'motion.playFrom')}</Button>
        <span className="slides-animation-tools-end">
          <IconButton icon={ArrowUpIcon} label={t('moveEarlier')} disabled={readOnly || at <= 0} onClick={() => step(-1)} />
          <IconButton icon={ArrowDownIcon} label={t('moveLater')} disabled={readOnly || at < 0 || at >= animations.length - 1} onClick={() => step(1)} />
          <IconButton icon={TrashIcon} label={t('removeAnimation')} disabled={readOnly || !first} onClick={() => { remove(); list.current?.focus({ preventScroll: true }) }} data-testid="slides-animation-pane-remove" />
        </span>
      </div>
      {/* The list keeps the keyboard when its last animation goes: the next Delete is not the object's. */}
      <div ref={list} className="slides-animation-list" role="listbox" aria-multiselectable aria-label={t('motion.list')} tabIndex={0} onKeyDown={keyDown} data-testid="slides-animation-list">
        {groups.map(({ trigger, items }) => (items.length ? (
          <div key={trigger ?? 'own'}>
            {trigger !== null ? <div className="slides-animation-trigger">{t('motion.onClickOf', { name: triggerName(trigger) })}</div> : null}
            {items.map((animation, place) => row(animation, items, place))}
          </div>
        ) : null))}
        {animations.length ? null : <p className="slides-animation-empty">{t('motion.empty')}</p>}
      </div>
      {first ? <Settings chosen={chosen} effect={effects.find((one) => one.id === first.effect && one.category === first.category)} shapes={motion.shapes} readOnly={readOnly} change={change} /> : animations.length ? <p className="slides-animation-empty">{t('motion.chooseOne')}</p> : null}
      {menu ? <CanvasMenu at={menu} model={model} label={t('motion.menu')} onClose={() => { setMenu(null); list.current?.focus({ preventScroll: true }) }} testId="slides-animation-menu" rowIds="slides-animation-menu-" /> : null}
    </div>
  )
}
