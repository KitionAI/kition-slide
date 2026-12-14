import { useCallback, useEffect, useRef, useState } from 'react'
import type { KitEditor } from '@kition/sdk/editor'
import type { KitCommentAnchor, KitShownThread } from '@kition/sdk/protocol'
import type { SlidesInfo } from './slides'
import type { useSlideView } from './useSlideView'

type Point = { x: number; y: number }
type Placement = {
  found: boolean
  slide: number | null
  slideId?: number
  frame: (Point & { width: number; height: number }) | null
  point: Point | null
}

/** Older SDKs only support comment anchors. They keep the file's normal editing policy. */
export function hostOwnsComments(host: KitEditor['host']) {
  return 'hostComments' in host && host.hostComments === true
}

/** Anchor queries read slide units from the document, even in a viewer without a replica. */
export function useHostComments(editor: KitEditor, state: SlidesInfo | null, view: ReturnType<typeof useSlideView>) {
  const { host, query, session, run, t, report } = editor
  const active = hostOwnsComments(host)
  const canCreate = active && host.hasService('comment.create') && editor.enabled('comment.add')
  const [marks, setMarks] = useState<(Placement & { id: string })[]>([])
  const [reveal, setReveal] = useState<{ slide: number; threadId?: string } | null>(null)
  const [picking, setPicking] = useState(false)
  const { setMode, endShow } = view
  const { doc, inOrder } = session
  // The first reveal can arrive while the editor populates its command catalog.
  const navigate = useRef(run)
  navigate.current = run
  const place = useCallback(async (anchors: KitCommentAnchor[]) =>
    (await query<Placement[]>('comment.place', { space: 'document', anchors })) ?? [], [query])

  useEffect(() => {
    if (!active) return
    host.locateComments(async (anchors) => {
      const placed = await place(anchors)
      return anchors.map((_, i) => placed[i]?.found === true)
    })
  }, [active, host, place])

  // The frame owns the subscription. Place its open threads once for the canvas and all thumbnails.
  const ready = active && !!doc && editor.byId.has('comment.place')
  const gesture = session.change.gesture === true
  const placeThreads = useCallback((threads: readonly KitShownThread[]) => {
    if (!ready || gesture) return
    const open = threads.filter((thread) => !thread.resolved)
    if (!open.length) {
      setMarks([])
      return
    }
    let stale = false
    void place(open.map((thread) => thread.anchor)).then((placed) => {
      if (!stale) setMarks(open.flatMap(({ id }, i) => placed[i]?.found ? [{ id, ...placed[i] }] : []))
    })
    return () => { stale = true }
  }, [ready, doc, state?.contentRevision, gesture, place])

  useEffect(() => {
    if (!active || !('onRevealComment' in host) || typeof host.onRevealComment !== 'function') return
    let visit = 0
    const remove = host.onRevealComment(async (anchor: KitCommentAnchor, threadId?: string) => {
      const request = ++visit
      const [at] = await place([anchor])
      if (request !== visit || !at?.found || at.slide == null) return false
      // Reordering the deck while the reply is in flight must not send a shape's thread
      // to the former index. Page and point anchors deliberately remain positional.
      const target = at.slideId === undefined ? { index: at.slide } : { id: at.slideId }
      if (await navigate.current('slide.go', target) == null || request !== visit) return false
      const [current] = at.slideId === undefined ? [at] : await place([anchor])
      if (request !== visit || !current?.found || current.slide == null || current.slideId !== at.slideId) return false
      endShow()
      setMode('normal')
      setReveal({ slide: current.slide, threadId })
      return true
    })
    return () => { visit++; remove() }
  }, [active, host, place, endShow, setMode])

  // A pick is valid only while a slide is visible. Keep cancellation above the canvas:
  // switching to the sorter or notes view unmounts the canvas before effects run.
  const canPick = canCreate && !!state?.area && state.target.kind === 'slides' &&
    !view.showing && (view.mode === 'normal' || view.mode === 'outline')
  const pending = useRef(false)
  const endPicking = useCallback(() => {
    if (!pending.current) return false
    pending.current = false
    setPicking(false)
    if ('endCommentPicking' in host && typeof host.endCommentPicking === 'function') host.endCommentPicking()
    return true
  }, [host])
  useEffect(() => {
    if (!canCreate || !('onCommentPicking' in host) || typeof host.onCommentPicking !== 'function') return
    return host.onCommentPicking((on: boolean) => {
      if (on && !canPick) return false
      pending.current = on
      setPicking(on)
      return true
    })
  }, [canCreate, canPick, host])
  useEffect(() => {
    if (!picking) return
    if (!canPick) {
      endPicking()
      return
    }
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing) return
      event.preventDefault()
      event.stopPropagation()
      endPicking()
    }
    window.addEventListener('keydown', cancel, true)
    return () => window.removeEventListener('keydown', cancel, true)
  }, [picking, canPick, endPicking])

  const anchorAt = useCallback((point?: Point) => inOrder(async () => {
    const anchor = await query<KitCommentAnchor>('comment.anchor', { space: 'document', ...point })
    if (!anchor) return null
    const label = t(anchor.field === 'shape' ? 'comments.onShape' : 'comments.onSlide', { slide: Number(anchor.page) + 1 })
    return { ...anchor, label }
  }), [inOrder, query, t])

  const pick = async (point?: Point, position?: Point) => {
    if (!canPick || !endPicking()) return
    const anchor = await anchorAt(point)
    if (!anchor) return
    try {
      await host.service('comment.create', { anchor, ...(position && { position }) })
    } catch (error) {
      const refusal = error as { data?: { reason?: string }; reason?: string } | null
      if ((refusal?.data?.reason ?? refusal?.reason) !== 'cancelled') report(t('commandFailed'), error)
    }
  }
  return { active, canCreate, marks, placeThreads, picking: picking && canPick, endPicking, anchorAt, pick, reveal }
}
