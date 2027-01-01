import { useEffect, useState } from 'react'
import { CopyCheckIcon as CopyCheck, SparkleIcon as Sparkle, PlayIcon as Play, ZapIcon as Zap, TimerIcon as Timer } from '@kition/tessera/icons/react'
import { Checkbox, RibbonButton, RibbonGroup, RibbonStack, MenuItem } from '@kition/base/editor'
import { MenuGroup } from '@kition/tessera/ui'
import { optionName, useSlideMotion } from '../motion'
import { useSlides } from '../slides'
import { CommandButton, RibbonMenu, RibbonNumber } from './common'
import { transitionIcon } from './motionIcons'
import { SoundMenu } from './motionMenus'
import { RibbonGallery } from './RibbonGallery'

type Transition = { id: string; label: string; category: string; duration: number; options: string[] }

/** How the slide comes in: the gallery with each effect's options, its sound and duration, what goes on to the next slide, and Apply To All. A choice plays on the canvas. */
export function TransitionsTab() {
  const { run, enabled, query, t, session, view } = useSlides()
  const [list, setList] = useState<Transition[]>([])
  const { transition: current } = useSlideMotion()
  const index = session.state?.current ?? 0
  useEffect(() => {
    void query<Transition[]>('transition.list').then((value) => value && setList(value))
  }, [query])
  const can = enabled('transition.set')
  const kind = current?.kind ?? 'none'
  const moves = kind !== 'none'
  const options = list.find((item) => item.id === kind)?.options ?? []
  /** Runs a command on the slide's transition, then shows how it comes in now. */
  const set = async (command: string, params: Record<string, unknown>) => {
    if ((await run(command, params)) !== null && view.previewsChosen && params.kind !== 'none') view.play(index, { transition: true })
  }
  const categories = [...new Set(list.map((item) => item.category))]
  return (
    <>
      <RibbonGroup label={t('group.preview')} icon={Play}>
        <RibbonButton icon={Play} label={t('preview')} size="large" disabled={!moves && !current?.sound} onClick={() => view.play(index, { transition: true })} data-testid="slides-transition-preview" />
        <RibbonStack><Checkbox label={t('motion.autoPreview')} checked={view.autoPreview} onChange={view.setAutoPreview} testId="slides-transition-auto-preview" /></RibbonStack>
      </RibbonGroup>
      <RibbonGroup label={t('group.transition')} icon={Sparkle}>
        <RibbonGallery
          items={list.slice(0, 18)}
          keyOf={(item) => item.id}
          pressed={kind}
          shown={6}
          testId="slides-transitions"
          cell={(item) => <RibbonButton key={item.id} icon={transitionIcon(item.id)} label={t(`transition.${item.id}`)} size="large" pressed={kind === item.id} disabled={!can} onClick={() => void set('transition.set', { kind: item.id })} data-testid={`slides-transition-${item.id}`} />}
        />
        <RibbonMenu icon={Sparkle} label={t('allEffects')} size="large" testId="slides-transitions-all">
          {categories.map((category) => (
            <MenuGroup key={category} label={t(`transitionCategory.${category}`)}>
              {list.filter((item) => item.category === category).map((item) => <MenuItem key={item.id} icon={transitionIcon(item.id)} label={t(`transition.${item.id}`)} checked={kind === item.id} disabled={!can} onSelect={() => void set('transition.set', { kind: item.id })} testId={`slides-transitions-all-${item.id}`} />)}
            </MenuGroup>
          ))}
        </RibbonMenu>
        <RibbonMenu icon={Zap} label={t('effectOptions')} size="large" disabled={!options.length || !enabled('transition.options')} testId="slides-transition-options">
          {options.map((option) => <MenuItem key={option} label={optionName(t, kind, 'transition', option)} checked={current?.option === option} onSelect={() => void set('transition.options', { option })} testId={`slides-transition-option-${option || 'plain'}`} />)}
        </RibbonMenu>
      </RibbonGroup>
      <RibbonGroup label={t('group.timing')} icon={Timer}>
        {/* The duration keeps hundredths typed (0.1 s arrows); After keeps them too (0.25 s arrows). */}
        <RibbonStack>
          <SoundMenu sound={current?.sound ?? null} disabled={!enabled('transition.sound')} onPick={(params) => void set('transition.sound', params)} testId="slides-transition-sound" />
          <RibbonNumber label={t('duration')} value={moves && current?.duration != null ? current.duration / 1000 : null} min={0.1} max={59} step={0.1} precision={2} width={150} disabled={!moves} onCommit={(seconds) => void run('transition.timing', { duration: Math.round(seconds * 1000) })} testId="slides-transition-duration" />
        </RibbonStack>
        <RibbonStack>
          <Checkbox label={t('onClick')} checked={current?.advanceOnClick ?? true} disabled={!enabled('transition.timing')} onChange={(checked) => void run('transition.timing', { advanceOnClick: checked })} testId="slides-transition-on-click" />
          {/* At once (0 s) is not the same as never: the check says which. */}
          <Checkbox label={t('motion.advanceAuto')} checked={current?.advanceAfter != null} disabled={!enabled('transition.timing')} onChange={(checked) => void run('transition.timing', { advanceAfter: checked ? 0 : null })} testId="slides-transition-auto" />
          <RibbonNumber label={t('after')} value={current?.advanceAfter != null ? current.advanceAfter / 1000 : null} min={0} max={86400} step={0.25} precision={2} width={150} disabled={!enabled('transition.timing')} onCommit={(seconds) => void run('transition.timing', { advanceAfter: Math.round(seconds * 1000) })} testId="slides-transition-after" />
        </RibbonStack>
        <CommandButton command="transition.applyAll" icon={CopyCheck} label={t('applyAll')} size="large" params={{}} />
      </RibbonGroup>
    </>
  )
}
