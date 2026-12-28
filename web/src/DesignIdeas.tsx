import { useEffect, useState } from 'react'
import { useReadOnly } from '@kition/base/editor'
import { Gallery } from '@kition/tessera/ui'
import { useSlides } from './slides'
import { Thumb } from './thumbnails'

/**
 * Design Ideas: each theme drawn on the current slide, a Tessera `Gallery` of one column that
 * fills the pane (`fill`), each cell as tall as its picture and name (`height: 'auto'`); a click
 * applies the theme.
 */
export function DesignIdeas() {
  const { query, session, run, t } = useSlides()
  // A viewer sees the ideas; applying one edits the slide.
  const readOnly = useReadOnly()
  const [ideas, setIdeas] = useState<Array<{ name: string; image: ImageData }>>([])
  useEffect(() => {
    const doc = session.doc
    if (!doc) return
    let stale = false
    void (async () => {
      const themes = await query<{ themes: Array<{ name: string }> }>('theme.list')
      const result = []
      for (const { name } of themes?.themes ?? []) {
        if (stale) return
        const bytes = await doc.invoke<Uint8Array>('renderTheme', name, session.state?.current ?? 0, 256)
        result.push({ name, image: new ImageData(new Uint8ClampedArray(bytes), 256, bytes.length / 4 / 256) })
        if (!stale) setIdeas([...result])
      }
    })()
    return () => { stale = true }
  }, [query, session.doc, session.state?.current, session.change.revision])
  if (!ideas.length) return null
  return (
    <Gallery
      label={t('designIdeas')}
      cellRole="button"
      columns={1}
      fill
      gap={12}
      cellSize={{ width: '100%', height: 'auto' }}
      disabled={readOnly}
      items={ideas.map((idea) => ({
        key: idea.name,
        label: idea.name,
        title: null,
        preview: <><Thumb image={idea.image} /><span>{idea.name}</span></>,
        className: 'slides-pictured slides-design-idea',
      }))}
      onPick={(name) => void run('theme.set', { name })}
      testId="slides-design-ideas"
    />
  )
}
