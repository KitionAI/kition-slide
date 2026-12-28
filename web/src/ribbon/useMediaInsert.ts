import { base64, toast } from '@kition/base/editor'
import { useSlides } from '../slides'
import { keptForInsert } from '../hostAssets'

/** Media bytes are picked and read only through the host, as with pictures. */
export function useMediaInsert(kind: 'audio' | 'video') {
  const { host, run, t, enabled } = useSlides()
  const can = host.init.capabilities.includes('pick-file') && enabled(`${kind}.insert`)
  const insert = async () => {
    try {
      const path = await host.pick(kind, kind === 'audio' ? ['mp3', 'wav', 'm4a', 'ogg', 'flac'] : ['mp4', 'webm', 'mov'])
      if (!path) return
      const { bytes } = await host.files.read(path)
      const name = path.split('/').pop()
      // Kept in the host's asset store first; a host that keeps none takes no media (assets.ts).
      if (!(await keptForInsert(host, bytes, name, t))) return
      await run(`${kind}.insert`, { data: base64(bytes), name })
    } catch (error) {
      toast('error', t('commandFailed'), error instanceof Error ? error.message : String(error))
    }
  }
  return { can, insert }
}
