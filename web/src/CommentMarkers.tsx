import { useEffect, useRef, useState, useSyncExternalStore, type CSSProperties, type PointerEvent, type ReactNode } from 'react'
import { CommentMarker, useFrameComments, type CommentThreadData } from '@kition/sdk/editor'
import { useSlides } from './slides'

/**
 * The markers of comment threads (KitCommon CM-C8): Tessera's `CommentMarker`, a pin, at the
 * thread's shape's top-right corner, at the point it was left at, or at the slide's corner. The
 * threads are the slides' own (`comment.list`, through the editor frame). A press opens a thread
 * beside its pin.
 *
 * - Show Comments (the frame's comments panel, `view.comments`) shows and hides the markers with
 *   the panel: once the person turns comments off, no marker is drawn until they turn them on.
 *   Before that the markers show and the panel is closed.
 * - A thread placed at a point on its slide is dragged to another point (`comment.move`); a
 *   thread on a shape or on text stays at its shape.
 */

type Box = { x: number; y: number; width: number; height: number }
/** A thread to mark: its id, its slide (an index from 0), and its shape's frame or its point, in slide points. */
type Mark = { id: string; slide: number | null; rect: Box | null; point: { x: number; y: number } | null }

/** Whether the person turned comments off (Show Comments), for every marker of the editor. */
let hidden = false
const listeners = new Set<() => void>()
function setHidden(value: boolean) {
  if (hidden === value) return
  hidden = value
  for (const listener of listeners) listener()
}
function useHidden() {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => hidden,
  )
}

/** Follows Show Comments: the panel turned off hides the markers, turned on shows them. Rendered once, inside the editor frame. */
export function CommentsShown() {
  const shown = useFrameComments()?.shown === true
  const was = useRef(shown)
  useEffect(() => {
    if (shown) setHidden(false)
    else if (was.current) setHidden(true)
    was.current = shown
  }, [shown])
  return null
}

/** The open threads of a `comment.list` answer by slide, made once per answer (the thumbnails share it). */
const bySlide = new WeakMap<readonly CommentThreadData[], Map<number, Mark[]>>()
function marksBySlide(threads: readonly CommentThreadData[]): Map<number, Mark[]> {
  const made = bySlide.get(threads)
  if (made) return made
  const out = new Map<number, Mark[]>()
  for (const thread of threads) {
    if (thread.resolved) continue
    const anchor = thread.anchor as { page?: string; point?: { x: number; y: number }; frame?: Box }
    const slide = anchor.page !== undefined && anchor.page !== '' && Number.isInteger(Number(anchor.page)) ? Number(anchor.page) : null
    if (slide === null) continue
    const list = out.get(slide) ?? []
    list.push({ id: thread.id, slide, rect: anchor.frame ?? null, point: anchor.point ?? null })
    out.set(slide, list)
  }
  bySlide.set(threads, out)
  return out
}

/** The marks of `slide`, or none while the person has comments turned off. */
function useMarks(slide: number): Mark[] {
  const comments = useFrameComments()
  const off = useHidden()
  if (off || !comments) return []
  return marksBySlide(comments.threads).get(slide) ?? []
}

/** Where a thread's marker goes on its slide, in slide points. */
function markAt(mark: Mark) {
  if (mark.rect) return { x: mark.rect.x + mark.rect.width, y: mark.rect.y }
  if (mark.point) return mark.point
  return { x: 0, y: 0 }
}

/** The slide's marks with where each goes, a mark that falls on another's moved along (`step`, screen pixels). */
function placed(marks: Mark[]) {
  const taken = new Map<string, number>()
  return marks.map((mark) => {
    const at = markAt(mark)
    const key = `${Math.round(at.x)},${Math.round(at.y)}`
    const stack = taken.get(key) ?? 0
    taken.set(key, stack + 1)
    return { mark, at, stack }
  })
}

/** A drag under way: where it started on the screen, and how far it went. */
type Drag = { x: number; y: number; dx: number; dy: number; moved: boolean }

/**
 * One marker: the frame's `CommentMarker` props, held where the kit puts it; a press first goes to
 * the thread's slide. `drop`, when given, makes the marker draggable: it is told how far it went,
 * in screen pixels.
 */
