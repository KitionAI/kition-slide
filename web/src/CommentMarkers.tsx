import type { CSSProperties, ReactNode } from 'react'
import { CommentMarker, useFrameComments } from '@kition/sdk/editor'
import { useSlides } from './slides'

/**
 * The markers of comment threads (KitCommon CM-C8): Tessera's `CommentMarker`, a pin, at the
 * thread's shape's top-right corner, at the point it was left at, or at the slide's corner. The
 * threads are the slide file's (`comment.list`, through the editor frame) and those a host keeps
 * (Kit UI protocol 2.6 section 7k), whose anchors `comment.place` finds on their slide now. A press
 * opens the thread: the frame's panel for the file's, the host's for its own
 * (`comments/activated`, the editor's panel stays as it is).
 */

type Box = { x: number; y: number; width: number; height: number }
/** A thread to mark: its id, its slide (an index from 0), and its shape's box or its point, in slide points. */
type Mark = { id: string; slide: number | null; rect: Box | null; point: { x: number; y: number } | null; resolved: boolean; host: boolean }

/** The threads to mark: the file's open ones, then the host's. */
function useMarks(): Mark[] {
  const { hostMarks } = useSlides()
  const comments = useFrameComments()
  const own = (comments?.threads ?? [])
    .filter((thread) => !thread.resolved)
    .map((thread): Mark => {
      const anchor = thread.anchor as { page?: string; point?: { x: number; y: number }; box?: Box }
      const slide = anchor.page !== undefined && anchor.page !== '' && Number.isInteger(Number(anchor.page)) ? Number(anchor.page) : null
      return { id: thread.id, slide, rect: anchor.box ?? null, point: anchor.point ?? null, resolved: false, host: false }
    })
  return [...own, ...hostMarks.map((mark) => ({ id: mark.id, slide: mark.slide, rect: mark.rect, point: mark.point, resolved: mark.resolved, host: true }))]
}

/** Where a thread's marker goes on its slide, in slide points. */
function markAt(mark: Mark) {
  if (mark.rect) return { x: mark.rect.x + mark.rect.width, y: mark.rect.y }
  if (mark.point) return mark.point
  return { x: 0, y: 0 }
}

/** The slide's marks with where each goes, a mark that falls on another's moved along (`step`, screen pixels). */
function placed(marks: Mark[], slide: number) {
  const taken = new Map<string, number>()
  return marks
    .filter((mark) => mark.slide === slide)
    .map((mark) => {
      const at = markAt(mark)
      const key = `${Math.round(at.x)},${Math.round(at.y)}`
      const stack = taken.get(key) ?? 0
      taken.set(key, stack + 1)
      return { mark, at, stack }
    })
}

/** One marker: the frame's `CommentMarker` props, held where the kit puts it; a press first goes to the thread's slide. */
function Marker({ mark, style, small = false }: { mark: Mark; style: CSSProperties; small?: boolean }): ReactNode {
  const { session, run } = useSlides()
  const comments = useFrameComments()
  const props = comments?.markerProps(mark.id)
  if (!props) return null
  return (
    <span className="slides-comment-marker" data-small={small} style={style} onPointerDown={(event) => event.stopPropagation()}>
      <CommentMarker
        {...props}
        onPress={(event) => {
          if (mark.slide != null && mark.slide !== session.state?.current) void run('slide.go', { index: mark.slide })
          // A host's thread opens in the host (`comments/activated`), not in the editor's panel.
          if (mark.host) comments?.select(mark.id)
          else props.onPress?.(event)
        }}
        testId={small ? `slides-comment-marker-thumb-${mark.id}` : props.testId}
      />
    </span>
  )
}

/** The current slide's markers over the canvas, placed by the canvas's view (`x`, `y`, `zoom`). */
export function CanvasMarkers({ view }: { view: { x: number; y: number; zoom: number } }) {
  const { session } = useSlides()
  const marks = useMarks()
  const area = session.state?.area
  const current = session.state?.current ?? 0
  if (!area || !marks.length) return null
  return (
    <div className="slides-comment-markers" data-testid="slides-comment-markers">
      {placed(marks, current).map(({ mark, at, stack }) => (
        <Marker key={mark.id} mark={mark} style={{ left: (area.x0 + at.x - view.x) * view.zoom + stack * 26, top: (area.y0 + at.y - view.y) * view.zoom }} />
      ))}
    </div>
  )
}

/** A slide's markers over its thumbnail, placed in proportion to the slide. */
export function ThumbMarkers({ slide }: { slide: number }) {
  const { session } = useSlides()
  const marks = useMarks()
  const area = session.state?.area
  if (!area || !marks.length) return null
  const width = area.x1 - area.x0
  const height = area.y1 - area.y0
  if (!(width > 0 && height > 0)) return null
  return (
    <>
      {placed(marks, slide).map(({ mark, at, stack }) => (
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
