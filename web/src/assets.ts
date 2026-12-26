/**
 * The slides' media (pictures, sound, video, embedded fonts, package parts kept verbatim) in the
 * host's asset store (Kit UI protocol section 7k, `asset.put` and `asset.get`; the kit asset
 * standard). The KDM state names them `kition-asset:<sha256>` and a change carries only that
 * reference, never the bytes: the host keeps the bytes (on the person's machine in the
 * workspace's `.kition/objects/`, on Kition One in its object store).
 *
 * - Every asset the slides name is kept in the host's store once ([`SlideAssets.sync`]): media
 *   inserted, pasted or dropped, and what a `.pptx` or `.kslide` brought when it was opened. The
 *   media a `.pptx` brought goes there with the first change (the engine's `assetsToKeep`): until
 *   then nothing but the file names it, and looking at a presentation of several hundred MB copies
 *   nothing. A picture, video or sound inserted, pasted or dropped is kept first ([`keepMedia`]), and
 *   refused with the person's notice where the host keeps no assets ([`MediaUnavailable`]).
 * - A `.kslide` names its media and holds none, so before the slides are written as one every asset
 *   they name is kept ([`SlideAssets.keepAll`]), and it is not written while one is not.
 * - The engine draws pictures and plays media itself, so it is handed the bytes of those it shows
 *   and lacks (a collaborator's picture, slides opened from their KDM state), read from the host
 *   (`wantedAssets`, then `addAsset`; not an edit).
 *
 * The host and the engine come in as plain functions, so this module runs without a browser.
 */

/** The host's asset services, as the SDK offers them (`hostKeepsAssets`, `putAsset`, `getAsset`). */
export type AssetStore = {
  keeps(): boolean
  put(bytes: Uint8Array, mime: string, name?: string): Promise<string | null>
  get(ref: string): Promise<{ bytes: ArrayBuffer; mime: string } | null>
}

/** The engine's asset members. */
export type AssetEngine = {
  /** `[{asset, mime}]`: every asset the host is to keep for the slides, as asset references. */
  assets(): Promise<Array<{ asset: string; mime: string }>>
  /** Every asset the slides name, a `.pptx` only looked at included. */
  all(): Promise<Array<{ asset: string; mime: string }>>
  /** The bytes of one, when the slides hold them (else empty). */
  bytes(ref: string): Promise<Uint8Array>
  /** The references of the assets it shows and lacks. */
  wanted(): Promise<string[]>
  /** Hands it an asset's bytes; answers whether what it shows changed. */
  give(ref: string, bytes: Uint8Array): Promise<boolean>
}

/** Media refused because the host keeps no assets; its message is the person's notice. */
export class MediaUnavailable extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'MediaUnavailable'
  }
}

/** The picture types the editor names by their first bytes. */
export function pictureMime(bytes: Uint8Array): string {
  const starts = (...head: number[]) => head.every((byte, i) => bytes[i] === byte)
  if (starts(0x89, 0x50, 0x4e, 0x47)) return 'image/png'
  if (starts(0xff, 0xd8)) return 'image/jpeg'
  if (starts(0x47, 0x49, 0x46, 0x38)) return 'image/gif'
  if (starts(0x52, 0x49, 0x46, 0x46) && bytes[8] === 0x57 && bytes[9] === 0x45 && bytes[10] === 0x42 && bytes[11] === 0x50) return 'image/webp'
  if (starts(0x42, 0x4d)) return 'image/bmp'
  return 'application/octet-stream'
}

/** The MIME type of a picture, video or sound file: by its first bytes, else by its name. */
export function mediaMime(bytes: Uint8Array, name?: string): string {
  const named = pictureMime(bytes)
  if (named !== 'application/octet-stream') return named
  const ext = (name ?? '').split('.').pop()?.toLowerCase() ?? ''
  const byExt: Record<string, string> = {
    svg: 'image/svg+xml',
    mp4: 'video/mp4',
    webm: 'video/webm',
    mov: 'video/quicktime',
    mp3: 'audio/mpeg',
    wav: 'audio/wav',
    m4a: 'audio/mp4',
    ogg: 'audio/ogg',
    flac: 'audio/flac',
  }
  return byExt[ext] ?? 'application/octet-stream'
}

/**
 * Keeps a picture's, video's or sound's bytes in the host's store before it is inserted: answers
 * its reference. Refused with `unavailable` (the person's notice) where the host keeps no assets:
 * the bytes never go into the slides instead.
 */
export async function keepMedia(store: AssetStore, bytes: Uint8Array, unavailable: string, name?: string): Promise<string> {
  if (!store.keeps()) throw new MediaUnavailable(unavailable)
  if (bytes.byteLength === 0) throw new Error('the file is empty')
  const ref = await store.put(bytes, mediaMime(bytes, name), name)
  if (!ref) throw new MediaUnavailable(unavailable)
  return ref
}

/**
 * Keeps the slides' assets in the host's store and hands the engine the ones it lacks. One `sync`
 * runs at a time; a call made meanwhile runs once more after it.
 */
export class SlideAssets {
  private readonly kept = new Set<string>()
  private running: Promise<boolean> | null = null
  private again = false
  private readonly store: AssetStore
  private readonly engine: AssetEngine

  constructor(store: AssetStore, engine: AssetEngine) {
    this.store = store
    this.engine = engine
  }

  /** Answers whether the engine took bytes (what it shows changed). */
  sync(): Promise<boolean> {
    if (this.running) {
      this.again = true
      return this.running
    }
    const run = async () => {
      let took = false
      do {
        this.again = false
        took = (await this.once()) || took
      } while (this.again)
      return took
    }
    this.running = run().finally(() => {
      this.running = null
    })
    return this.running
  }

  /** Marks `ref` as kept in the host's store already (media kept before it was inserted). */
  keptAlready(ref: string): void {
    this.kept.add(ref)
  }

  /**
   * Keeps every asset the slides name in the host's store, before they are written as a file that
   * only names them. Answers how many the store does not hold: that file would show nothing there.
   */
  async keepAll(): Promise<number> {
    await this.sync()
    const lacking = new Set(await this.engine.wanted())
    for (const { asset: ref, mime } of await this.engine.all()) {
      if (!(await this.keep(ref, mime))) lacking.add(ref)
    }
    return lacking.size
  }

  /** Whether the host's store holds `ref`, put there now unless it was before. */
  private async keep(ref: string, mime: string): Promise<boolean> {
    if (this.kept.has(ref)) return true
    if (!this.store.keeps()) return false
    const bytes = await this.engine.bytes(ref).catch(() => new Uint8Array())
    if (bytes.byteLength && (await this.store.put(bytes, mime).catch(() => null)) === ref) this.kept.add(ref)
    return this.kept.has(ref)
  }

  private async once(): Promise<boolean> {
    if (!this.store.keeps()) return false
    for (const { asset, mime } of await this.engine.assets().catch(() => [])) await this.keep(asset, mime)
    let took = false
    for (const ref of await this.engine.wanted().catch(() => [] as string[])) {
      const asset = await this.store.get(ref).catch(() => null)
      if (!asset) continue
      this.kept.add(ref)
      if (await this.engine.give(ref, new Uint8Array(asset.bytes)).catch(() => false)) took = true
    }
    return took
  }
}
