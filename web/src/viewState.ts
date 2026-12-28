/**
 * Keeps the person's view of the slides with the host (`./slideView` says what is kept and how it
 * is read back): read once the slides open, written when the slide changes, a second after the
 * zoom stops changing, when the page goes away and after each save (`useKitSession`'s
 * `viewState`). A host without the capability `view-state` is not asked.
 */
import { useCallback, useEffect, useRef } from 'react'
import { readViewState, writeViewState, type HostConnection, type KitCanvasHandle, type KitViewState } from '@kition/base/editor'
import { VIEW_STATE_PAUSE_MS, keptSlide, parseViewState, type SlideViewState } from './slideView'

type Options = {
  host: HostConnection
  /** The open engine (a new one is a new document). */
  doc: unknown
  /** The slides, from the engine's `file.inspect` (each by its id, `slide:<n>`), and the place of the one shown. */
  slides: readonly { id: string }[]
  current: number
  /** The canvas's zoom now. */
  zoom: number
  /** Shows the slide at a place (`slide.go`: view state, no edit). */
  go: (index: number) => Promise<unknown>
  canvas: { current: KitCanvasHandle | null }
  /** The canvas's view from the first one it is placed with on; null before. */
  viewMemory: { current: unknown }
}

/** How many frames a slide view without a canvas (another mode) is waited for. */
const CANVAS_FRAMES = 120

/** Reads the kept view as the slides open and keeps the person's view as it changes. */
export function useSlideViewState({ host, doc, slides, current, zoom, go, canvas, viewMemory }: Options): { current: () => KitViewState | undefined } {
  const path = host.init.document.path
  const keeps = host.files.viewState !== undefined
  const latest = useRef({ slides, current, zoom, go })
  latest.current = { slides, current, zoom, go }
  // Ready once the kept view is read and put back (or could not be), per document.
  const ready = useRef<unknown>(null)
  const reading = useRef<unknown>(null)

  const known = slides.length > 0
  useEffect(() => {
    if (!keeps || !doc || !known || reading.current === doc) return
    reading.current = doc
    let live = true
    void (async () => {
      const kept = parseViewState((await readViewState(host.files, path).catch(() => null))?.state ?? null)
      const index = keptSlide(kept, latest.current.slides)
      if (live && index !== null && index !== latest.current.current) await latest.current.go(index).catch(() => undefined)
      if (live && kept?.zoom !== undefined) {
        // The canvas fits the slide once it knows its size, however late on a busy machine: the
        // zoom goes on after that, or it would be fitted over.
        for (let frame = 0; live && !viewMemory.current && (canvas.current || frame < CANVAS_FRAMES); frame += 1) await new Promise((done) => requestAnimationFrame(() => done(null)))
        if (live) canvas.current?.zoomTo(kept.zoom)
      }
      if (live) ready.current = doc
    })()
    return () => {
      live = false
      if (reading.current === doc) reading.current = null
    }
    // The slides are read once, as the document opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc, host, keeps, known, path])

  const state = useCallback((): KitViewState | undefined => {
    if (!doc || ready.current !== doc) return undefined
    const { slides, current, zoom } = latest.current
    const slide = slides[current]
    const kept: SlideViewState = { v: 1, ...(slide ? { slide: slide.id } : {}), index: current, zoom }
    return { state: kept }
  }, [doc])

  const written = useRef<string | null>(null)
  const write = useCallback(() => {
    const value = keeps ? state() : undefined
    if (!value) return
    const text = JSON.stringify(value.state)
    if (text === written.current) return
    written.current = text
    void writeViewState(host.files, path, value).catch(() => undefined)
  }, [host, keeps, path, state])

  // Another slide shown: written at once.
  useEffect(() => {
    write()
  }, [current, write])

  // The zoom: written once it rests.
  const timer = useRef<number | null>(null)
  useEffect(() => {
    if (!keeps) return
    if (timer.current !== null) window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      timer.current = null
      write()
    }, VIEW_STATE_PAUSE_MS)
  }, [keeps, zoom, write])

  // The page going away (closed, reloaded, hidden): written at once.
  useEffect(() => {
    const away = () => {
      if (timer.current !== null) window.clearTimeout(timer.current)
      timer.current = null
      write()
    }
    const hidden = () => {
      if (document.visibilityState === 'hidden') away()
    }
    window.addEventListener('pagehide', away)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', away)
      document.removeEventListener('visibilitychange', hidden)
      away()
    }
  }, [write])

  return { current: state }
}
