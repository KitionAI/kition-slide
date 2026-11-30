/**
 * The status bar's zoom: Tessera's `ZoomControl`.
 * − and + go to the next multiple of 10% (`step="tens"`), the slider covers 10%–400%, the
 * percentage opens a field to type one in (`renderValue`), and Fit fits the slide with the margin it
 * opens with. The three buttons' tooltips name their keys (Cmd/Ctrl with −, = and 0).
 */
import { useRef, useState, type RefObject } from 'react'
import { Button, TextInput, ZoomControl, isMac, type KitCanvasHandle } from '@kition/sdk/editor'
import { useSlides } from './slides'
import { MAX_ZOOM, MIN_ZOOM, clampZoom, fitSlide } from './zoom'
import { focusEditor } from './focus'

export function ZoomBox({ canvas, zoom }: { canvas: RefObject<KitCanvasHandle | null>; zoom: number }) {
  const { t, session } = useSlides()
  const [typing, setTyping] = useState<string | null>(null)
  /** The field closed by its own Enter or Escape: the blur that follows changes nothing. */
  const closed = useRef(false)
  const percent = Math.round(zoom * 100)
  const to = (value: number) => canvas.current?.zoomTo(clampZoom(value))
  const typed = (text: string) => {
    const value = Number(text.replace('%', '').trim())
    if (Number.isFinite(value) && value > 0) to(value / 100)
  }
  const done = (keep: boolean, text: string) => {
    closed.current = true
    if (keep) typed(text)
    setTyping(null)
    focusEditor()
  }
  return (
    <ZoomControl
      zoom={zoom}
      onZoom={to}
      onFit={() => canvas.current && fitSlide(canvas.current, session.state?.area)}
      min={MIN_ZOOM}
      max={MAX_ZOOM}
      step="tens"
      labels={{ out: t('zoomOut'), in: t('zoomIn'), fit: t('fit'), slider: t('zoom') }}
      shortcuts={isMac() ? { out: '⌘−', in: '⌘=', fit: '⌘0' } : { out: 'Ctrl+-', in: 'Ctrl+=', fit: 'Ctrl+0' }}
      testId="slides-zoom"
      renderValue={() =>
        typing === null ? (
          <Button
            variant="ghost"
            className="kui-zoom-value slides-zoom-value"
            title={t('zoomType')}
            onClick={() => {
              closed.current = false
              setTyping(String(percent))
            }}
            data-testid="kit-zoom"
          >
            {percent}%
          </Button>
        ) : (
          <TextInput
            className="kui-zoom-value slides-zoom-field"
            aria-label={t('zoomType')}
            value={typing}
            autoFocus
            onFocus={(event) => event.currentTarget.select()}
            onChange={(event) => setTyping(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') done(true, event.currentTarget.value)
              else if (event.key === 'Escape') done(false, '')
              else return
              event.preventDefault()
              event.stopPropagation()
            }}
            onBlur={(event) => {
              if (closed.current) return
              closed.current = true
              typed(event.currentTarget.value)
              setTyping(null)
            }}
            data-testid="slides-zoom-field"
          />
        )
      }
    />
  )
}
