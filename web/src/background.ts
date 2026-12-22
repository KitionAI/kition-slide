/**
 * What the engine is asked to do for the person before they need it: the slide panel's pictures,
 * the next slides' photos, the names of the media. The engine answers one request at a time, in the
 * order they came, so these go to it one by one, whoever asks: a key or a click then waits for the
 * one the engine is at, never for a row of them.
 */
const lanes = new WeakMap<object, Promise<unknown>>()

/** Runs `work` for `engine` once the background work asked for before it is done. */
export function inBackground<T>(engine: object, work: () => Promise<T>): Promise<T> {
  const before = lanes.get(engine) ?? Promise.resolve()
  const run = before.then(work)
  lanes.set(engine, run.catch(() => undefined))
  return run
}
