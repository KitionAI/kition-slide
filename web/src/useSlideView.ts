import { useCallback, useState } from 'react'
import { useOwnColorSets } from './colorSets'
import type { ChosenAnimations } from './motion'
import { loadGridSettings, saveGridSettings, type GridSettings } from './gridSettings'

export type ViewMode = 'normal' | 'outline' | 'sorter' | 'notesPage'
/** The slide is there to be edited, and motion played on it; an overview and a page of notes have only its picture. */
const hasCanvas = (mode: ViewMode) => mode === 'normal' || mode === 'outline'
export type TaskPane = 'selection' | 'animation' | 'spelling' | 'accessibility' | 'format' | 'background' | 'designer' | 'media' | null
/** What the canvas plays in place of the slide: the way slide `slide` comes in, then these of its animations (or all). */
export type PreviewRequest = { id: number; at: number; slide: number; transition: boolean; animations: number[] | 'all' | null }
/** A slide show under way; `from` is the slide it starts on, null its beginning (the first slide set up for it). */
export type SlideShowOptions = { from: number | null; reading: boolean; presenter: boolean; rehearse: boolean }

/** Editor-only state, as in the native UI; document changes still run in the Rust engine. */
export function useSlideView() {
  const [mode, setMode] = useState<ViewMode>('normal')
  const [notesOpen, setNotesOpen] = useState(true)
  const [ruler, setRuler] = useState(false)
  // Grid and guides: this person's, kept on this machine.
  const [grid, setGridState] = useState<GridSettings>(loadGridSettings)
  const setGrid = useCallback((change: Partial<GridSettings>) => setGridState((now) => {
    const next = { ...now, ...change }
    saveGridSettings(next)
    return next
  }), [])
  const [gridDialog, setGridDialog] = useState(false)
  // Design › Colors: this person's own sets, and Customize Colors….
  const colorSets = useOwnColorSets()
  const [colorsDialog, setColorsDialog] = useState(false)
  // Insert › Table › Insert Table….
  const [tableDialog, setTableDialog] = useState(false)
  const { gridlines, guides } = grid
  const setGridlines = useCallback((on: boolean) => setGrid({ gridlines: on }), [setGrid])
  const setGuides = useCallback((on: boolean) => setGrid({ guides: on }), [setGrid])
  const [grayscale, setGrayscale] = useState(false)
  const [dark, setDark] = useState(false)
  const [presenter, setPresenter] = useState(false)
  const [pane, setPane] = useState<TaskPane>(null)
  const [preview, setPreview] = useState<PreviewRequest | null>(null)
  /** Plays a slide's motion on the canvas (`./MotionPreview`), and shows the canvas for it where it is not there. */
  const play = useCallback((slide: number, what: Partial<Pick<PreviewRequest, 'transition' | 'animations'>>) => {
    setMode((was) => (hasCanvas(was) ? was : 'normal'))
    setPreview((was) => ({ id: (was?.id ?? 0) + 1, at: performance.now(), slide, transition: false, animations: null, ...what }))
  }, [])
  const endPreview = useCallback((id: number) => setPreview((now) => (now?.id === id ? null : now)), [])
  // Whether a transition or an animation plays when it is chosen.
  const [autoPreview, setAutoPreview] = useState(true)
  /** One chosen where the slides are an overview does not leave it. */
  const previewsChosen = autoPreview && hasCanvas(mode)
  const [chosen, setChosen] = useState<ChosenAnimations | null>(null)
  const [showing, setShowing] = useState<SlideShowOptions | null>(null)
  const [mediaAction, setMediaAction] = useState({ kind: 'pause', revision: 0 })
  const present = useCallback((from: number | null, options: Partial<Omit<SlideShowOptions, 'from'>> = {}) => setShowing({ from, reading: false, presenter, rehearse: false, ...options }), [presenter])
  const endShow = useCallback(() => setShowing(null), [])
  return { mode, setMode, notesOpen, setNotesOpen, ruler, setRuler, gridlines, setGridlines, guides, setGuides, grid, setGrid, gridDialog, setGridDialog, colorSets, colorsDialog, setColorsDialog, tableDialog, setTableDialog, grayscale, setGrayscale, dark, setDark, presenter, setPresenter, pane, setPane, preview, play, endPreview, autoPreview, setAutoPreview, previewsChosen, chosen, setChosen, showing, present, endShow, mediaAction, setMediaAction }
}
