import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type PointerEvent, type RefObject } from 'react'
import { popupOpen } from './editorKeys'

const DOCK_WIDTH = 900
const OPEN_DELAY = 120
const CLOSE_DELAY = 200

type Sidebar = 'docked' | 'compact' | 'floating'
type Hover = { row: HTMLElement; y: number }
type SidebarOptions = {
  canvasRegion?: RefObject<HTMLElement | null>
  list: RefObject<HTMLDivElement | null>
  current: number
  locked: boolean
  naming: boolean
}

/** Keep scrolling local to the list, even in a short embedding frame. */
function showCurrent(list: HTMLElement) {
  const row = list.querySelector<HTMLElement>('[data-current="true"]')
  if (!row) return
  const top = row.offsetTop
  const bottom = top + row.offsetHeight
  if (top < list.scrollTop) list.scrollTop = top
  else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight
}

/**
 * Keep the same slide under the pointer when the rows grow. Scroll a long list to the
 * pointed row. At either end (also for short decks), move the floating panel itself
 * into the spare space that scrolling cannot cover.
 */
function placeAt(slot: HTMLElement, list: HTMLElement, { row, y }: Hover) {
  const middle = row.offsetTop + row.offsetHeight / 2
  const above = y - slot.getBoundingClientRect().top
  const below = slot.clientHeight - above
  slot.style.setProperty('--slides-inset-top', Math.max(8, above - middle) + 'px')
  slot.style.setProperty('--slides-inset-bottom', Math.max(8, below - (list.scrollHeight - middle)) + 'px')
  list.scrollTop = middle - (y - list.getBoundingClientRect().top)
}

function resetPlacement(slot: HTMLElement) {
  slot.style.removeProperty('--slides-inset-top')
  slot.style.removeProperty('--slides-inset-bottom')
}

/** The normal view's one list, docked or in a narrow slot with room to open over the canvas. */
export function useSlideSidebar({ canvasRegion, list, current, locked, naming }: SidebarOptions) {
  const slot = useRef<HTMLDivElement>(null)
  const [narrow, setNarrow] = useState(false)
  const [layout, setLayout] = useState<Sidebar>('docked')
  const [hover, setHover] = useState(false)
  const [keyboard, setKeyboard] = useState(false)
  const timer = useRef<number | undefined>(undefined)
  const pointer = useRef<{ x: number; y: number } | null>(null)
  const anchor = useRef<Hover | null>(null)
  const mode = canvasRegion ? layout : undefined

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
        showCurrent(list.current)
      }
      setNarrow(width < DOCK_WIDTH)
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(canvas)
    observer.observe(space)
    return () => observer.disconnect()
  }, [canvasRegion, list])

  useLayoutEffect(() => {
    if (!mode || locked) return
    // A rename started through a compact thumbnail's menu needs the full field.
    if (naming) {
      if (mode === 'compact') setLayout('floating')
      return
    }
    const next = !narrow ? 'docked' : hover || keyboard ? 'floating' : 'compact'
    if (next === mode) return
    // A click or a scroll may have changed which row is here during the hover delay.
    if (next === 'floating' && hover && pointer.current) {
      const { x, y } = pointer.current
      const row = document.elementFromPoint(x, y)?.closest<HTMLElement>('.slides-slide')
      if (row && list.current?.contains(row)) anchor.current = { row, y }
    }
    setLayout(next)
  }, [mode, narrow, locked, naming, hover, keyboard, list])

  useLayoutEffect(() => {
    if (mode === 'docked' || !mode) {
      setHover(false)
      setKeyboard(false)
    }
    return () => window.clearTimeout(timer.current)
  }, [mode])

  useLayoutEffect(() => {
    const space = slot.current
    const body = list.current
    if (!body) return
    if (mode !== 'floating' && space) resetPlacement(space)
    if (mode === 'floating' && space && anchor.current) {
      placeAt(space, body, anchor.current)
      anchor.current = null
    } else {
      showCurrent(body)
    }
  }, [list, current, mode])

  // Hover alone need not move focus off the slide, so Escape can come from the canvas.
  useLayoutEffect(() => {
    if (mode !== 'floating' || locked || naming) return
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing || popupOpen() || document.querySelector('.kui-dialog-backdrop')) return
      event.preventDefault()
      event.stopPropagation()
      window.clearTimeout(timer.current)
      setHover(false)
      setKeyboard(false)
    }
    window.addEventListener('keydown', escape, true)
    return () => window.removeEventListener('keydown', escape, true)
  }, [mode, locked, naming])

  const remember = (event: PointerEvent) => {
    if (mode !== 'compact' || event.pointerType === 'touch') return
    pointer.current = { x: event.clientX, y: event.clientY }
  }
  const onPointerEnter = (event: PointerEvent) => {
    if (!mode || mode === 'docked' || event.pointerType === 'touch' || event.buttons) return
    window.clearTimeout(timer.current)
    remember(event)
    if (mode === 'floating') setHover(true)
    else timer.current = window.setTimeout(() => setHover(true), OPEN_DELAY)
  }
  const onPointerLeave = (event: PointerEvent) => {
    if (!mode || mode === 'docked' || event.pointerType === 'touch') return
    window.clearTimeout(timer.current)
    pointer.current = null
    timer.current = window.setTimeout(() => setHover(false), CLOSE_DELAY)
  }
  const onFocus = (event: FocusEvent<HTMLDivElement>) => {
    if (mode && mode !== 'docked' && !locked && !naming && event.target === event.currentTarget && event.target.matches(':focus-visible')) {
      pointer.current = null
      setKeyboard(true)
    }
  }
  return {
    slot, mode,
    panelProps: { onPointerEnter, onPointerLeave, onPointerMove: remember },
    listProps: { onFocus, onBlur: () => setKeyboard(false) },
  }
}
