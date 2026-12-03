import { useEffect, useState, type ReactNode } from 'react'
import { ChevronDownIcon as ChevronDown, ChevronUpIcon as ChevronUp } from '@kition/tessera/icons/react'
import { useSlides } from '../slides'

/**
 * A gallery in the ribbon (themes, transitions, animations): a page of `shown` whole cells, each
 * name on up to two lines, and Previous and Next to page through the rest. A cell is never cut
 * off; the page holding the pressed cell shows when it changes. A ribbon too narrow for the gallery
 * collapses its group, which then shows the gallery in a panel.
 */
export function RibbonGallery<T>({ items, keyOf, pressed, shown, cell, testId }: {
  items: readonly T[]
  keyOf: (item: T) => string
  /** The pressed cell's key (the current theme, the slide's transition), or null. */
  pressed: string | null
  /** Cells on a page. */
  shown: number
  cell: (item: T) => ReactNode
  testId: string
}) {
  const { t } = useSlides()
  const pages = Math.max(1, Math.ceil(items.length / shown))
  const [page, setPage] = useState(0)
  const at = pressed == null ? -1 : items.findIndex((item) => keyOf(item) === pressed)
  // The pressed cell's page shows when the pressed cell changes (another shape, another slide).
  useEffect(() => {
    if (at >= 0) setPage(Math.floor(at / shown))
  }, [at, shown])
  const current = Math.min(page, pages - 1)
  return (
    <div className="slides-gallery" data-testid={testId} data-page={current}>
      <div className="slides-gallery-cells">{items.slice(current * shown, current * shown + shown).map(cell)}</div>
      {pages > 1 ? (
        <div className="slides-gallery-pager">
          <button type="button" className="slides-gallery-page" aria-label={t('gallery.previous')} title={t('gallery.previous')} disabled={current === 0} onClick={() => setPage(current - 1)} data-testid={`${testId}-previous`}>
            <ChevronUp size={12} aria-hidden="true" />
          </button>
          <button type="button" className="slides-gallery-page" aria-label={t('gallery.next')} title={t('gallery.next')} disabled={current >= pages - 1} onClick={() => setPage(current + 1)} data-testid={`${testId}-next`}>
            <ChevronDown size={12} aria-hidden="true" />
          </button>
        </div>
      ) : null}
    </div>
  )
}
