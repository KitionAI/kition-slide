import { Button, Panel } from '@kition/sdk/editor'
import { useSlides } from './slides'

export function MasterPanel() {
  const { session, run, t } = useSlides()
  const state = session.state
  return <Panel side="left" className="slides-slides" testId="slides-master-list" bodyProps={{ className: 'slides-slides-list' }}>
    {state?.masters.map((master) => <section key={master.index}>
      <Button className="slides-layout-item" aria-pressed={state.target.kind === 'master' && state.target.master === master.index} onClick={() => void run('view.slideMaster', { master: master.index, layout: null })}>{master.name || t('slideMaster')}</Button>
      {master.layouts.map((layout) => <Button className="slides-layout-item" key={layout.index} aria-pressed={state.target.master === master.index && state.target.layout === layout.index} onClick={() => void run('view.slideMaster', { master: master.index, layout: layout.index })}>{layout.name}</Button>)}
    </section>)}
  </Panel>
}
