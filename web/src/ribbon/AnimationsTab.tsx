import { ArrowDownIcon as ArrowDown, ArrowUpIcon as ArrowUp, ListVideoIcon as ListVideo, PaintbrushIcon as Paintbrush, PlayIcon as Play, SparklesIcon as Sparkles, TrashIcon as Trash, ZapIcon as Zap, TimerIcon as Timer } from '@kition/tessera/icons/react'
import { Checkbox, Choice, MenuItem, RibbonButton, RibbonGroup, RibbonStack } from '@kition/base/editor'
import { MenuGroup } from '@kition/tessera/ui'
import { useAnimations, useEffects, type EffectInfo } from '../motion'
import { useSlides } from '../slides'
import { CommandButton, RibbonMenu, RibbonNumber } from './common'
import { animationIcon } from './motionIcons'
import { AnimationOptionsMenu, TriggerMenu } from './motionMenus'
import { RibbonGallery } from './RibbonGallery'

/** The gallery's effects, in its order; All Effects lists every one. */
const GALLERY = ['appear', 'fade', 'fly', 'float', 'split', 'wipe', 'zoom', 'pulse', 'spin', 'growShrink', 'fadeOut', 'flyOut', 'lines']

/** The animations of the selected objects, or the ones chosen in the pane: their effect, options, trigger and timing. A choice plays on the canvas. */
export function AnimationsTab() {
  const { run, session, enabled, facts, view, t } = useSlides()
  const effects = useEffects()
  const { motion, animations, chosen, byHand, change, keep, now } = useAnimations()
  const slide = session.state?.current ?? 0
  const selected = facts.selection?.shapes ?? []
  const [current] = chosen
  const at = current?.index ?? -1
  const can = enabled('animation.set')
  const effect = effects.find((item) => item.id === current?.effect && item.category === current.category)
  // An effect's name in the person's language (the engine's English if the catalog lacks it).
  const name = (item: EffectInfo) => t(`animation.${item.id}`)
  /** Plays `indexes` when a choice is to be seen at once. */
  const show = (indexes: number[]) => view.previewsChosen && indexes.length > 0 && view.play(slide, { animations: indexes })
  /**
   * Gives the selected objects an effect: in place of the animations chosen by hand, else of all of
   * theirs, or added to them.
   */
  const give = async (item: EffectInfo, add = false) => {
    const effect = { effect: item.id, category: item.category }
    const places = new Set(chosen.map((animation) => animation.index))
    const had = new Set(animations.map((animation) => animation.id))
    if ((await (add ? run('animation.add', effect) : change('animation.set', effect))) === null) return
    const news = (await now()).filter((animation) => (!add && byHand ? places.has(animation.index) : selected.includes(animation.shape) && !(add && had.has(animation.id))))
    keep(news.map((animation) => animation.id))
    show(news.map((animation) => animation.index))
  }
  const options = async (params: Record<string, unknown>) => {
    await change('animation.options', params)
    show(chosen.map((animation) => animation.index))
  }
  const move = (to: number) => {
    keep([current.id])
    void run('animation.move', { index: at, to })
  }
  const categories = [...new Set(effects.map((item) => item.category))]
  const gallery = (add: boolean) => categories.map((category) => (
    <MenuGroup key={category} label={t(`animationClass.${category}`)}>
      {effects.filter((item) => item.category === category).map((item) => <MenuItem key={item.id} icon={animationIcon(item.id)} label={name(item)} checked={!add && current?.effect === item.id} disabled={!can} onSelect={() => void give(item, add)} testId={`slides-animation-${add ? 'add' : 'all'}-${item.id}`} />)}
    </MenuGroup>
  ))
  const hasText = (current?.text ?? '') !== ''
  return <>
    <RibbonGroup label={t('group.preview')} icon={Play}>
      <RibbonButton icon={Play} label={t('preview')} size="large" disabled={!animations.length} onClick={() => view.play(slide, { animations: 'all' })} data-testid="slides-animation-preview" />
      <RibbonStack><Checkbox label={t('motion.autoPreview')} checked={view.autoPreview} onChange={view.setAutoPreview} testId="slides-animation-auto-preview" /></RibbonStack>
    </RibbonGroup>
    <RibbonGroup label={t('group.animation')} icon={Sparkles}>
      <RibbonGallery
        items={GALLERY.flatMap((id) => effects.find((item) => item.id === id) ?? [])}
        keyOf={(item) => item.id}
        pressed={current?.effect ?? null}
        shown={6}
        testId="slides-animations"
        cell={(item) => <RibbonButton key={item.id} icon={animationIcon(item.id)} label={name(item)} size="large" pressed={current?.effect === item.id} disabled={!can} onClick={() => void give(item)} data-testid={`slides-animation-${item.id}`} />}
      />
      <RibbonMenu icon={Sparkles} label={t('allEffects')} size="large" testId="slides-animations-all">{gallery(false)}</RibbonMenu>
      <AnimationOptionsMenu animation={current} effect={effect} hasText={hasText} disabled={!enabled('animation.options')} onPick={(params) => void options(params)} onMore={() => view.setPane('animation')} />
    </RibbonGroup>
    <RibbonGroup label={t('group.advancedAnimation')} icon={Zap}>
      <RibbonMenu icon={Sparkles} label={t('addAnimation')} size="large" testId="slides-animations-add">{gallery(true)}</RibbonMenu>
      <RibbonButton icon={ListVideo} label={t('animationPane')} size="large" pressed={view.pane === 'animation'} onClick={() => view.setPane(view.pane === 'animation' ? null : 'animation')} data-testid="slides-animation-pane" />
      <RibbonStack>
        <TriggerMenu animation={current} shapes={motion.shapes} disabled={!enabled('animation.timing')} onPick={(trigger) => void change('animation.timing', { trigger })} />
        <CommandButton command="animation.painter" icon={Paintbrush} label={t('animationPainter')} params={{}} />
        <RibbonButton icon={Trash} label={t('removeAnimation')} disabled={!current || !enabled('animation.remove')} onClick={() => void change('animation.remove', {})} data-testid="slides-animation-remove" />
      </RibbonStack>
    </RibbonGroup>
    {/* Duration and delay keep hundredths typed, apart from their 0.25 s arrows. */}
    <RibbonGroup label={t('group.timing')} icon={Timer}><RibbonStack>
      <Choice label={t('start')} disabled={!current || !enabled('animation.timing')} value={current?.start ?? 'onClick'} onChange={(start) => void change('animation.timing', { start })} choices={(['onClick', 'withPrevious', 'afterPrevious'] as const).map((value) => [value, t(value)] as const)} testId="slides-animation-start" />
      {(['duration', 'delay'] as const).map((field) => <RibbonNumber key={field} label={t(field)} value={current ? current[field] / 1000 : null} mixed={chosen.some((animation) => animation[field] !== current?.[field])} min={0} max={600} step={0.25} precision={2} width={150} disabled={!current} onCommit={(seconds) => void change('animation.timing', { [field]: Math.round(seconds * 1000) })} testId={`slides-animation-${field}`} />)}
    </RibbonStack>
    {/* Reorder: the first chosen animation one place earlier or later on the slide. */}
    <RibbonStack>
      <RibbonButton icon={ArrowUp} label={t('moveEarlier')} disabled={at <= 0 || !enabled('animation.move')} onClick={() => move(at - 1)} data-testid="slides-animation-earlier" />
      <RibbonButton icon={ArrowDown} label={t('moveLater')} disabled={at < 0 || at >= animations.length - 1 || !enabled('animation.move')} onClick={() => move(at + 1)} data-testid="slides-animation-later" />
    </RibbonStack></RibbonGroup>
  </>
}
