/**
 * The slide panel's pictures: each thumbnail is drawn
 * again only when its slide's picture changed. After a change the engine says, per slide, a stamp
 * of what its picture is drawn from (`slideStamps`: the slide, its layout, master and theme, its
 * number, the footers); only the slides whose stamp moved are drawn again: the current one first,
 * then those in view or near it, then the rest, with rests between slow ones (`thumbnailOrder.ts`).
 * Pictures are kept by slide id, so a slide moved keeps its picture at its new place. They are
 * sized for the display's pixel density within the bounds below. Only the normal view keeps
 * larger pictures when the sidebar shrinks, so opening it again costs no redraw.
 */
import { useEffect, useRef, useState, type RefObject } from 'react'
import type { KitEngine } from '@kition/base/editor'
import { inBackground } from './background'
import { nextThumbnail, restAfter } from './thumbnailOrder'

// Keep the original thumbnail raster size as a floor. On Linux WebKit, smaller
// bitmaps can leave pixels from another slide on the main canvas after scrolling.
const MIN_WIDTH = 176
/** A moment after a change, so a burst of keys draws once. */
const AFTER_MS = 120
/** The widest picture drawn, in pixels. */
const MOST_WIDTH = 960

export type Thumbnails = {
  /** The slides' ids in deck order, as the engine last said (moved at once by `reorder`). */
  ids: number[]
  /** Each slide's picture, by slide id. */
  images: Map<number, ImageData>
  /** How many pictures were drawn so far (the hand tests count them). */
  drawn: number
  /** The order the panel shows until the engine's next answer (a drop, before the move is back). */
  reorder: (ids: number[]) => void
  /** Asks the engine again (after a move that may have been refused). */
  refresh: () => void
}

/** The pixel width the thumbnails of `list` are shown at, in steps of 16 (a few pixels of resizing draws nothing again). */
function shownWidth(list: HTMLElement | null) {
  const frame = list?.querySelector<HTMLElement>('.slides-thumb-frame')
  if (!frame || !frame.clientWidth) return MIN_WIDTH
  const pixels = frame.clientWidth * (window.devicePixelRatio || 1)
  return Math.min(MOST_WIDTH, Math.max(MIN_WIDTH, Math.ceil(pixels / 16) * 16))
}

/** Pairs `[id, stamp, id, stamp, …]` as ids and stamps. */
function pairs(flat: ArrayLike<number> | null | undefined) {
  const ids: number[] = []
  const stamps: number[] = []
  for (let at = 0; flat && at + 1 < flat.length; at += 2) {
    ids.push(Number(flat[at]))
    stamps.push(Number(flat[at + 1]))
  }
  return { ids, stamps }
}

export function useThumbnails(
  doc: KitEngine | null, revision: number, count: number, current: number, list: RefObject<HTMLElement | null>,
  { active, reuseLarger }: { active: boolean; reuseLarger: boolean },
): Thumbnails {
  const [ids, setIds] = useState<number[]>([])
  const [images, setImages] = useState<Map<number, ImageData>>(() => new Map())
  const [width, setWidth] = useState(MIN_WIDTH)
  const [fonts, setFonts] = useState(0)
  const [drawn, setDrawn] = useState(0)
  /** What each slide's picture was drawn from: its stamp and width. */
  const made = useRef(new Map<number, { stamp: number; width: number }>())

  // The shown size, as the panel or the sorter is resized.
  useEffect(() => {
    const element = list.current
    if (!element || typeof ResizeObserver === 'undefined') return
    const measure = () => setWidth(shownWidth(element))
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [list, count])

  // The slides in the panel's view, and those one panel's height above and below it.
  const inView = useRef(new Set<number>())
  /** Ends the rest the drawing takes, when a slide comes into view. */
  const wake = useRef<() => void>(() => undefined)
  useEffect(() => {
    const element = list.current
    inView.current.clear()
    if (!element || !active || typeof IntersectionObserver === 'undefined') return
    const observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        const at = Number((entry.target as HTMLElement).dataset.index)
        if (entry.isIntersecting) inView.current.add(at)
        else inView.current.delete(at)
      }
      wake.current()
    }, { root: element, rootMargin: '100% 0px' })
    for (const row of element.querySelectorAll('.slides-slide')) observer.observe(row)
    return () => observer.disconnect()
  }, [list, count, active])

  // Fonts that came later change what text looks like: every picture is drawn again.
  useEffect(() => {
    if (!doc) return
    return doc.onResources(() => {
      made.current.clear()
      setFonts((value) => value + 1)
    })
  }, [doc])

  useEffect(() => {
    if (!doc || !count || !active) return
    let stale = false
    const timer = window.setTimeout(async () => {
      let flat: ArrayLike<number> | null = null
      try {
        flat = await doc.invoke<Uint32Array>('slideStamps')
      } catch {
        return
      }
      if (stale) return
      const now = pairs(flat)
      setIds((previous) => (previous.length === now.ids.length && previous.every((id, at) => id === now.ids[at]) ? previous : now.ids))
      for (const id of [...made.current.keys()]) if (!now.ids.includes(id)) made.current.delete(id)
      const left = now.ids.flatMap((id, at) => {
        const was = made.current.get(id)
        return was && was.stamp === now.stamps[at] && (was.width === width || (reuseLarger && was.width > width)) ? [] : [at]
      })
      let rest = 0
      while (!stale) {
        const next = nextThumbnail(left, current, inView.current)
        if (!next) return
        if (!next.inView && rest) {
          // The panel may be scrolled meanwhile: what to draw is asked again after the rest.
          await new Promise<void>((done) => {
            const over = window.setTimeout(done, rest)
            wake.current = () => {
              window.clearTimeout(over)
              done()
            }
          })
          rest = 0
          continue
        }
        const { at } = next
        left.splice(left.indexOf(at), 1)
        const id = now.ids[at]
        const stamp = now.stamps[at]
        if (id === undefined || stamp === undefined) continue
        try {
          const rgba = await inBackground(doc, async () => {
            if (stale) return null
            const began = performance.now()
            const drawn = await doc.invoke<Uint8Array>('renderSlide', at, width)
            rest = restAfter(performance.now() - began)
            return drawn
          })
          if (stale || !rgba) return
          const height = Math.round(rgba.length / 4 / width)
          if (!height) continue
          const image = new ImageData(new Uint8ClampedArray(rgba.buffer as ArrayBuffer, rgba.byteOffset, width * height * 4), width, height)
          made.current.set(id, { stamp, width })
          setImages((previous) => new Map(previous).set(id, image))
          setDrawn((value) => value + 1)
        } catch {
          // A slide that cannot be drawn keeps its last picture.
        }
      }
    }, AFTER_MS)
    return () => {
      stale = true
      window.clearTimeout(timer)
      wake.current()
    }
  }, [doc, revision, count, current, width, fonts, active, reuseLarger])

  return { ids, images, drawn, reorder: setIds, refresh: () => setFonts((value) => value + 1) }
}

/** A picture of a slide on a canvas (the slide panel's, the notes page's, a design idea's). */
export function Thumb({ image }: { image: ImageData | null }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    if (!image || !canvas.current) return
    canvas.current.width = image.width
    canvas.current.height = image.height
    canvas.current.getContext('2d')?.putImageData(image, 0, 0)
  }, [image])
  return <canvas ref={canvas} className="slides-thumb" width={MIN_WIDTH} height={Math.round((MIN_WIDTH * 9) / 16)} />
}
