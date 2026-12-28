/** What keeps a presentation of several hundred MB as quick to edit as a small one. */
import { useEffect, useMemo, useRef, useState } from 'react'
import type { KitEngine } from '@kition/base/editor'
import { inBackground } from './background'
import { saveDelay } from './saveDelay'

/** Bytes the engine hashes in one request: less than a tenth of a second of its time. */
const HASHED_AT_ONCE = 32 << 20
/** After the slides opened: the first slide shows first. */
const AFTER_MS = 300

/**
 * Has the engine work out the names (SHA-256) of the slides' media a little at a time once they are
 * open. The first change needs them all, and a person's first key waited seconds for them.
 */
export function useMediaHashes(doc: KitEngine | null) {
  useEffect(() => {
    if (!doc) return
    let gone = false
    const timer = window.setTimeout(async () => {
      const step = async () => !gone && (await doc.invoke<boolean>('hashMedia', HASHED_AT_ONCE).catch(() => false))
      while (await inBackground(doc, step));
    }, AFTER_MS)
    return () => {
      gone = true
      window.clearTimeout(timer)
    }
  }, [doc])
}

/** After a slide change: a person going through the slides quickly is not kept waiting. */
const SETTLED_MS = 150

/**
 * Has the engine decode the large pictures of the slide after the current one, in the direction the
 * person goes, so that the next step shows at once (the engine's `prepareSlide`).
 */
export function useNextSlides(doc: KitEngine | null, current: number, count: number) {
  const last = useRef(current)
  useEffect(() => {
    if (!doc) return
    const next = current < last.current ? current - 1 : current + 1
    last.current = current
    if (next < 0 || next >= count) return
    let gone = false
    const timer = window.setTimeout(() => {
      void inBackground(doc, async () => (gone ? 0 : doc.invoke<number>('prepareSlide', next).catch(() => 0)))
    }, SETTLED_MS)
    return () => {
      gone = true
      window.clearTimeout(timer)
    }
  }, [doc, current, count])
}

/** Autosave's options: a wait that follows how long the last save took (`saveDelay.ts`). */
export function useSaveDelay(saving: boolean) {
  const [took, setTook] = useState<number | null>(null)
  const began = useRef<number | null>(null)
  useEffect(() => {
    if (saving) began.current = performance.now()
    else if (began.current !== null) {
      setTook(performance.now() - began.current)
      began.current = null
    }
  }, [saving])
  const delayMs = saveDelay(took)
  return useMemo(() => ({ delayMs }), [delayMs])
}
