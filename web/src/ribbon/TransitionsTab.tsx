import { useEffect, useState } from 'react'
import { CopyCheckIcon as CopyCheck, SparkleIcon as Sparkle, PlayIcon as Play, ZapIcon as Zap, TimerIcon as Timer } from '@kition/tessera/icons/react'
import { Checkbox, RibbonButton, RibbonGroup, RibbonStack, MenuItem } from '@kition/base/editor'
import { useSlides } from '../slides'
import { CommandButton, RibbonMenu, RibbonNumber } from './common'
import { transitionIcon } from './motionIcons'
import { RibbonGallery } from './RibbonGallery'

type Transition = { id: string; label: string; category: string; duration: number; options: string[] }
type Current = { kind?: string; duration?: number; advanceOnClick?: boolean; advanceAfter?: number | null }

/** The transition gallery for the current slide, its duration, and Apply To All. */
export function TransitionsTab() {
  const { run, enabled, query, t, session, view } = useSlides()
  const [list, setList] = useState<Transition[]>([])
  const [current, setCurrent] = useState<Current | null>(null)
  const index = session.state?.current ?? 0
  useEffect(() => {
    void query<Transition[]>('transition.list').then((value) => value && setList(value))
  }, [query])
  useEffect(() => {
    void query<{ transition?: Current | null }>('slide.inspect', { index, select: false }).then((slide) => setCurrent(slide?.transition ?? null))
  }, [index, query, session.change.revision])
  return (
    <>
      <RibbonGroup label={t('group.preview')} icon={Play}><RibbonButton icon={Play} label={t('preview')} size="large" onClick={() => view.present(index, { reading: true })} /></RibbonGroup>
      <RibbonGroup label={t('group.transition')} icon={Sparkle}>
        <RibbonGallery
          items={list.slice(0, 18)}
          keyOf={(item) => item.id}
          pressed={current?.kind ?? 'none'}
          shown={6}
          testId="slides-transitions"
          cell={(item) => <RibbonButton key={item.id} icon={transitionIcon(item.id)} label={t(`transition.${item.id}`)} size="large" pressed={(current?.kind ?? 'none') === item.id} disabled={!enabled('transition.set')} onClick={() => void run('transition.set', { kind: item.id })} data-testid={`slides-transition-${item.id}`} />}
        />
        <RibbonMenu icon={Sparkle} label={t('allEffects')} size="large">{list.map((item) => <MenuItem key={item.id} icon={transitionIcon(item.id)} label={`${t(`transition.${item.id}`)} (${t(`transitionCategory.${item.category}`)})`} onSelect={() => void run('transition.set', { kind: item.id })} />)}</RibbonMenu>
        <RibbonMenu icon={Zap} label={t('effectOptions')} size="large" disabled={!list.find((item) => item.id === current?.kind)?.options.length}>
          {list.find((item) => item.id === current?.kind)?.options.map((option) => <MenuItem key={option} label={option} onSelect={() => void run('transition.options', { option })} />)}
        </RibbonMenu>
      </RibbonGroup>
      <RibbonGroup label={t('group.timing')} icon={Timer}>
        {/* The duration keeps hundredths typed (0.1 s arrows); After keeps them too (0.25 s arrows). */}
        <RibbonStack>
          <RibbonNumber label={t('duration')} value={current?.kind && current.kind !== 'none' && current.duration != null ? current.duration / 1000 : null} min={0.1} max={59} step={0.1} precision={2} width={120} disabled={!current?.kind || current.kind === 'none'} onCommit={(seconds) => void run('transition.timing', { duration: Math.round(seconds * 1000) })} />
          <Checkbox label={t('onClick')} checked={current?.advanceOnClick ?? true} onChange={(checked) => void run('transition.timing', { advanceOnClick: checked })} />
          <RibbonNumber label={t('after')} value={(current?.advanceAfter ?? 0) / 1000} min={0} max={86400} step={0.25} precision={2} width={120} onCommit={(seconds) => void run('transition.timing', { advanceAfter: Math.round(seconds * 1000) || null })} />
        </RibbonStack>
        <CommandButton command="transition.applyAll" icon={CopyCheck} label={t('applyAll')} size="large" params={{}} />
      </RibbonGroup>
    </>
  )
}
