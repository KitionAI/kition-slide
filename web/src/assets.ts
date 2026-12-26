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
 * - A `.kslide` names its media and holds none, so before a copy of the slides is written as one
 *   every asset they show is kept, and it is not written while one is not
 *   ([`SlideAssets.writeKept`]).
 * - The slides' own file is saved whatever became of their media, after a wait of a moment for them,
 *   and the person is told what it lacks. A `.pptx` holds its media: what it would lack and the host
 *   may still give is waited for ([`SlideAssets.arrive`]). A `.kslide` names them: what the slides
 *   show goes to the host's store first ([`SlideAssets.keepShown`]), and what the store did not take
 *   ([`SlideAssets.notStored`]) is tried again by the next save.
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
  /** Every asset the slides show whose bytes it has, those of a `.pptx` only looked at included. */
  shown(): Promise<Array<{ asset: string; mime: string }>>
  /** The references of the assets the slides show whose bytes it has not. */
  lacking(): Promise<string[]>
  /** Another number after every change of the slides, whoever made it. */
  revision(): Promise<number>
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

/** A copy that only names its media was not written: `count` of them are not in the host's store, or, at 0, the slides never rested. */
export class NotKept extends Error {
  readonly count: number
  constructor(count: number) {
    super(count ? `${count} assets are not in the host's store` : 'the slides kept changing')
    this.name = 'NotKept'
    this.count = count
  }
}

/** How long a save waits for assets it has not waited for yet, and for those it has, in ms: on their way here, or to the host's store. */
const ARRIVE_MS = 20_000
const AGAIN_MS = 2000
/** How often a copy is written again because the slides changed while it was made. */
const COPY_ROUNDS = 4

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
  /** The assets a save waited for already, to come or to be stored. */
  private readonly awaited = new Set<string>()
  private running: Promise<boolean> | null = null
  private again = false
  private readonly store: AssetStore
  private readonly engine: AssetEngine

  constructor(store: AssetStore, engine: AssetEngine) {
    this.store = store
    this.engine = engine
  }

  /** Called when the engine took bytes, whoever asked for them: what it shows changed. */
  onTook: (() => void) | null = null

  /** Hands the engine what it lacks and keeps what it has; answers whether it took bytes. */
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
      if (took) this.onTook?.()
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

  /** How many assets a file that holds its media would lack, written now. */
  async lacking(): Promise<number> {
    return (await this.engine.lacking()).length
  }

  /**
   * Waits for the assets a file that holds its media would lack: a while the first time, a moment
   * for those a save waited for before. Answers how many it still lacks; nobody may have them.
   */
  async arrive(limit = ARRIVE_MS): Promise<number> {
    const lacking = await this.engine.lacking()
    if (!lacking.length) return 0
    await this.waitFor(lacking, this.sync(), limit)
    return this.lacking()
  }

  /**
   * Gives the host's store a while to take what the slides show, before their own file, which only
   * names it, is saved; a moment when a save waited for the same before.
   */
  async keepShown(limit = ARRIVE_MS): Promise<void> {
    if (!this.store.keeps()) return
    const left = (await this.engine.shown()).filter(({ asset }) => !this.kept.has(asset))
    if (!left.length) return
    const all = async () => {
      for (const { asset, mime } of left) await this.keep(asset, mime)
    }
    await this.waitFor(left.map(({ asset }) => asset), all(), limit)
  }

  /**
   * How many of the assets the slides show are in this editor alone, the host's store having taken
   * none of them: a `.kslide` opened again would not show them. None where the host keeps no
   * assets: media are refused there, and what a file opened there shows it holds itself.
   */
  async notStored(): Promise<number> {
    if (!this.store.keeps()) return 0
    return (await this.engine.shown()).filter(({ asset }) => !this.kept.has(asset)).length
  }

  /** Waits for `work` on `refs` at most `limit`, and a moment when it waited for all of them before. */
  private async waitFor(refs: string[], work: Promise<unknown>, limit: number): Promise<void> {
    const known = refs.every((ref) => this.awaited.has(ref))
    for (const ref of refs) this.awaited.add(ref)
    let timer: ReturnType<typeof setTimeout> | undefined
    const over = new Promise<void>((resolve) => {
      timer = setTimeout(resolve, known ? Math.min(limit, AGAIN_MS) : limit)
    })
    await Promise.race([work.catch(() => undefined), over])
    clearTimeout(timer)
  }

  /**
   * Keeps every asset the slides show in the host's store, before they are written as a file that
   * only names them. Answers how many the store does not hold: that file would show nothing there.
   */
  async keepAll(): Promise<number> {
    await this.arrive()
    let refused = 0
    for (const { asset: ref, mime } of await this.engine.shown()) if (!(await this.keep(ref, mime))) refused++
    return refused + (await this.lacking())
  }

  /**
   * What `write` makes of the slides, a file that only names its media, once each of them is in
   * the host's store. The slides may change while they are kept (a picture dropped in, someone
   * else's change): the file is then written again, a few times at most. [`NotKept`] says why
   * there is none.
   */
  async writeKept(write: () => Promise<Uint8Array>): Promise<Uint8Array> {
    for (let round = 0; round < COPY_ROUNDS; round++) {
      const before = await this.engine.revision()
      const lacking = await this.keepAll()
      if (lacking) throw new NotKept(lacking)
      const bytes = await write()
      if ((await this.engine.revision()) === before) return bytes
    }
    throw new NotKept(0)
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
