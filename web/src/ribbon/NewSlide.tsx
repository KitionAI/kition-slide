/**
 * New Slide on Home and Insert: the button adds a slide as Cmd+Shift+N does, the arrow under it
 * opens the layouts of the current slide's master, each pictured as the slide it adds.
 */
import { SquarePlusIcon as SquarePlus } from '@kition/tessera/icons/react'
import { MenuButton, useUi } from '@kition/base/editor'
import { Gallery, RibbonSplit, RibbonSplitArrow } from '@kition/tessera/ui'
import { useEffect, useState } from 'react'
import { inBackground } from '../background'
import { useSlides } from '../slides'
import { Thumb } from '../thumbnails'
import { CommandButton } from './common'

/** A picture's width in the gallery, in CSS pixels. */
const PICTURE = 136
const COLUMNS = 3

/** The layouts, by the picture of the slide each adds; the engine draws them one by one while the menu is open. */
function LayoutGallery() {
  const { run, facts, session, t } = useSlides()
  const { doc } = session
  const { layouts } = facts
  const [pictures, setPictures] = useState<Record<string, ImageData>>({})
  useEffect(() => {
    if (!doc) return
    let stale = false
    void (async () => {
      const width = Math.round(PICTURE * Math.min(3, window.devicePixelRatio || 1))
      for (const { id } of layouts) {
        const rgba = await inBackground(doc, async () => (stale ? null : doc.invoke<Uint8Array>('renderNewSlide', id, width))).catch(() => null)
        if (stale) return
        // A layout that cannot be drawn keeps its name alone.
        if (rgba) setPictures((drawn) => ({ ...drawn, [id]: new ImageData(new Uint8ClampedArray(rgba), width, rgba.length / 4 / width) }))
      }
    })()
    return () => { stale = true }
  }, [doc, layouts])
  return (
    <Gallery
      label={t('newSlideLayouts')}
      cellRole="menuitem"
      columns={COLUMNS}
      gap={4}
      cellSize={{ width: PICTURE + 10, height: 'auto' }}
      items={layouts.map((layout) => ({
        key: layout.id,
        label: layout.name,
        preview: <><Thumb image={pictures[layout.id] ?? null} /><span>{layout.name}</span></>,
        className: 'slides-pictured',
        testId: `slides-new-slide-${layout.id}`,
        data: { pictured: pictures[layout.id] != null },
      }))}
      onPick={(layout) => void run('slide.new', { layout })}
      testId="slides-new-slide-gallery"
    />
  )
}

export function NewSlideButton() {
  const { enabled, t } = useSlides()
  if (useUi().state('command:slide.new').hidden) return null
  return (
    <RibbonSplit size="large">
      <CommandButton command="slide.new" icon={SquarePlus} label={t('newSlide')} size="large" params={{}} />
      <MenuButton
        label={t('newSlideLayouts')}
        menuTestId="slides-new-slide-menu"
        trigger={({ open, toggle }) => <RibbonSplitArrow label={t('newSlideLayouts')} open={open} disabled={!enabled('slide.new')} onClick={toggle} data-testid="slides-new-slide-layouts" />}
      >
        <LayoutGallery />
      </MenuButton>
    </RibbonSplit>
  )
}
