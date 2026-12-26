/** A save that waits for something first; it answers what the save answers. */
export type Save<R> = (options?: { auto?: boolean }) => Promise<R>

/**
 * `save` after `arrive`, which may take a while: the saves nobody asked for in the meantime are one.
 * A wait that fails holds nothing back, and while the page is `leaving` nothing is waited for.
 */
export function waitingSave<R>(save: Save<R>, arrive: () => Promise<unknown>, leaving: () => boolean): Save<R> {
  let auto: Promise<R> | null = null
  const waited = async (options?: { auto?: boolean }) => {
    await arrive().catch(() => undefined)
    return save(options)
  }
  return (options) => {
    if (leaving()) return save(options)
    if (!options?.auto) return waited(options)
    auto ??= waited(options).finally(() => {
      auto = null
    })
    return auto
  }
}
