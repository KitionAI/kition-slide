import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type PointerEvent, type RefObject } from 'react'
import { popupOpen } from './editorKeys'

const MIN_DOCKED_WORKSPACE_WIDTH = 900
const HOVER_OPEN_DELAY_MS = 120
const HOVER_CLOSE_DELAY_MS = 200

type SidebarMode = 'docked' | 'compact' | 'floating'
type HoverAnchor = { row: HTMLElement; clientY: number }
type SidebarOptions = {
  canvasRegion?: RefObject<HTMLElement | null>
  list: RefObject<HTMLDivElement | null>
  current: number
  count: number
  aspectRatio: number
  isLocked: boolean
  isRenaming: boolean
}

function resolveSidebarMode(
  mode: SidebarMode,
  { isLocked, isRenaming }: SidebarOptions,
  isNarrow: boolean,
  expand: boolean,
): SidebarMode {
  if (isLocked) return mode
  // A rename started through a compact thumbnail's menu needs the full field.
  if (isRenaming) return mode === 'compact' ? 'floating' : mode
  if (!isNarrow) return 'docked'
  return expand ? 'floating' : 'compact'
}

/** Keep scrolling local to the list, even in a short embedding frame. */
function ensureActiveRowVisible(list: HTMLElement) {
  const row = list.querySelector<HTMLElement>('.slides-section-name') ?? list.querySelector<HTMLElement>('[data-current="true"]')
  if (!row) return
  const top = row.offsetTop
  const bottom = top + row.offsetHeight
  if (top < list.scrollTop) list.scrollTop = top
  else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight
}

/**
 * Keep the same slide under the pointer when the rows grow. At either end, move the
 * floating panel itself into the spare space that scrolling cannot cover.
 */
function alignHoveredSlide(slot: HTMLElement, list: HTMLElement, { row, clientY }: HoverAnchor) {
  const middle = row.offsetTop + row.offsetHeight / 2
  const above = clientY - slot.getBoundingClientRect().top
  const below = slot.clientHeight - above
  slot.style.setProperty('--slides-inset-top', Math.max(8, above - middle) + 'px')
  slot.style.setProperty('--slides-inset-bottom', Math.max(8, below - (list.scrollHeight - middle)) + 'px')
  list.scrollTop = middle - (clientY - list.getBoundingClientRect().top)
}

function resetPlacement(slot: HTMLElement) {
  slot.style.removeProperty('--slides-inset-top')
  slot.style.removeProperty('--slides-inset-bottom')
}

