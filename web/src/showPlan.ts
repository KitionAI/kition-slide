import type { KitEngine } from '@kition/base/editor'
import { useEffect, useState } from 'react'
import { useSlides } from './slides'

/** What the slide show goes through and how, as Set Up Show stores it (the engine's `showPlan`): `slides` are indices, in the show's order. */
export type ShowPlan = {
  slides: number[]
  loop: boolean
  kind: string
  useTimings: boolean
  withoutAnimation: boolean
  withoutNarration: boolean
  showMediaControls: boolean
  /** The custom show it plays, and the names of all of them. */
  customShow: string | null
  customShows: string[]
  /** The first and the last slide of the range it plays, counted from 1; null: every slide. */
  range: { first: number; last: number } | null
}

/** The plan of a show of all `slides` slides, for an engine that does not tell one. */
const everySlide = (slides: number): ShowPlan => ({
  slides: Array.from({ length: slides }, (_, at) => at),
  loop: false,
  kind: 'speaker',
  useTimings: true,
  withoutAnimation: false,
  withoutNarration: false,
  showMediaControls: true,
  customShow: null,
  customShows: [],
  range: null,
})

export const readShowPlan = (doc: KitEngine, slides: number): Promise<ShowPlan> =>
  doc
    .invoke<string>('showPlan')
    .then((json) => JSON.parse(json) as ShowPlan)
    .catch(() => everySlide(slides))

/** The open presentation's plan, read again after every change; null until read. */
export function useShowPlan(): ShowPlan | null {
  const { session } = useSlides()
  const { doc } = session
  const [plan, setPlan] = useState<ShowPlan | null>(null)
  const revision = session.change.revision
  const slides = session.state?.slides ?? 0
  useEffect(() => {
    if (!doc) return
    let stale = false
    void readShowPlan(doc, slides).then((read) => {
      if (!stale) setPlan(read)
    })
    return () => {
      stale = true
    }
  }, [doc, revision, slides])
  return plan
}
