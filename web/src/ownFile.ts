/**
 * The slides' own file: saved also when some of its media cannot be had or stored, and the person
 * told. A `.pptx` holds its media and lacks one nobody can give; a `.kslide` names them, and would
 * show none the host's store did not take.
 */
import { useEffect, useMemo, useRef } from 'react'
import { toast, type HostConnection, type KitSession, type Strings } from '@kition/sdk/editor'
import type { SlideAssets } from './assets'
import { waitingSave } from './waitingSave'

/** `session`, whose saves wait a moment for media on its way, here or to the host's store (`SlideAssets`). */
export function useOwnFile<T>(host: HostConnection, session: KitSession<T>, assets: SlideAssets | null, t: Strings): KitSession<T> {
  const writes = assets !== null && host.readOnly !== true
  const names = /\.kslide$/i.test(host.init.document.name)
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
  const own = useMemo(
    () => (writes ? waitingSave(save, () => (names ? assets.keepShown() : assets.arrive()), () => leaving.current) : null),
    [writes, names, save, assets],
  )

  // After any save, whoever asked for it: once for as many as the file lacks, or the store.
  const was = useRef(false)
  const told = useRef(0)
  useEffect(() => {
    const saved = was.current && !saving && !dirty
    was.current = saving
    if (!saved || !writes) return
    void (names ? assets.notStored() : assets.lacking()).then((count) => {
      if (count > told.current) toast('error', t(names ? 'savedMediaNotKept' : 'savedWithoutMedia', { count }))
      told.current = count
    }, () => undefined)
  }, [saving, dirty, writes, names, assets, t])
  return useMemo(() => (own ? { ...session, save: own } : session), [own, session])
}
