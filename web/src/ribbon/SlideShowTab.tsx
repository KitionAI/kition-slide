import { EyeOffIcon as EyeOff, MonitorPlayIcon as MonitorPlay, PlayIcon as Play, PresentationIcon as Presentation, TimerIcon as Timer, ListVideoIcon, MonitorCogIcon } from '@kition/tessera/icons/react'
import { Checkbox, CommandItem, MenuItem, MenuSeparator, RibbonButton, RibbonGroup, RibbonMenu, RibbonStack } from '@kition/base/editor'
import { useShowPlan } from '../showPlan'
import { useSlides } from '../slides'

import { CommandButton } from './common'

/**
 * Slide Show: start the show, set it up (all the slides or a custom show, its timings, narrations
 * and media controls, as the presentation stores them), and rehearse its timings from the first
 * slide or the current one (a rehearsal is a show that times each slide).
 */
export function SlideShowTab() {
  const { session, t, view, run, facts } = useSlides()
  const plan = useShowPlan()
  return (
    <>
    <RibbonGroup label={t('group.start')} icon={Play}>
      <RibbonButton icon={Play} label={t('fromBeginning')} size="large" onClick={() => view.present(null)} data-testid="slides-show-start" />
      <RibbonButton icon={MonitorPlay} label={t('fromCurrent')} size="large" onClick={() => view.present(session.state?.current ?? 0)} />
      <RibbonButton icon={Presentation} label={t('presenterView')} size="large" pressed={view.presenter} onClick={() => view.setPresenter(!view.presenter)} />
      <RibbonMenu icon={ListVideoIcon} label={t('customShow')} size="large" testId="slides-custom-show">
        <MenuItem label={t('show.everySlide')} checked={!plan?.customShow && !plan?.range} onSelect={() => void run('show.setup', { customShow: null, range: null })} testId="slides-custom-show-none" />
        {plan?.customShows.map((name) => (
          <MenuItem key={name} label={name} checked={plan.customShow === name} onSelect={() => void run('show.setup', { customShow: name })} />
        ))}
        <MenuSeparator />
        <CommandItem command="show.customShow" ask />
      </RibbonMenu>
    </RibbonGroup>
    <RibbonGroup label={t('group.setup')} icon={MonitorCogIcon}>
      <CommandButton command="show.setup" icon={MonitorCogIcon} label={t('setupShow')} size="large" ask />
      <CommandButton command="slide.hide" icon={EyeOff} label={t('hideSlide')} size="large" pressed={facts.slides[session.state?.current ?? 0]?.hidden} params={{}} />
    </RibbonGroup>
    <RibbonGroup label={t('group.rehearse')} icon={Timer}>
      <RibbonMenu icon={Timer} label={t('rehearse')} size="large" testId="slides-rehearse">
        <MenuItem icon={Play} label={t('fromBeginning')} onSelect={() => view.present(null, { rehearse: true })} testId="slides-rehearse-start" />
        <MenuItem icon={MonitorPlay} label={t('fromCurrent')} onSelect={() => view.present(session.state?.current ?? 0, { rehearse: true })} testId="slides-rehearse-current" />
      </RibbonMenu>
    </RibbonGroup>
    <RibbonGroup label={t('group.show')} icon={MonitorPlay}><RibbonStack>
      <Checkbox label={t('useTimings')} checked={plan?.useTimings ?? true} onChange={(checked) => void run('show.setup', { useTimings: checked })} />
      <Checkbox label={t('playNarrations')} checked={!plan?.withoutNarration} onChange={(checked) => void run('show.setup', { withoutNarration: !checked })} />
      <Checkbox label={t('mediaControls')} checked={plan?.showMediaControls ?? true} onChange={(checked) => void run('show.setup', { showMediaControls: checked })} />
    </RibbonStack></RibbonGroup>
    </>
  )
}
