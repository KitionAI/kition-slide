import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent, type PointerEvent, type RefObject } from 'react'
import { SlideCollaboration } from './Collaboration'
import { KitDocumentCanvas, isMac, useKitTools, useReadOnly, type KitCanvasHandle, type KitChange, type RasterDecoration, type RasterView } from '@kition/sdk/editor'
import { useSlides } from './slides'
import { CanvasMarkers } from './CommentMarkers'
import { CanvasScrollbars, createViewStore } from './CanvasScrollbars'
import { slideScrollArea } from './useSlideWheel'
import { CARET_BLINK_MS, isCaretShown, setCaretShown } from './handles'
import { useInputMethod } from './inputMethod'
import { useFileDrop } from './clipboard'
import type { OpenMenu } from './ContextMenu'
import type { ContextTarget } from './contextMenus'
import { gridStep } from './gridSettings'
import { useGestureModifiers } from './gestureModifiers'
import { MiniToolbar, useFloatingBar } from './MiniToolbar'

/**
 * Whether the canvas draws itself again for `change` (kit-editor's canvas repaints what its damage
 * names): not for the empty area, nor for an area off the document (the binding's way of saying an
 * event changed no pixel, `bindings/wasm` `NO_PIXELS`), nor for one outside the view.
 */
function repaints(change: KitChange, shown: { x: number; y: number; zoom: number; width: number; height: number } | null) {
  const damage = change.damage
  if (!damage) return true
  if (damage.x1 <= damage.x0 || damage.y1 <= damage.y0 || damage.x1 <= 0 || damage.y1 <= 0) return false
  if (!shown || !(shown.zoom > 0)) return true
  const x1 = shown.x + shown.width / shown.zoom
  const y1 = shown.y + shown.height / shown.zoom
  return damage.x0 < x1 && damage.x1 > shown.x && damage.y0 < y1 && damage.y1 > shown.y
}

/** Whether two lists hold the same items, each the same object or value. */
const sameItems = (a: readonly unknown[], b: readonly unknown[]) => a.length === b.length && a.every((item, index) => Object.is(item, b[index]))

