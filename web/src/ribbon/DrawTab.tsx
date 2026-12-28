import { PenIcon as Pen, PencilIcon as Pencil, SplineIcon as Spline } from '@kition/tessera/icons/react'
import { InkGroup, RibbonButton, RibbonGroup } from '@kition/base/editor'
import { useSlides } from '../slides'
import { useTools } from '../tools'

/** The shared pens and eraser (`draw.*`, the engine's ink tools), then its freeform tools. */
export function DrawTab() {
  const { t } = useSlides()
  const tools = useTools()
  const tool = (id: string, icon: typeof Pen, label: string) => (
    <RibbonButton key={id} icon={icon} label={label} size="large" pressed={tools.active === id} onClick={() => tools.select(id)} data-testid={`slides-tool-${id}`} />
  )
  return (
    <>
      <InkGroup testId="slides-ink" />
      <RibbonGroup label={t('group.pens')} icon={Pen}>
        {tool('freeform', Spline, t('freeform'))}
        {tool('scribble', Pencil, t('scribble'))}
      </RibbonGroup>
    </>
  )
}
