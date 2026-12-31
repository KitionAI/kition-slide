import { ZapIcon } from '@kition/tessera/icons/react'
import type { RasterView } from '@kition/base/editor'
import { animationName, useAnimations, type SlideAnimation } from './motion'
import { useSlides } from './slides'

type Mark = { key: string; animations: SlideAnimation[] }

/**
 * The animated shapes' marks while the Animations tab or the animation pane is open: beside each
 * shape's top left corner the click it plays on (0: before any click), or a flash where a click on a
 * shape starts it. A press chooses the mark's animations; Shift, Cmd or Ctrl adds them.
 */
export function AnimationMarks({ at }: { at: RasterView }) {
  const { session, t } = useSlides()
  const { animations, chosen, choose } = useAnimations()
  const area = session.state?.area
  if (!area || !animations.length) return null
  // A shape's animations by the step they play in: those of one click share a mark.
  const shapes = new Map<number, Mark[]>()
  for (const animation of animations) {
    if (!animation.frame || animation.step == null) continue
    const marks = shapes.get(animation.shape) ?? []
    const key = `${animation.shape}:${animation.step}`
    const mark = marks.find((one) => one.key === key)
    if (mark) mark.animations.push(animation)
    else marks.push({ key, animations: [animation] })
    shapes.set(animation.shape, marks)
  }
  const selected = new Set(chosen.map((animation) => animation.index))
  return (
    <div className="slides-animation-marks" data-testid="slides-animation-marks">
      {[...shapes.values()].map((marks) => {
        const [x, y] = marks[0].animations[0].frame ?? [0, 0]
        return (
          <div key={marks[0].key} className="slides-animation-mark-list" style={{ left: (area.x0 + x - at.x) * at.zoom, top: (area.y0 + y - at.y) * at.zoom }}>
            {marks.map(({ key, animations: theirs }) => {
              const [first] = theirs
              const indexes = theirs.map((animation) => animation.index)
              const names = theirs.map((animation) => t(`animation.${animation.effect}`)).join(', ')
              return (
                <button
                  key={key}
                  type="button"
                  className="slides-animation-mark"
                  data-category={first.category}
                  data-chosen={indexes.some((index) => selected.has(index))}
                  data-testid={`slides-animation-mark-${first.index}`}
                  aria-label={`${animationName(first)}: ${names}`}
                  title={names}
                  onPointerDown={(event) => event.stopPropagation()}
                  onClick={(event) => {
                    const more = event.shiftKey || event.metaKey || event.ctrlKey
                    choose(more ? [...new Set([...selected, ...indexes])].sort((a, b) => a - b) : indexes)
                  }}
                >
                  {first.trigger != null ? <ZapIcon size={11} aria-hidden="true" /> : first.step}
                </button>
              )
            })}
          </div>
        )
      })}
    </div>
  )
}
