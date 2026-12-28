/**
 * The gridlines and the drawing guides over the slide (View › Gridlines, Guides). They lie on the
 * slide's own colours, not the editor's, so they never take a colour of the theme: in the dark theme
 * its light grey is all but white on a white slide. Each is a dark line on a light casing, drawn at
 * one place: the dark line shows on a light slide, the casing on a dark one, and both on a picture
 * or a colour in between.
 */
import type { SlideArea } from './slides'

/** What is shown, and the gridlines' spacing in points (every few of them where they would crowd). */
export type GridShown = { gridlines: boolean; guides: boolean; step: number }

type Line = {
  dark: string
  light: string
  /** The dark line's width in CSS pixels, given how many device pixels one is. */
  width: (density: number) => number
  dash: number[]
}

/** The gridlines: thin and quiet, one device pixel wide. */
const GRIDLINE: Line = { dark: 'rgba(0, 0, 0, 0.36)', light: 'rgba(255, 255, 255, 0.25)', width: (density) => 1 / density, dash: [] }
/** The guides: dashed and strong, so they show among the gridlines (they lie on two of them). */
const GUIDE: Line = { dark: 'rgba(0, 0, 0, 0.75)', light: 'rgba(255, 255, 255, 0.6)', width: () => 1, dash: [5, 5] }

/** Strokes the context's path as `line`: the casing a device pixel wider on each side, then the dark line. */
function strokeLine(context: CanvasRenderingContext2D, line: Line, density: number) {
  const width = line.width(density)
  context.strokeStyle = line.light
  context.lineWidth = width + 2 / density
  context.setLineDash([])
  context.stroke()
  context.strokeStyle = line.dark
  context.lineWidth = width
  context.setLineDash(line.dash)
  context.stroke()
}

/** Draws what `shown` asks for over the slide at `area`, clipped to it. */
export function drawGrid(context: CanvasRenderingContext2D, toScreen: (x: number, y: number) => { x: number; y: number }, area: SlideArea, shown: GridShown) {
  if (!(shown.gridlines && shown.step > 0) && !shown.guides) return
  const a = toScreen(area.x0, area.y0)
  const b = toScreen(area.x1, area.y1)
  const density = window.devicePixelRatio || 1
  const down = (x: number) => { const at = toScreen(x, area.y0).x; context.moveTo(at, a.y); context.lineTo(at, b.y) }
  const across = (y: number) => { const at = toScreen(area.x0, y).y; context.moveTo(a.x, at); context.lineTo(b.x, at) }
  context.save()
  context.beginPath()
  context.rect(a.x, a.y, b.x - a.x, b.y - a.y)
  context.clip()
  if (shown.gridlines && shown.step > 0) {
    context.beginPath()
    for (let x = area.x0 + shown.step; x < area.x1; x += shown.step) down(x)
    for (let y = area.y0 + shown.step; y < area.y1; y += shown.step) across(y)
    strokeLine(context, GRIDLINE, density)
  }
  if (shown.guides) {
    context.beginPath()
    down((area.x0 + area.x1) / 2)
    across((area.y0 + area.y1) / 2)
    strokeLine(context, GUIDE, density)
  }
  context.restore()
}
