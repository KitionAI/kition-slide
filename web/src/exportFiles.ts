/** The picture formats `file.export` writes one file per slide in. */
export const PICTURE_FORMATS = ['png', 'jpg']

/**
 * How many slides a range such as `1-3,5` names, each once, as the engine reads `pages`: one (the
 * current slide) when it is empty, and none when it is malformed or runs backwards.
 */
export function rangeSlideCount(pages: unknown): number {
  const text = typeof pages === 'string' ? pages.trim() : ''
  if (!text) return 1
  const slides = new Set<number>()
  for (const part of text.split(',')) {
    const bounds = part.split('-').map((side) => side.trim())
    if (bounds.length > 2 || bounds.some((side) => !/^\d+$/.test(side))) return 0
    const [from, to = from] = bounds.map(Number)
    if (from < 1 || from > to) return 0
    for (let slide = from; slide <= to; slide += 1) slides.add(slide)
  }
  return slides.size
}

/**
 * Whether an export writes several files (the export dialog's Choose… then asks for a folder): a
 * picture of each slide, for All slides of a deck with more than one, or a range naming more than one.
 */
export function exportsSeveralFiles(format: string, scope: string | undefined, pages: unknown, slideCount: number): boolean {
  if (!PICTURE_FORMATS.includes(format)) return false
  if (scope === 'all') return slideCount > 1
  return scope === 'range' && rangeSlideCount(pages) > 1
}
