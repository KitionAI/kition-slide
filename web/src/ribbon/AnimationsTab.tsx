import { useEffect, useState } from 'react'
import { ArrowDownIcon as ArrowDown, ArrowUpIcon as ArrowUp, ListVideoIcon as ListVideo, PaintbrushIcon as Paintbrush, PlayIcon as Play, SparklesIcon as Sparkles, TrashIcon as Trash, ZapIcon as Zap, TimerIcon as Timer } from '@kition/tessera/icons/react'
import { Choice, MenuItem, RibbonButton, RibbonGroup, RibbonStack } from '@kition/sdk/editor'
import { useSlides } from '../slides'
import { CommandButton, RibbonMenu, RibbonNumber } from './common'
import { animationIcon } from './motionIcons'
import { RibbonGallery } from './RibbonGallery'

/** The gallery's effects, in its order; All Effects lists every one. */
const GALLERY = ['appear', 'fade', 'fly', 'float', 'split', 'wipe', 'zoom', 'pulse', 'spin', 'growShrink', 'fadeOut', 'flyOut', 'lines']

type Effect = { id: string; label: string; class: string; options: string[] }
type Animation = { shape: number; effect: string; start: string; durationMs: number; delayMs: number }

export function AnimationsTab() {
  const { run, query, session, enabled, facts, view, t } = useSlides()
  const [effects, setEffects] = useState<Effect[]>([])
  const [animations, setAnimations] = useState<Animation[]>([])
  useEffect(() => { void query<Effect[]>('animation.list').then((list) => setEffects(list ?? [])) }, [query])
  useEffect(() => { void query<Animation[]>('animation.get').then((list) => setAnimations(list ?? [])) }, [query, session.change.revision, session.state?.current])
  const selected = facts.selection?.shapes ?? []
  const at = animations.findIndex((animation) => selected.includes(animation.shape))
  const current = at >= 0 ? animations[at] : undefined
  // An effect's name in the person's language (the engine's English if the catalog lacks it).
  const name = (effect: Effect) => t(`animation.${effect.id}`)
  const choose = (effect: Effect, add = false) => void run(add ? 'animation.add' : 'animation.set', { effect: effect.id, class: effect.class })
  const gallery = (add: boolean) => effects.map((effect) => <MenuItem key={effect.id} icon={animationIcon(effect.id)} label={`${name(effect)} (${t(`animationClass.${effect.class}`)})`} disabled={!enabled('animation.set')} onSelect={() => choose(effect, add)} />)
  return <>
    <RibbonGroup label={t('group.preview')} icon={Play}><RibbonButton icon={Play} label={t('preview')} size="large" onClick={() => view.present(session.state?.current ?? 0, { reading: true })} /></RibbonGroup>
    <RibbonGroup label={t('group.animation')} icon={Sparkles}>
      <RibbonGallery
        items={effects.filter((effect) => GALLERY.includes(effect.id))}
        keyOf={(effect) => effect.id}
        pressed={current?.effect ?? null}
        shown={6}
        testId="slides-animations"
        cell={(effect) => <RibbonButton key={effect.id} icon={animationIcon(effect.id)} label={name(effect)} size="large" pressed={current?.effect === effect.id} disabled={!enabled('animation.set')} onClick={() => choose(effect)} data-testid={`slides-animation-${effect.id}`} />}
      />
      <RibbonMenu icon={Sparkles} label={t('allEffects')} size="large">{gallery(false)}</RibbonMenu>
      <CommandButton command="animation.options" icon={Zap} label={t('effectOptions')} size="large" ask />
    </RibbonGroup>
    <RibbonGroup label={t('group.advancedAnimation')} icon={Zap}>
      <RibbonMenu icon={Sparkles} label={t('addAnimation')} size="large">{gallery(true)}</RibbonMenu>
      <RibbonButton icon={ListVideo} label={t('animationPane')} size="large" onClick={() => view.setPane('animation')} />
      <RibbonStack>
        <CommandButton command="animation.timing" icon={Zap} label={t('trigger')} ask />
        <CommandButton command="animation.painter" icon={Paintbrush} label={t('animationPainter')} params={{}} />
        <RibbonButton icon={Trash} label={t('removeAnimation')} disabled={!current || !enabled('animation.remove')} onClick={() => void run('animation.remove', { ids: selected })} data-testid="slides-animation-remove" />
      </RibbonStack>
    </RibbonGroup>
    {/* Duration and delay keep hundredths typed, apart from their 0.25 s arrows. */}
    <RibbonGroup label={t('group.timing')} icon={Timer}><RibbonStack>
      <Choice label={t('start')} disabled={!current} value={current?.start ?? 'onClick'} onChange={(start) => void run('animation.timing', { start })} choices={['onClick', 'withPrevious', 'afterPrevious'].map((value) => [value, t(value)] as const)} />
      {(['durationMs', 'delayMs'] as const).map((field) => <RibbonNumber key={field} label={t(field === 'durationMs' ? 'duration' : 'delay')} value={(current?.[field] ?? 0) / 1000} min={0} max={600} step={0.25} precision={2} width={120} disabled={!current} onCommit={(seconds) => void run('animation.timing', { [field === 'durationMs' ? 'duration' : 'delay']: Math.round(seconds * 1000) })} />)}
    </RibbonStack>
    {/* Reorder: the selected shape's first animation one place earlier or later on the slide. */}
    <RibbonStack>
      <RibbonButton icon={ArrowUp} label={t('moveEarlier')} disabled={at <= 0 || !enabled('animation.move')} onClick={() => void run('animation.move', { index: at, to: at - 1 })} data-testid="slides-animation-earlier" />
      <RibbonButton icon={ArrowDown} label={t('moveLater')} disabled={at < 0 || at >= animations.length - 1 || !enabled('animation.move')} onClick={() => void run('animation.move', { index: at, to: at + 1 })} data-testid="slides-animation-later" />
    </RibbonStack></RibbonGroup>
  </>
}
