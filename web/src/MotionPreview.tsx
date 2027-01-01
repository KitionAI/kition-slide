import { useEffect, useRef, type CSSProperties } from 'react'
import type { RasterView } from '@kition/base/editor'
import { MotionSounds } from './motionSounds'
import { mainSteps, SlidePlayer, type Playback, type Played } from './slidePlayer'
import { useSlides } from './slides'
import type { PreviewRequest } from './useSlideView'

/** How long the last picture stays before the slide being edited is back. */
const HOLD_MS = 350
/** A preview asked for that long ago whose slide only now shows is let go. */
const LATE_MS = 4000

/** The slide's box in the canvas, as the canvas's view places it. */
export function placeOnCanvas(area: { x0: number; y0: number; x1: number; y1: number }, view: RasterView): CSSProperties {
  return { left: (area.x0 - view.x) * view.zoom, top: (area.y0 - view.y) * view.zoom, width: (area.x1 - area.x0) * view.zoom, height: (area.y1 - area.y0) * view.zoom }
}

/**
 * Plays on the canvas, over the slide, what the Transitions and Animations tabs, the animation pane
 * and the slide panel ask for (`view.play`): the slide coming in from the one before it, some of its
 * animations one after another without a click, or both, with their sounds. A press, a key, an
 * edit or another slide ends it; a sound longer than the pictures plays on without them, to its end
 * or the next press or key.
 */
export function MotionPreview({ at }: { at: RasterView }) {
  const { session, view } = useSlides()
  const request = view.preview
  const area = session.state?.area
  const current = session.state?.current
  if (!request || !area || !session.doc || request.slide !== current || view.showing) return null
  return <Playing key={request.id} request={request} style={placeOnCanvas(area, at)} width={(area.x1 - area.x0) * at.zoom} />
}

function Playing({ request, style, width }: { request: PreviewRequest; style: CSSProperties; width: number }) {
  const { session, view } = useSlides()
  const { doc } = session
  const { endPreview } = view
  const canvas = useRef<HTMLCanvasElement>(null)
  const revision = session.state?.contentRevision ?? 0
  /** What the slides were when it began: an edit after that ends it. */
  const began = useRef<number | null>(null)
  const full = useRef(Math.max(1, Math.round(width * Math.min(window.devicePixelRatio || 1, 2))))

  useEffect(() => {
    if (!doc || performance.now() - request.at > LATE_MS) {
      endPreview(request.id)
      return
    }
    let closed = false
    let hold = 0
    let started = false
    let over = false
    const end = () => !closed && endPreview(request.id)
    const sounds = new MotionSounds(doc)
    const player = new SlidePlayer(doc, () => canvas.current, Math.min(full.current, 3840), () => {
      window.clearTimeout(hold)
      if (started && !player.moving) hold = window.setTimeout(() => {
        over = true
        end()
      }, HOLD_MS)
    }, {
      sound: (id) => sounds.play(id),
      cue: (cue) => cue.sound !== undefined && sounds.play(cue.sound),
    })
    const play = async () => {
      began.current = await doc.invoke<number>('contentRevision')
      let from: Played | null = null
      if (request.transition && request.slide > 0) {
        const before = JSON.parse(await doc.invoke<string>('slidePlayback', request.slide - 1, 0)) as Playback
        from = { slide: request.slide - 1, done: mainSteps(before) }
      }
      const only = request.animations === 'all' ? await everyAnimation() : request.animations
      if (closed) return
      started = true
      await player.open(request.slide, { ...(request.transition ? { from } : {}), ...(only ? { only } : { still: true }) })
    }
    const everyAnimation = async () => (JSON.parse(await doc.invoke<string>('slideMotion', request.slide)) as { animations: unknown[] }).animations.map((_, at) => at)
    void play().catch(end)
    // Anything the person does next is done on the slide itself; Escape only ends the preview.
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault()
        event.stopPropagation()
      }
      end()
    }
    window.addEventListener('pointerdown', end, true)
    window.addEventListener('keydown', key, true)
    return () => {
      closed = true
      window.clearTimeout(hold)
      window.removeEventListener('pointerdown', end, true)
      window.removeEventListener('keydown', key, true)
      player.close()
      if (over) sounds.finish()
      else sounds.close()
    }
  }, [doc, endPreview, request])

  useEffect(() => {
    if (began.current !== null && revision > began.current) endPreview(request.id)
  }, [endPreview, request.id, revision])
  // The slide left: the preview does not begin again when the person comes back to it.
  useEffect(() => () => endPreview(request.id), [endPreview, request.id])

  return <canvas ref={canvas} className="slides-motion-preview" style={style} data-testid="slides-motion-preview" />
}