function Marker({ mark, style, small = false, drop }: { mark: Mark; style: CSSProperties; small?: boolean; drop?: (dx: number, dy: number) => void }): ReactNode {
  const { session, run } = useSlides()
  const comments = useFrameComments()
  const drag = useRef<Drag | null>(null)
  const dragged = useRef(false)
  const [offset, setOffset] = useState<{ dx: number; dy: number } | null>(null)
  const props = comments?.markerProps(mark.id)
  if (!props) return null
  const down = (event: PointerEvent<HTMLSpanElement>) => {
    event.stopPropagation()
    dragged.current = false
    if (!drop || event.button !== 0) return
    drag.current = { x: event.clientX, y: event.clientY, dx: 0, dy: 0, moved: false }
    event.currentTarget.setPointerCapture?.(event.pointerId)
  }
  const move = (event: PointerEvent<HTMLSpanElement>) => {
    const d = drag.current
    if (!d) return
    d.dx = event.clientX - d.x
    d.dy = event.clientY - d.y
    if (!d.moved && Math.hypot(d.dx, d.dy) > 3) d.moved = true
    if (d.moved) setOffset({ dx: d.dx, dy: d.dy })
  }
  const up = () => {
    const d = drag.current
    drag.current = null
    setOffset(null)
    if (d?.moved && drop) {
      dragged.current = true
      drop(d.dx, d.dy)
    }
  }
  const shown = offset ? { ...style, translate: `${offset.dx}px ${offset.dy}px` } : style
  return (
    <span
      className="slides-comment-marker"
      data-small={small}
      data-draggable={drop ? true : undefined}
      style={shown}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={() => {
        drag.current = null
        setOffset(null)
      }}
      // A drag is not a press: the click it ends with does not open the thread.
      onClickCapture={(event) => {
        if (!dragged.current) return
        dragged.current = false
        event.stopPropagation()
        event.preventDefault()
      }}
    >
      <CommentMarker
        {...props}
        onPress={(event) => {
          if (mark.slide != null && mark.slide !== session.state?.current) void run('slide.go', { index: mark.slide })
          props.onPress?.(event)
        }}
        testId={small ? `slides-comment-marker-thumb-${mark.id}` : props.testId}
      />
    </span>
  )
}

/** The current slide's markers over the canvas, placed by the canvas's view (`x`, `y`, `zoom`). */
export function CanvasMarkers({ view }: { view: { x: number; y: number; zoom: number } }) {
  const { session, run } = useSlides()
  const comments = useFrameComments()
  const current = session.state?.current ?? 0
  const marks = useMarks(current)
  const area = session.state?.area
  if (!area || !marks.length) return null
  const width = area.x1 - area.x0
  const height = area.y1 - area.y0
  // A thread at a point on its slide moves to where its marker is dropped, on the slide.
  const dropper = (mark: Mark, at: { x: number; y: number }) =>
    comments?.canComment && !mark.rect
      ? (dx: number, dy: number) => {
          const x = Math.round(Math.min(width, Math.max(0, at.x + dx / view.zoom)))
          const y = Math.round(Math.min(height, Math.max(0, at.y + dy / view.zoom)))
          void run('comment.move', { id: mark.id, anchor: { point: { x, y } } }).then(() => comments.refresh())
        }
      : undefined
  return (
    <div className="slides-comment-markers" data-testid="slides-comment-markers">
      {placed(marks).map(({ mark, at, stack }) => (
        <Marker
          key={mark.id}
          mark={mark}
          drop={dropper(mark, at)}
          style={{ left: (area.x0 + at.x - view.x) * view.zoom + stack * 26, top: (area.y0 + at.y - view.y) * view.zoom }}
        />
      ))}
    </div>
  )
}

/** A slide's markers over its thumbnail, placed in proportion to the slide. */
export function ThumbMarkers({ slide }: { slide: number }) {
  const { session } = useSlides()
  const marks = useMarks(slide)
  const area = session.state?.area
  if (!area || !marks.length) return null
  const width = area.x1 - area.x0
  const height = area.y1 - area.y0
  if (!(width > 0 && height > 0)) return null
  return (
    <>
      {placed(marks).map(({ mark, at, stack }) => (
        <Marker
          key={mark.id}
          mark={mark}
          small
          style={{ left: `calc(${Math.min(100, Math.max(0, (at.x / width) * 100))}% + ${stack * 12}px)`, top: `${Math.min(100, Math.max(0, (at.y / height) * 100))}%` }}
        />
      ))}
    </>
  )
}
