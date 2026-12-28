import { useEffect, useRef, useState, type CSSProperties, type PointerEvent, type ReactNode } from 'react'
import { CommentMarker, useFrameComments, type CommentAnchor, type CommentThreadData } from '@kition/base/editor'
import { useSlides } from './slides'

/**
 * The marks of comment threads (KitCommon CM-C8), with Tessera's `CommentMarker`:
 *
 * - a thread on words: those words tinted on the slide, exactly them, with a flag at their end,
 *   the rectangles of the slide's own layout of the text (the engine's `commentTextPlaces`), over
 *   the slide whether its text is being edited or not; the tint lets presses through to the text,
 *   the flag opens the thread beside it;
 * - a thread on a shape: a pin at the shape's top-right corner; at a point: a pin there; on the
 *   slide: a pin at its corner. A thread at a point is dragged to another point (`comment.move`); a
 *   thread on a shape or on words stays with them.
 *
 * A resolved thread is not marked, except while it is the one selected in the panel. The thread
 * selected (in the panel, or by its mark) is marked stronger. While a new comment is
 * written, the words it will be on stay tinted (rule H4). The threads are the slides' own
 * (`comment.list`, through the editor frame); a press on a mark first goes to the thread's slide.
 */

type Box = { x: number; y: number; width: number; height: number }
/** A thread to mark: its id, its slide's id, its anchor, and its shape's frame or its point, in slide points. */
type Mark = { id: string; slide: string; anchor: CommentAnchor; rect: Box | null; point: { x: number; y: number } | null }

/**
 * The threads of a `comment.list` answer to mark, by their slide's id: the open ones, and a resolved one only
 * while it is the thread selected (in the panel); made once per answer and selection (the
 * thumbnails share it).
 */
const bySlide = new WeakMap<readonly CommentThreadData[], { selected: string | null; marks: Map<string, Mark[]> }>()
function marksBySlide(threads: readonly CommentThreadData[], selected: string | null): Map<string, Mark[]> {
  const made = bySlide.get(threads)
  if (made && made.selected === selected) return made.marks
  const out = new Map<string, Mark[]>()
  for (const thread of threads) {
    if (thread.resolved && thread.id !== selected) continue
    const anchor = thread.anchor as CommentAnchor & { point?: { x: number; y: number }; frame?: Box }
    const slide = anchor.page
    if (!slide) continue
    const list = out.get(slide) ?? []
    list.push({ id: thread.id, slide, anchor, rect: anchor.frame ?? null, point: anchor.point ?? null })
    out.set(slide, list)
  }
  bySlide.set(threads, { selected, marks: out })
  return out
}

/** The marks of the slide at `index`. */
function useMarks(index: number): Mark[] {
  const { session } = useSlides()
  const comments = useFrameComments()
  const slide = session.state?.slideIds[index]
  if (!comments || !slide) return []
  return marksBySlide(comments.threads, comments.selected).get(slide) ?? []
}

/** Where a thread's pin goes on its slide, in slide points. */
function markAt(mark: Mark) {
  if (mark.rect) return { x: mark.rect.x + mark.rect.width, y: mark.rect.y }
  if (mark.point) return mark.point
  return { x: 0, y: 0 }
}

/** The slide's pins with where each goes, a pin that falls on another's moved along (`stack`, a step each). */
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

/**
 * Where the words of each of `anchors` are on the slide shown, in slide points (a rectangle per
 * line; none for an anchor on no words there), asked of the engine again when the slides change.
 */
function useTextPlaces(anchors: readonly CommentAnchor[]): Box[][] {
  const { session } = useSlides()
  const doc = session.doc
  const revision = session.change.revision
  const current = session.state?.current
  const gesture = session.change.gesture === true
  const key = JSON.stringify(anchors.map((anchor) => (anchor.range ? { ids: anchor.ids, page: anchor.page, range: anchor.range } : null)))
  const [places, setPlaces] = useState<{ key: string; boxes: Box[][] }>({ key: '[]', boxes: [] })
  useEffect(() => {
    if (!doc || gesture) return undefined
    const wanted = JSON.parse(key) as Array<CommentAnchor | null>
    if (!wanted.some(Boolean)) {
      setPlaces((was) => (was.key === key ? was : { key, boxes: wanted.map(() => []) }))
      return undefined
    }
    let stale = false
    void doc
      .invoke<string>('commentTextPlaces', JSON.stringify(wanted.map((anchor) => anchor ?? {})))
      .then((raw) => {
        if (!stale) setPlaces({ key, boxes: JSON.parse(raw) as Box[][] })
      })
      .catch(() => undefined)
    return () => {
      stale = true
    }
  }, [doc, key, revision, current, gesture])
  return places.key === key ? places.boxes : anchors.map(() => [])
}

/** A drag under way: where it started on the screen, and how far it went. */
type Drag = { x: number; y: number; dx: number; dy: number; moved: boolean }

/**
 * One pin: the frame's `CommentMarker` props, held where the kit puts it; a press first goes to
 * the thread's slide. `drop`, when given, makes the pin draggable: it is told how far it went, in
 * screen pixels.
 */
