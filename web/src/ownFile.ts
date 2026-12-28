/**
 * The slides' own file: saved also when some of its media cannot be had or stored, and the person
 * told. A `.pptx` holds its media and lacks one nobody can give; a `.kslide` names them, and would
 * show none the host's store did not take.
 */
import { useCallback, useEffect, useMemo, useRef } from 'react'
import { toast, type HostConnection, type KitSession, type Strings } from '@kition/base/editor'
import type { SlideAssets } from './assets'
import { savedThreadNotice } from './exportNote'
import { waitingSave } from './waitingSave'

/**
 * `session`, whose saves wait a moment for media on its way, here or to the host's store
 * (`SlideAssets`): the person's and the editor's own, and those the host asks for, which wait for
 * the work a session holds (`hold`). The save an agent asks for with its commands does not wait; it
 * is looked over like any other once the file is written.
 */
export function useOwnFile<T>(host: HostConnection, session: KitSession<T>, assets: SlideAssets | null, t: Strings): KitSession<T> {
  const writes = assets !== null && host.readOnly !== true
  const names = /\.kslide$/i.test(host.init.document.name)
  const { save, saving, dirty, hold, doc } = session
  const toldThreads = useMemo(() => new Set<string>(), [doc])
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
  const media = useMemo(
    () => (writes ? { ready: async () => void (await (names ? assets.keepShown() : assets.arrive())), missing: () => assets.missing(names), told: new Set<string>() } : null),
    [writes, names, assets],
  )

  // While there is unsaved work, a save that goes past `own` waits for its media too.
  const release = useRef<() => void>(() => undefined)
  useEffect(() => {
    if (!media || !dirty || saving) return undefined
    const done = hold(async () => {
      // Brought in: the document is held no more when this save has written it.
      done()
      if (!leaving.current) await media.ready()
    })
    release.current = done
    return done
  }, [media, dirty, saving, hold])

  /** Tells the person what the file just written is without, once for each. */
  const tell = useCallback(async () => {
    if (doc && !names) {
      const read = async () => JSON.parse(await doc.invoke<string>('unheldThreads')) as string[]
      const notice = await savedThreadNotice(t, host.kdmState, read, toldThreads).catch(() => null)
      if (notice) toast('warning', notice)
    }
    const missing = media ? await media.missing().catch(() => null) : null
    if (!media || !missing) return
    if (missing.some((ref) => !media.told.has(ref))) toast('error', t(names ? 'savedMediaNotKept' : 'savedWithoutMedia', { count: missing.length }))
    media.told = new Set(missing)
  }, [media, names, t, doc, host.kdmState, toldThreads])
  const own = useMemo(() => {
    if (!media) return null
    const waited = waitingSave((options) => {
      release.current()
      return save(options)
    }, media.ready, () => leaving.current)
    return async (options?: { auto?: boolean }) => {
      const answer = await waited(options)
      void tell()
      return answer
    }
  }, [media, save, tell])
  // After a save somebody else asked for.
  const was = useRef(false)
  useEffect(() => {
    const saved = was.current && !saving && !dirty
    was.current = saving
    if (saved) void tell()
  }, [saving, dirty, tell])
  return useMemo(() => (own ? { ...session, save: own } : session), [own, session])
}
