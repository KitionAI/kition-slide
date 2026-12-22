/**
 * How long after a change the slides save themselves. A `.pptx` is written whole, so saving a
 * presentation of several hundred MB takes the engine and the disk seconds: saved a second after
 * every pause in typing, they would do little else. The wait grows with what the last save took.
 */

/** The wait after the last change, for a document that saves quickly. */
export const LEAST_MS = 1000
/** The longest wait: what a person may lose if the machine stops. */
export const MOST_MS = 30_000
/** The wait is this many times what the last save took. */
const TIMES = 8

/** The wait before the next save, after one that took `took` ms (`null`: none yet). */
export function saveDelay(took: number | null): number {
  if (took === null) return LEAST_MS
  return Math.round(Math.min(MOST_MS, Math.max(LEAST_MS, took * TIMES)))
}