function Marker({ mark, style, small = false, drop }: { mark: Mark; style: CSSProperties; small?: boolean; drop?: (dx: number, dy: number) => void }): ReactNode {
  const { session, run } = useSlides()
  const comments = useFrameComments()
  const drag = useRef<Drag | null>(null)
  const dragged = useRef(false)
  const [offset, setOffset] = useState<{ dx: number; dy: number } | null>(null)
  const props = comments?.markerProps(mark.id, { variant: 'pin' })
  if (!props) return null
  // The drag is followed on the window, not by holding the pointer on the pin: a held pointer
  // would make a plain press's click land on the holder, and the pin would not open its thread.
  const down = (event: PointerEvent<HTMLSpanElement>) => {
    event.stopPropagation()
    dragged.current = false
    if (!drop || event.button !== 0) return
    const d: Drag = { x: event.clientX, y: event.clientY, dx: 0, dy: 0, moved: false }
    drag.current = d
    const move = (moved: globalThis.PointerEvent) => {
      if (drag.current !== d) return
      d.dx = moved.clientX - d.x
      d.dy = moved.clientY - d.y
      if (!d.moved && Math.hypot(d.dx, d.dy) > 3) d.moved = true
      if (d.moved) setOffset({ dx: d.dx, dy: d.dy })
    }
    const end = (ended: globalThis.PointerEvent) => {
      window.removeEventListener('pointermove', move, true)
      window.removeEventListener('pointerup', end, true)
      window.removeEventListener('pointercancel', end, true)
      if (drag.current !== d) return
      drag.current = null
      setOffset(null)
      if (ended.type === 'pointerup' && d.moved && drop) {
        dragged.current = true
        drop(d.dx, d.dy)
      }
    }
    window.addEventListener('pointermove', move, true)
    window.addEventListener('pointerup', end, true)
    window.addEventListener('pointercancel', end, true)
  }
  const shown = offset ? { ...style, translate: `${offset.dx}px ${offset.dy}px` } : style
  return (
    <span
      className="slides-comment-marker"
      data-small={small}
      data-draggable={drop ? true : undefined}
      style={shown}
      onPointerDown={down}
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
          const index = session.state?.slideIds.indexOf(mark.slide) ?? -1
          if (index >= 0 && index !== session.state?.current) void run('slide.go', { index })
          props.onPress?.(event)
        }}
        testId={small ? `slides-comment-marker-thumb-${mark.id}` : props.testId}
      />
    </span>
  )
}

/**
 * A thread's words tinted on the slide (`rects`, in the marks' box), its flag at the end of their
 * first line, so the thread it opens beside itself leaves the words in view; the flag of a thread
 * on words another thread starts at too is moved along (`stack`, a step each).
 */
function Words({ mark, rects, stack }: { mark: Mark; rects: Box[]; stack: number }): ReactNode {
  const comments = useFrameComments()
  const style = { position: 'absolute', left: 0, top: 0, '--slides-comment-stack': stack, '--slides-comment-end': `${rects[0]?.width ?? 0}px` } as CSSProperties
  const props = comments?.markerProps(mark.id, { variant: 'range', rects, style })
  if (!props) return null
  return <CommentMarker {...props} />
}

/** The current slide's marks over the canvas, placed by the canvas's view (`x`, `y`, `zoom`). */
export function CanvasMarkers({ view }: { view: { x: number; y: number; zoom: number } }) {
  const { session, run } = useSlides()
  const comments = useFrameComments()
  const current = session.state?.current ?? 0
  const marks = useMarks(current)
  // The words a comment being written will be on (the place fixed when New Comment was pressed).
  const writing = comments?.panelProps.newThread ?? null
  const pending = writing?.range && writing.page === session.state?.currentId ? ({ ...writing, ids: writing.ids ? [...writing.ids] : undefined } as CommentAnchor) : null
  const places = useTextPlaces([...marks.map((mark) => mark.anchor), ...(pending ? [pending] : [])])
  const area = session.state?.area
  if (!area || (!marks.length && !pending)) return null
  const width = area.x1 - area.x0
  const height = area.y1 - area.y0
  const onScreen = (box: Box): Box => ({ x: (area.x0 + box.x - view.x) * view.zoom, y: (area.y0 + box.y - view.y) * view.zoom, width: box.width * view.zoom, height: box.height * view.zoom })
  // A thread at a point on its slide moves to where its pin is dropped, on the slide.
  const dropper = (mark: Mark, at: { x: number; y: number }) =>
    comments?.canComment && !mark.rect
      ? (dx: number, dy: number) => {
          const x = Math.round(Math.min(width, Math.max(0, at.x + dx / view.zoom)))
          const y = Math.round(Math.min(height, Math.max(0, at.y + dy / view.zoom)))
          void run('comment.move', { id: mark.id, anchor: { point: { x, y } } }).then(() => comments.refresh())
        }
      : undefined
  // A thread on words that are on the slide is marked on them; the others by a pin.
  const starts = new Map<string, number>()
  const words = marks
    .map((mark, index) => ({ mark, rects: (places[index] ?? []).map(onScreen) }))
    .filter((entry) => entry.mark.anchor.range && entry.rects.length)
    .map((entry) => {
      const key = `${Math.round(entry.rects[0].x)},${Math.round(entry.rects[0].y)}`
      const stack = starts.get(key) ?? 0
      starts.set(key, stack + 1)
      return { ...entry, stack }
    })
  const onWords = new Set(words.map((entry) => entry.mark.id))
  const pins = marks.filter((mark) => !onWords.has(mark.id))
  const pendingRects = pending ? (places[marks.length] ?? []).map(onScreen) : []
  return (
    <div className="slides-comment-markers" data-testid="slides-comment-markers">
      <div className="slides-comment-words">
        {pendingRects.map((box, index) => (
          <span key={`pending-${index}`} className="slides-comment-pending" style={{ left: box.x, top: box.y, width: box.width, height: box.height }} data-testid={`slides-comment-pending-rect-${index}`} />
        ))}
        {words.map(({ mark, rects, stack }) => <Words key={mark.id} mark={mark} rects={rects} stack={stack} />)}
      </div>
      {placed(pins).map(({ mark, at, stack }) => (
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

/** A slide's marks over its thumbnail, a pin each, placed in proportion to the slide. */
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
