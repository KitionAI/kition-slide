/**
 * Which slide's picture the panel draws next, and how long the engine rests before it. The engine
 * answers one request at a time, and a slide of large photos takes it a tenth of a second or more:
 * a deck of a hundred such slides, drawn in one go, kept every key and click waiting behind it.
 */

/** A picture that takes the engine longer than this is followed by a rest. */
const SLOW_MS = 60
/** The longest rest: a picture that waited behind a save took no engine time itself. */
const MOST_REST_MS = 500

/** Of the places in `left` (deck order), the current slide's, else one the person sees, else the first. */
export function nextThumbnail(left: readonly number[], current: number, inView: ReadonlySet<number>): { at: number; inView: boolean } | null {
  const at = left.includes(current) ? current : left.find((place) => inView.has(place))
  if (at !== undefined) return { at, inView: true }
  return left[0] === undefined ? null : { at: left[0], inView: false }
}

/**
 * How long to leave the engine to the person, after a picture that took `took` ms, before one
 * nobody sees is drawn: about as long as that picture took, and nothing after a quick one.
 */
export function restAfter(took: number): number {
  return took > SLOW_MS ? Math.min(took, MOST_REST_MS) : 0
}
