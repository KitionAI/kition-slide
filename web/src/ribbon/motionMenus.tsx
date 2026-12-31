import { FolderOpenIcon, SlidersHorizontalIcon, Volume2Icon, ZapIcon } from '@kition/tessera/icons/react'
import { MenuItem, MenuSeparator, base64, toast } from '@kition/base/editor'
import { keptForInsert } from '../hostAssets'
import { SOUNDS, optionName, soundName, type EffectInfo, type MotionSound, type SlideAnimation, type SlideMotion } from '../motion'
import { useSlides } from '../slides'
import { RibbonMenu } from './common'

/** The ways a text comes in, as `animation.options` takes them. */
export const TEXT_BUILDS = ['asOne', 'byParagraph', 'byWord', 'byLetter'] as const

/**
 * The sound of a transition or an animation: none, one of the kit's own, or a file the host picks.
 * `onPick` gets the parameters of `transition.sound` and `animation.sound`.
 */
export function SoundMenu({ sound, named = false, disabled, onPick, testId }: { sound: MotionSound | null; /** Something beside it says what it is: without a sound it says so. */ named?: boolean; disabled?: boolean; onPick: (params: Record<string, unknown>) => void; testId: string }) {
  const { host, t } = useSlides()
  const other = async () => {
    try {
      const path = await host.pick('audio', ['mp3', 'wav', 'm4a', 'ogg', 'flac'])
      if (!path) return
      const { bytes } = await host.files.read(path)
      const name = path.split('/').pop()
      // Kept in the host's asset store first; a host that keeps none takes no media (assets.ts).
      if (await keptForInsert(host, bytes, name, t)) onPick({ data: base64(bytes), name })
    } catch (error) {
      toast('error', t('commandFailed'), error instanceof Error ? error.message : String(error))
    }
  }
  const own = SOUNDS.find((name) => sound?.name === `${name}.wav`)
  return (
    <RibbonMenu icon={Volume2Icon} label={sound || named ? soundName(t, sound) : t('motion.sound')} disabled={disabled} testId={testId}>
      <MenuItem label={t('sound.none')} checked={!sound} onSelect={() => onPick({ sound: null })} testId={`${testId}-none`} />
      <MenuSeparator />
      {SOUNDS.map((name) => <MenuItem key={name} label={t(`sound.${name}`)} checked={own === name} onSelect={() => onPick({ sound: name })} testId={`${testId}-${name}`} />)}
      {sound && !own ? <MenuItem label={sound.name} checked onSelect={() => undefined} /> : null}
      {host.init.capabilities.includes('pick-file') ? <><MenuSeparator /><MenuItem icon={FolderOpenIcon} label={t('sound.other')} onSelect={() => void other()} testId={`${testId}-other`} /></> : null}
    </RibbonMenu>
  )
}

/** Effect Options of the chosen animations, which play `effect`: where it goes, a wheel's spokes, how a text comes in, and the pane with the rest. */
export function AnimationOptionsMenu({ animation, effect, hasText, disabled, onPick, onMore }: { animation: SlideAnimation | undefined; effect: EffectInfo | undefined; hasText: boolean; disabled: boolean; onPick: (params: Record<string, unknown>) => void; onMore: () => void }) {
  const { t } = useSlides()
  const options = effect?.options ?? []
  const spokes = effect?.spokes ?? []
  return (
    <RibbonMenu icon={ZapIcon} label={t('effectOptions')} size="large" disabled={disabled || !animation} testId="slides-animation-options">
      {animation ? <>
        {options.map((option) => <MenuItem key={option} label={optionName(t, animation.effect, animation.category, option)} checked={animation.option === option} onSelect={() => onPick({ option })} testId={`slides-animation-option-${option}`} />)}
        {spokes.map((count) => <MenuItem key={count} label={count === 1 ? t('motion.spoke') : t('motion.spokes', { count })} checked={(animation.spokes ?? 1) === count} onSelect={() => onPick({ spokes: count })} />)}
        {hasText && animation.category !== 'media' ? <>
          {options.length || spokes.length ? <MenuSeparator /> : null}
          {TEXT_BUILDS.map((build) => <MenuItem key={build} label={t(`motion.text.${build}`)} checked={animation.textBuild === build} onSelect={() => onPick({ textBuild: build })} testId={`slides-animation-text-${build}`} />)}
        </> : null}
        {options.length || spokes.length || hasText ? <MenuSeparator /> : null}
        <MenuItem icon={SlidersHorizontalIcon} label={t('motion.moreOptions')} onSelect={onMore} testId="slides-animation-options-more" />
      </> : null}
    </RibbonMenu>
  )
}

/** What starts the chosen animations: the slide's click order, or a click on one of its shapes. */
export function TriggerMenu({ animation, shapes, disabled, onPick }: { animation: SlideAnimation | undefined; shapes: SlideMotion['shapes']; disabled: boolean; onPick: (trigger: number | null) => void }) {
  const { t } = useSlides()
  return (
    <RibbonMenu icon={ZapIcon} label={t('trigger')} disabled={disabled || !animation} testId="slides-animation-trigger">
      <MenuItem label={t('motion.noTrigger')} checked={animation?.trigger == null} onSelect={() => onPick(null)} testId="slides-animation-trigger-none" />
      <MenuSeparator />
      {shapes.map((shape) => <MenuItem key={shape.id} label={t('motion.onClickOf', { name: shape.text || shape.name })} checked={animation?.trigger === shape.id} onSelect={() => onPick(shape.id)} testId={`slides-animation-trigger-${shape.id}`} />)}
    </RibbonMenu>
  )
}