export function SlideCanvas({ canvas, viewMemory, onZoom, onMenu, overlays }: { canvas: RefObject<KitCanvasHandle | null>; viewMemory: RefObject<RasterView | null>; onZoom: (zoom: number) => void; onMenu: (menu: OpenMenu) => void; overlays: RasterDecoration | null }) {
  const { host, session, view, peers, commentPoint, runWhenEnabled, contextMenu, hostComments, t } = useSlides()
  const tools = useKitTools()
  const [position, setShownPosition] = useState<RasterView>({ x: 0, y: 0, zoom: 1 })
  // The canvas reports its view after every frame it draws: only a moved one is news.
  const setPosition = useCallback((next: RasterView) => setShownPosition((was) => (was.x === next.x && was.y === next.y && was.zoom === next.zoom ? was : next)), [])
  const area = session.state?.area
  // An enlarged slide scrolls only a margin past its edges, by a drag as by the wheel; the scrollbars follow the view.
  const views = useMemo(createViewStore, [])
  const panBounds = useMemo(() => slideScrollArea(area, position.zoom), [area?.x0, area?.y0, area?.x1, area?.y1, position.zoom])
  // The caret blinks while text is edited: each beat draws the overlays again over
  // the slide already drawn. It shows at once after every answer of the tool (a key, a click).
  const editing = session.state?.editingText === true
  // An input method composes in the text at the caret, its candidate window under the caret's line.
  const inputMethod = useInputMethod({
    doc: session.doc,
    inOrder: session.inOrder,
    canvas,
    refresh: () => tools?.refresh(),
    typing: editing || tools?.wantsText === true,
    // While text is edited every answer may move the caret; else only a change of the selection.
    answer: editing ? overlays : session.state,
    held: session.change.gesture === true,
  })
  // Picture files dropped on the slide are inserted where they land.
  const region = useRef<HTMLDivElement>(null)
  const dropping = useFileDrop(region)
  // A modifier pressed or let go during a drag counts at once.
  useGestureModifiers(region)
  // The floating toolbars over selected words and over several objects; they only edit, so a
  // read-only document has none.
  const floating = useFloatingBar(region, position)
  const readOnly = useReadOnly()
  /** A canvas point on the page, as the view shows it now. */
  const toClient = (x: number, y: number) => {
    const box = region.current?.querySelector('.kui-canvas-surface')?.getBoundingClientRect()
    return box ? { x: box.left + (x - position.x) * position.zoom, y: box.top + (y - position.y) * position.zoom } : null
  }
  const [beat, setBeat] = useState(0)
  useEffect(() => {
    setCaretShown(true)
    if (!editing) return
    const timer = window.setInterval(() => {
      setCaretShown(!isCaretShown())
      setBeat((beat) => beat + 1)
    }, CARET_BLINK_MS)
    return () => {
      window.clearInterval(timer)
      setCaretShown(true)
    }
  }, [editing, overlays])
  // What is drawn over the slide: the engine's overlays (selection, handles, caret, guides), the
  // gridlines and drawing guides, other people's selections. One drawing reads
  // the latest of them when the canvas draws (one redraw per pointer move). It is
  // a new drawing, which the canvas draws at once, only when something it shows changed and the
  // canvas is not about to draw anyway: an answer that changed the slide's pixels draws them, with
  // these over them, when they come back from the engine.
  const shown = { overlays, area, view, inputMethod }
  const drawing = useRef(shown)
  drawing.current = shown
  const seenChange = useRef(session.change)
  const coming = session.change !== seenChange.current && repaints(session.change, canvas.current?.view() ?? null)
  seenChange.current = session.change
  const showing = [overlays, area?.x0, area?.y0, area?.x1, area?.y1, view.gridlines, view.guides, view.grid.gridSpacing, beat]
  const shownBefore = useRef<unknown[]>([])
  const drawings = useRef(0)
  if (!sameItems(showing, shownBefore.current)) {
    shownBefore.current = showing
    if (!coming) drawings.current += 1
  }
  const drawn = drawings.current
  const decorate = useMemo<RasterDecoration>(() => (context, toScreen, raster) => {
    const { overlays: engine, area, view, inputMethod } = drawing.current
    // The engine's overlays first, as kit-editor's canvas draws them under a kit's decoration.
    engine?.(context, toScreen, raster)
    if (area) {
      const a = toScreen(area.x0, area.y0), b = toScreen(area.x1, area.y1)
      context.save(); context.beginPath(); context.rect(a.x, a.y, b.x - a.x, b.y - a.y); context.clip()
      context.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue('--kit-text-muted')
      context.lineWidth = 0.5
      // The gridlines at the spacing objects snap to (every few of them when they would crowd).
      const step = view.gridlines ? gridStep(view.grid.gridSpacing, (b.x - a.x) / Math.max(1, area.x1 - area.x0)) : 0
      if (step > 0) {
        context.globalAlpha = 0.3; context.beginPath()
        for (let x = area.x0 + step; x < area.x1; x += step) { const p = toScreen(x, area.y0); context.moveTo(p.x, a.y); context.lineTo(p.x, b.y) }
        for (let y = area.y0 + step; y < area.y1; y += step) { const p = toScreen(area.x0, y); context.moveTo(a.x, p.y); context.lineTo(b.x, p.y) }
        context.stroke()
      }
      if (view.guides) {
        context.globalAlpha = 0.65; context.setLineDash([5, 5])
        const p = toScreen((area.x0 + area.x1) / 2, (area.y0 + area.y1) / 2)
        context.beginPath(); context.moveTo(p.x, a.y); context.lineTo(p.x, b.y); context.moveTo(a.x, p.y); context.lineTo(b.x, p.y); context.stroke()
      }
      context.restore()
    }
    // The shapes other people selected, outlined in their colors with their names (Kit UI protocol UI-P2).
    // The text sink follows the caret as this frame draws it (the view may have moved).
    inputMethod.place(toScreen)
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new drawing only when `drawn` moves
  }, [drawn])
  const ruler = (axis: 'x' | 'y') => {
    if (!area) return null
    const start = axis === 'x' ? area.x0 : area.y0, end = axis === 'x' ? area.x1 : area.y1
    return <div className={`slides-ruler slides-ruler-${axis}`} data-testid={`slides-ruler-${axis}`}>
      {Array.from({ length: Math.ceil((end - start) / 36) + 1 }, (_, index) => <span key={index} style={{ [axis === 'x' ? 'left' : 'top']: (start + index * 36 - position[axis]) * position.zoom }}>{index % 2 === 0 ? index / 2 : ''}</span>)}
    </div>
  }
  // A pick takes one click, or Enter for the current selection. The overlay keeps that gesture
  // out of the editing tool, so it cannot change the selection or move a shape.
  const { picking, reveal } = hostComments
  const shownReveal = useRef<typeof reveal>(null)
  useEffect(() => {
    if (reveal && shownReveal.current !== reveal && reveal.slide === session.state?.current && area && canvas.current) {
      canvas.current.show(area)
      shownReveal.current = reveal
    }
  }, [reveal, session.state?.current, area, canvas])
  const pick = async (event: MouseEvent<HTMLButtonElement>) => {
    if (!area) return
    const box = event.currentTarget.getBoundingClientRect()
    const at = event.detail ? { x: event.clientX, y: event.clientY } : undefined
    const point = at && { x: (at.x - box.left) / position.zoom, y: (at.y - box.top) / position.zoom }
    await hostComments.pick(point, at)
  }
  // Where the person presses on the slide: a comment with nothing selected goes there.
  const remember = (event: { target: EventTarget; clientX: number; clientY: number }) => {
    const surface = event.target
    if (!area || !(surface instanceof HTMLCanvasElement) || !surface.classList.contains('kui-canvas-surface')) return
    const box = surface.getBoundingClientRect()
    const x = (event.clientX - box.left) / position.zoom + position.x - area.x0
    const y = (event.clientY - box.top) / position.zoom + position.y - area.y0
    const inside = x >= 0 && y >= 0 && x <= area.x1 - area.x0 && y <= area.y1 - area.y0
    commentPoint.current = inside ? { slide: session.state?.current ?? 0, x, y } : null
  }
  const pressed = (event: PointerEvent) => {
    // Ctrl+click on the Mac is a right-click (its context menu follows): no press of the tool.
    if (isMac() && event.button === 0 && event.ctrlKey && !event.metaKey && onSurface(event.target)) {
      event.stopPropagation()
      return
    }
    remember(event)
  }
  // The context menu: the canvas gives the tool no right-click,
  // so the engine is asked here, in the input order, what it is for (the object pressed becomes
  // the selection there, the text being edited keeps its caret); then the menu opens at the
  // pointer. With no point (Shift+F10) the selection stays and the menu opens at it.
  const latest = useRef({ session, position, tools, onMenu, canvas })
  latest.current = { session, position, tools, onMenu, canvas }
  const openMenu = (point: { x: number; y: number } | null, client: { x: number; y: number } | null) => {
    const { session: now, position: shown } = latest.current
    const engine = now.doc
    if (!engine) return
    void now
      .inOrder(async () => {
        const answer = await engine.invoke<string>('contextMenu', point?.x ?? Number.NaN, point?.y ?? Number.NaN, shown.zoom)
        // A settled tool call brings the editor's state up to date (the selection may have changed).
        await now.tool('tool', [], true)
        return answer
      })
      .then((answer) => {
        const target = JSON.parse(answer) as ContextTarget
        const { tools: engineTools, onMenu: open, canvas: view } = latest.current
        engineTools?.refresh()
        void view.current?.retryRender()
        let at = client
        if (!at) {
          const surface = region.current?.querySelector('.kui-canvas-surface')
          const box = surface?.getBoundingClientRect()
          const zoom = latest.current.position.zoom
          at = box ? { x: box.left + (target.at[0] - latest.current.position.x) * zoom, y: box.top + (target.at[1] - latest.current.position.y) * zoom } : { x: 0, y: 0 }
        }
        open({ ...target, client: at })
      })
      .catch(() => undefined)
  }
  const menuAt = (event: MouseEvent) => {
    if (!onSurface(event.target)) return
    event.preventDefault()
    const box = (event.target as HTMLElement).getBoundingClientRect()
    remember(event)
    openMenu({ x: (event.clientX - box.left) / position.zoom + position.x, y: (event.clientY - box.top) / position.zoom + position.y }, { x: event.clientX, y: event.clientY })
  }
  const opener = useRef(openMenu)
  opener.current = openMenu
  useEffect(() => {
    const open = () => opener.current(null, null)
    contextMenu.current = open
    return () => {
      if (contextMenu.current === open) contextMenu.current = null
    }
  }, [contextMenu])
  // A third click in text being edited selects its paragraph: the engine's command, in the
  // input order after the presses before it, which decide whether text is being edited by then. The
  // canvas gives the tool presses and double clicks only.
  const clicked = (event: MouseEvent) => {
    if (event.detail !== 3 || !onSurface(event.target)) return
    void runWhenEnabled('text.selectParagraph')
  }
  return <div ref={region} className="slides-canvas-view" data-zoom={position.zoom} data-dropping={dropping || undefined} data-ruler={view.ruler} data-grayscale={view.grayscale} onPointerDownCapture={pressed} onClick={clicked} onContextMenu={menuAt}>
    {view.ruler ? <>{ruler('x')}{ruler('y')}</> : null}
    <KitDocumentCanvas canvas={canvas} viewMemory={viewMemory} initialArea={area ?? null} panBounds={panBounds} framed={false} decorate={decorate} onView={(raster) => { setPosition(raster); views.set(raster); onZoom(raster.zoom) }} testId="slides-canvas-region">
      <CanvasMarkers view={position} />
      {picking && area ? (
        <button type="button" autoFocus aria-label={t('comment')} className="slides-comment-pick" data-testid="slides-comment-pick"
          style={{ left: (area.x0 - position.x) * position.zoom, top: (area.y0 - position.y) * position.zoom, width: (area.x1 - area.x0) * position.zoom, height: (area.y1 - area.y0) * position.zoom }}
          onPointerDown={(event) => event.stopPropagation()} onClick={pick} />
      ) : null}
      {/* The scrollbars: there only while the slide and its margin are longer than the view. */}
      <CanvasScrollbars views={views} content={(shown) => slideScrollArea(area, shown.zoom)} canvas={canvas} />
      {/* Other people's selections, carets and held shapes, and authors on a version: over the slide, never in it. */}
      {host.init.capabilities.some((capability) => ['presence', 'lease', 'history-authors'].includes(capability)) ? (
        <SlideCollaboration host={host} peers={peers} doc={session.doc} revision={session.change.revision} area={area ?? null} view={position} />
      ) : null}
    </KitDocumentCanvas>
    {floating.bar && !readOnly ? <MiniToolbar bar={floating.bar} element={floating.element} toClient={toClient} region={region} /> : null}
  </div>
}

/** Whether `target` is the canvas's drawing surface (the slide and what is around it). */
function onSurface(target: EventTarget | null): target is HTMLCanvasElement {
  return target instanceof HTMLCanvasElement && target.classList.contains('kui-canvas-surface')
}
