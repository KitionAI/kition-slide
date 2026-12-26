/** The slides' own file where it holds its media (a `.pptx`): saved without a picture nobody can give, and the person told. */
import { useEffect, useMemo, useRef } from 'react'
import { toast, type HostConnection, type KitSession, type Strings } from '@kition/sdk/editor'
import type { SlideAssets } from './assets'
import { waitingSave } from './waitingSave'

/** `session`, whose saves wait a moment for media on its way (`SlideAssets.arrive`). */
export function useOwnFile<T>(host: HostConnection, session: KitSession<T>, assets: SlideAssets | null, t: Strings): KitSession<T> {
  // A `.kslide` names what is not here as before: its save lacks nothing.
  const holds = assets !== null && host.readOnly !== true && !/\.kslide$/i.test(host.init.document.name)
  const { save, saving, dirty } = session
  // The page is going away: its last save goes out at once.
  const leaving = useRef(false)
  useEffect(() => {
    const go = () => { leaving.current = true }
    const back = () => { leaving.current = false }
    // Captured: before the frame's own listener, which saves.
    window.addEventListener('pagehide', go, true)
    window.addEventListener('pageshow', back)
    return () => {
      window.removeEventListener('pagehide', go, true)
      window.removeEventListener('pageshow', back)
    }
  }, [])
  const own = useMemo(() => (holds ? waitingSave(save, () => assets.arrive(), () => leaving.current) : null), [holds, save, assets])

  // After any save, whoever asked for it: once for as many as the file lacks.
  const was = useRef(false)
  const told = useRef(0)
  useEffect(() => {
    const saved = was.current && !saving && !dirty
    was.current = saving
    if (!saved || !holds) return
    void assets.lacking().then((count) => {
      if (count > told.current) toast('error', t('savedWithoutMedia', { count }))
      told.current = count
    }, () => undefined)
  }, [saving, dirty, holds, assets, t])
  return useMemo(() => (own ? { ...session, save: own } : session), [own, session])
}
