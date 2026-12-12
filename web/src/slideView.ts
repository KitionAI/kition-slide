/**
 * The person's view of the slides (Kit UI protocol section 7n, capability `view-state`): the slide
 * shown and the zoom, kept by the host per person and device, never in the file. Read once the
 * slides open: the kept slide is shown again (by its id, else its place; a slide that is gone leaves
 * the slide the file opened on) and the canvas zoomed as it was. Written when the slide changes, a
 * second after the zoom stops changing, when the page goes away and after each save
 * (`useKitSession`'s `viewState`). A read-only person's view is kept too; a write the host refuses
 * changes nothing else. A host without the capability is not asked.
 */
import { clampZoom } from './zoom.ts'

/** `slide` is the slide's id as the model writes it, `slide:<n>`. */
export type SlideViewState = { v: 1; slide?: string; index?: number; zoom?: number }

/** How long the zoom rests before it is written, ms. */
export const VIEW_STATE_PAUSE_MS = 1000

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)
const slideId = (value: unknown): value is string => typeof value === 'string' && /^slide:\d+$/.test(value)

/** A kept view state, or null for anything else (another version, a malformed one). */
export function parseViewState(state: unknown): SlideViewState | null {
  const value = state as { v?: unknown; slide?: unknown; index?: unknown; zoom?: unknown } | null
  if (!value || typeof value !== 'object' || value.v !== 1) return null
  const out: SlideViewState = { v: 1 }
  if (slideId(value.slide)) out.slide = value.slide
  if (finite(value.index) && Number.isInteger(value.index) && value.index >= 0) out.index = value.index
  if (finite(value.zoom) && value.zoom > 0) out.zoom = clampZoom(value.zoom)
  return out
}

/**
 * The place of the slide `kept` names among `slides`: by its id, else by its place when the
 * slides have it; null when there is none to show (the file opens where it opens).
 */
export function keptSlide(kept: SlideViewState | null, slides: readonly { id: string }[]): number | null {
  if (!kept || !slides.length) return null
  if (kept.slide !== undefined) {
    const at = slides.findIndex((slide) => slide.id === kept.slide)
    if (at >= 0) return at
  }
  return kept.index !== undefined && kept.index < slides.length && kept.slide === undefined ? kept.index : null
}