/** The normal view shares one list between the docked panel, compact strip and floating panel. */
export function useSlideSidebar(options: SidebarOptions) {
  const { canvasRegion, list, current, count, aspectRatio, isLocked, isRenaming } = options
  const slot = useRef<HTMLDivElement>(null)
  const [isNarrow, setIsNarrow] = useState(false)
  const [panelMode, setPanelMode] = useState<SidebarMode>('docked')
  const [hoverOpen, setHoverOpen] = useState(false)
  const [hasKeyboardFocus, setHasKeyboardFocus] = useState(false)
  const timer = useRef<number | undefined>(undefined)
  const pointer = useRef<{ x: number; y: number } | null>(null)
  const anchor = useRef<HoverAnchor | null>(null)
  const mode = canvasRegion ? panelMode : undefined
  const canHover = mode === 'compact' || mode === 'floating'
  const nextMode = resolveSidebarMode(panelMode, options, isNarrow, hoverOpen || hasKeyboardFocus)

  // Adding the occupied slot back to the canvas excludes right-hand panels and stays
  // constant as the sidebar changes width. A floating panel never contributes to it.
  // The sibling canvas ref is attached after this component's first layout effect.
  useEffect(() => {
    const space = slot.current
    const canvas = canvasRegion?.current
    if (!space || !canvas) return
    let height = space.clientHeight
    const measure = () => {
      const width = space.getBoundingClientRect().width + canvas.getBoundingClientRect().width
      if (height !== space.clientHeight && list.current) {
        height = space.clientHeight
        resetPlacement(space)
        if (!list.current.dataset.dragging) ensureActiveRowVisible(list.current)
      }
      setIsNarrow(width < MIN_DOCKED_WORKSPACE_WIDTH)
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(canvas)
    observer.observe(space)
    return () => observer.disconnect()
  }, [canvasRegion, list])

  // Capture the row before changing its size. A click or a scroll may have changed
  // which slide is here during the hover delay.
  useLayoutEffect(() => {
    if (!mode || mode === nextMode) return
    if (nextMode === 'floating' && hoverOpen && pointer.current) {
      const { x, y } = pointer.current
      const row = document.elementFromPoint(x, y)?.closest<HTMLElement>('.slides-slide')
      if (row && list.current?.contains(row)) anchor.current = { row, clientY: y }
    }
    setPanelMode(nextMode)
  }, [mode, nextMode, hoverOpen, list])

  // Keyboard focus survives docking. A pending hover belongs to the narrow workspace.
  useLayoutEffect(() => {
    if (!canHover) {
      pointer.current = null
      setHoverOpen(false)
    }
    return () => window.clearTimeout(timer.current)
  }, [canHover])

  // The insets belong to one layout. A longer deck must have room to grow.
  useLayoutEffect(() => {
    if (slot.current) resetPlacement(slot.current)
  }, [mode, count, aspectRatio])

  useLayoutEffect(() => {
    const body = list.current
    if (!body) return
    if (mode === 'floating' && slot.current && anchor.current && !isRenaming) {
      alignHoveredSlide(slot.current, body, anchor.current)
    } else {
      ensureActiveRowVisible(body)
    }
    anchor.current = null
  }, [list, current, mode, count, aspectRatio, isRenaming])

  // Hover alone need not move focus off the slide, so Escape can come from the canvas.
  useLayoutEffect(() => {
    if (mode !== 'floating' || isLocked || isRenaming) return
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing || popupOpen() || document.querySelector('.kui-dialog-backdrop')) return
      event.preventDefault()
      event.stopPropagation()
      window.clearTimeout(timer.current)
      setHoverOpen(false)
      setHasKeyboardFocus(false)
    }
    window.addEventListener('keydown', escape, true)
    return () => window.removeEventListener('keydown', escape, true)
  }, [mode, isLocked, isRenaming])

  const rememberPointer = (event: PointerEvent) => {
    if (mode !== 'compact' || event.pointerType === 'touch') return
    pointer.current = { x: event.clientX, y: event.clientY }
  }
  const onPointerEnter = (event: PointerEvent) => {
    if (!canHover || event.pointerType === 'touch' || event.buttons) return
    window.clearTimeout(timer.current)
    rememberPointer(event)
    if (mode === 'floating') setHoverOpen(true)
    else timer.current = window.setTimeout(() => setHoverOpen(true), HOVER_OPEN_DELAY_MS)
  }
  const onPointerLeave = (event: PointerEvent) => {
    if (!canHover || event.pointerType === 'touch') return
    window.clearTimeout(timer.current)
    pointer.current = null
    // A press can defer expansion until release. Leaving the strip cancels it immediately.
    if (mode === 'compact') setHoverOpen(false)
    else timer.current = window.setTimeout(() => setHoverOpen(false), HOVER_CLOSE_DELAY_MS)
  }
  const onFocus = (event: FocusEvent<HTMLDivElement>) => {
    if (mode && !isLocked && !isRenaming && event.target === event.currentTarget && event.target.matches(':focus-visible')) {
      pointer.current = null
      setHasKeyboardFocus(true)
    }
  }
  return {
    slot, mode,
    panelProps: { onPointerEnter, onPointerLeave, onPointerMove: rememberPointer },
    listProps: { onFocus, onBlur: () => setHasKeyboardFocus(false) },
  }
}
