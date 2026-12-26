/** A save that waits for something first. */
export type Save = (options?: { auto?: boolean }) => Promise<void>

/**
 * `save` after `arrive`, which may take a while: the saves nobody asked for in the meantime are one.
 * A wait that fails holds nothing back, and while the page is `leaving` nothing is waited for.
 */
export function waitingSave(save: Save, arrive: () => Promise<unknown>, leaving: () => boolean): Save {
  let auto: Promise<void> | null = null
  const waited = async (options?: { auto?: boolean }) => {
    await arrive().catch(() => undefined)
    await save(options)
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
