import { EyeOffIcon as EyeOff, MonitorPlayIcon as MonitorPlay, PlayIcon as Play, PresentationIcon as Presentation, TimerIcon as Timer, ListVideoIcon, MonitorCogIcon } from '@kition/tessera/icons/react'
import { useState } from 'react'
import { Checkbox, MenuItem, RibbonButton, RibbonGroup, RibbonMenu, RibbonStack } from '@kition/base/editor'
import { useSlides } from '../slides'

import { CommandButton } from './common'

/**
 * Slide Show: start the show, set it up, and rehearse its timings from the first slide or the
 * current one (a rehearsal is a show that times each slide).
 */
export function SlideShowTab() {
  const { session, t, view, run, facts } = useSlides()
  // Set Up Show's three checks, on until unticked (the engine is told of the first two).
  const [timings, setTimings] = useState(true)
  const [narrations, setNarrations] = useState(true)
  const [mediaControls, setMediaControls] = useState(true)
  return (
    <>
    <RibbonGroup label={t('group.start')} icon={Play}>
      <RibbonButton icon={Play} label={t('fromBeginning')} size="large" onClick={() => view.present(0)} data-testid="slides-show-start" />
      <RibbonButton icon={MonitorPlay} label={t('fromCurrent')} size="large" onClick={() => view.present(session.state?.current ?? 0)} />
      <RibbonButton icon={Presentation} label={t('presenterView')} size="large" pressed={view.presenter} onClick={() => view.setPresenter(!view.presenter)} />
      <CommandButton command="show.customShow" icon={ListVideoIcon} label={t('customShow')} size="large" ask />
    </RibbonGroup>
    <RibbonGroup label={t('group.setup')} icon={MonitorCogIcon}>
      <CommandButton command="show.setup" icon={MonitorCogIcon} label={t('setupShow')} size="large" ask />
      <CommandButton command="slide.hide" icon={EyeOff} label={t('hideSlide')} size="large" pressed={facts.slides[session.state?.current ?? 0]?.hidden} params={{}} />
    </RibbonGroup>
    <RibbonGroup label={t('group.rehearse')} icon={Timer}>
      <RibbonMenu icon={Timer} label={t('rehearse')} size="large" testId="slides-rehearse">
        <MenuItem icon={Play} label={t('fromBeginning')} onSelect={() => view.present(0, { rehearse: true })} testId="slides-rehearse-start" />
        <MenuItem icon={MonitorPlay} label={t('fromCurrent')} onSelect={() => view.present(session.state?.current ?? 0, { rehearse: true })} testId="slides-rehearse-current" />
      </RibbonMenu>
    </RibbonGroup>
    <RibbonGroup label={t('group.show')} icon={MonitorPlay}><RibbonStack>
      <Checkbox label={t('useTimings')} checked={timings} onChange={(checked) => { setTimings(checked); void run('show.setup', { useTimings: checked }) }} />
      <Checkbox label={t('playNarrations')} checked={narrations} onChange={(checked) => { setNarrations(checked); void run('show.setup', { withoutNarration: !checked }) }} />
      <Checkbox label={t('mediaControls')} checked={mediaControls} onChange={setMediaControls} />
    </RibbonStack></RibbonGroup>
    </>
  )
}
