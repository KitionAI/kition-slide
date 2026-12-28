/**
 * What a `.pptx` made by `file.export` does not hold of the slides, for the person who made it, in
 * the editor's language. The engine says it in the answer's `note`, in English, as an agent reads it
 * (`NotInPowerPoint` in crates/engine/engine/src/cmd/file.rs): "The .pptx does not hold …; …."
 */
type Strings = (key: string, params?: Record<string, string | number>) => string

/** A host that saves the document state keeps the threads alongside the file. */
export async function savedThreadNotice(t: Strings, keeps: boolean, read: () => Promise<string[]>, told: Set<string>): Promise<string | null> {
  if (keeps) return null
  const threads = await read()
  const added = threads.some((id) => !told.has(id))
  told.clear()
  for (const id of threads) told.add(id)
  return added ? t(`exportLeft.threads.${threads.length === 1 ? 'one' : 'more'}`, { count: threads.length }) : null
}

/** The note's parts and the person's sentence for each; `null`: nothing a person sees of the slides. */
const PARTS: ReadonlyArray<[RegExp, string | null]> = [
  [/^(\d+) comment threads? of (?:a )?deleted slides?$/, 'exportLeft.threads'],
  [/^the deleted object of (\d+) comment threads?: /, 'exportLeft.unplaced'],
  [/^the account of who wrote (\d+) comments?: /, null],
  [/^the pressure of (\d+) pen strokes?$/, 'exportLeft.strokes'],
  [/^(\d+) pen dots?$/, 'exportLeft.dots'],
  [/^the saturation of (\d+) pictures?$/, 'exportLeft.pictures'],
  [/^the type of (\d+) charts?: /, 'exportLeft.charts'],
]

/** The sentences for the person of `answer`, `file.export`'s in JSON; `null` when there is nothing to say. */
export function exportLeft(t: Strings, answer: string | null | undefined): string | null {
  const note = answer?.includes('"note"') ? (JSON.parse(answer) as { note?: unknown }).note : undefined
  if (typeof note !== 'string') return null
  const said = note.replace(/^The \.pptx does not hold /, '').replace(/\.$/, '').split('; ').flatMap((part) => {
    for (const [words, key] of PARTS) {
      const count = Number(words.exec(part)?.[1])
      if (count) return key ? [t(`${key}.${count === 1 ? 'one' : 'more'}`, { count })] : []
    }
    // A part this editor has no words for yet, as the engine says it.
    return [part]
  })
  return said.join(' ') || null
}
