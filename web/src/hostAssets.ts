import { getAsset, hostKeepsAssets, putAsset, toast, type HostConnection } from '@kition/base/editor'
import { MediaUnavailable, keepMedia, type AssetStore } from './assets'

/** The host's asset services as assets.ts takes them. */
export function hostAssetStore(host: HostConnection): AssetStore {
  return { keeps: () => hostKeepsAssets(host), put: (bytes, mime, name) => putAsset(host, bytes, mime, name), get: (ref) => getAsset(host, ref) }
}

/**
 * Keeps picked media in the host's store before it is inserted (assets.ts): answers whether it
 * was kept. Where the host keeps no assets, or keeping fails, the person is told and nothing is
 * inserted.
 */
export async function keptForInsert(host: HostConnection, bytes: ArrayBuffer | Uint8Array, name: string | undefined, t: (key: string) => string): Promise<boolean> {
  try {
    await keepMedia(hostAssetStore(host), bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes), t('mediaUnavailable'), name)
    return true
  } catch (error) {
    toast('error', error instanceof MediaUnavailable ? error.message : t('mediaKeepFailed'))
    return false
  }
}
