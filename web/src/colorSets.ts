/**
 * Colour sets: the open presentation's (the theme's twelve colours and their name, stored in the
 * file) and the ones a person made, which the kit's store keeps on this machine for their other
 * presentations. A set is put into a presentation by `theme.colors`, which stores it there whole.
 */
import { useKitStore } from '@kition/base/editor'
import { useEffect, useState } from 'react'
import { useSlides } from './slides'

/** The slots of a theme's colours, in the order `theme.list` lists a scheme's colours. */
export const SCHEME_SLOTS = ['dark1', 'light1', 'dark2', 'light2', 'accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6', 'hyperlink', 'followedHyperlink'] as const
export type SchemeSlot = (typeof SCHEME_SLOTS)[number]

/** A stored colour as the commands answer it: its own form (`{rgb}`, `{system, last}`…), kept as it is. */
export type SchemeColor = Readonly<Record<string, unknown>> & { rgb?: string; last?: string }
export type ColorSet = { name: string; colors: Readonly<Record<SchemeSlot, SchemeColor>> }

/** A scheme colour as `#RRGGBB`: a system colour shows the value it was saved with. */
export const schemeHex = (color: SchemeColor | undefined) => color?.rgb ?? color?.last ?? ''

/** Whether two sets have the same colours, whatever their names. */
export const sameColors = (a: ColorSet, b: ColorSet) => SCHEME_SLOTS.every((slot) => {
  const [x, y] = [schemeHex(a.colors[slot]), schemeHex(b.colors[slot])]
  return x || y ? x.toUpperCase() === y.toUpperCase() : JSON.stringify(a.colors[slot]) === JSON.stringify(b.colors[slot])
})

/** The set of a scheme `theme.list` lists: its colours come in the slots' order. */
export const listedSet = (scheme: { name: string; colors: readonly SchemeColor[] }): ColorSet => ({
  name: scheme.name,
  colors: Object.fromEntries(SCHEME_SLOTS.map((slot, at) => [slot, scheme.colors[at]])) as ColorSet['colors'],
})

/** The open presentation's set, and what its text and background names stand for when not the usual slots (`colorMap`). */
export type PresentationColors = ColorSet & { colorMap?: Record<string, string> }

/** The open presentation's colours (the current slide's master's), read again after every change; null until read. */
export function usePresentationColors(): PresentationColors | null {
  const { query, session } = useSlides()
  const [set, setSet] = useState<PresentationColors | null>(null)
  const revision = session.change.revision
  useEffect(() => {
    let stale = false
    // `theme.colors` with no values only reads the scheme.
    void query<PresentationColors>('theme.colors', {}).then((answer) => {
      if (!stale && answer?.colors) setSet(answer)
    })
    return () => {
      stale = true
    }
  }, [query, revision])
  return set
}

/** As many sets of one's own as are kept, and the room they may take. */
const MOST_SETS = 60
const MOST_BYTES = 128 * 1024

/** The kept sets that are whole: a name of their own and a colour for every slot. */
function validSets(raw: unknown): ColorSet[] | undefined {
  if (!Array.isArray(raw)) return undefined
  const names = new Set<string>()
  return raw
    .filter((set): set is ColorSet => {
      const { name, colors } = (set ?? {}) as Partial<ColorSet>
      if (typeof name !== 'string' || !name.trim() || names.has(name) || typeof colors !== 'object' || colors === null) return false
      if (!SCHEME_SLOTS.every((slot) => typeof colors[slot] === 'object' && colors[slot] !== null)) return false
      names.add(name)
      return true
    })
    .slice(-MOST_SETS)
}

const NO_SETS: ColorSet[] = []

/** The colour sets this person made, oldest first, kept on this machine; `useSlideView` holds them for the whole editor. */
export function useOwnColorSets() {
  const [sets, setSets] = useKitStore<ColorSet[]>('kit.slide', 'colorSets', { initial: NO_SETS, validate: validSets, maxBytes: MOST_BYTES })
  return {
    sets,
    /** Keeps `set`, in place of the one with its name; false when this machine did not keep it. */
    keep: (set: ColorSet) => setSets((now) => [...now.filter(({ name }) => name !== set.name), set].slice(-MOST_SETS)) === 'stored',
    remove: (name: string) => setSets((now) => now.filter((set) => set.name !== name)),
  }
}
