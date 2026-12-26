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
 *   and the person is told what it lacks ([`SlideAssets.missing`]: of the file as it was written). A
 *   `.pptx` holds its media: what it would lack and the host may still give is waited for
 *   ([`SlideAssets.arrive`]). A `.kslide` names them: what the slides show goes to the host's store
 *   first ([`SlideAssets.keepShown`]), and once more what was put in while the file was written; what
 *   the store did not take is tried again by the next save.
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
  /** Hands it an asset's bytes, refused when they are another's; answers whether what it shows changed. */
  give(ref: string, bytes: Uint8Array): Promise<boolean>
  /** Every asset the slides' own file names and does not hold, as it was written last. */
  unheld(): Promise<Array<{ asset: string; mime: string }>>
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
/** How long one asset may take to the host's store or from it, in ms: one that never comes holds up no other. */
const TRANSFER_MS = 20_000
/** How many assets go to the store at once, and how many come from it. */
const AT_ONCE = 4
/** When what did not go or come is tried again on its own, in ms after each time it failed. */
const RETRY_MS = [5000, 20_000, 60_000]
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

type Asset = { asset: string; mime: string }

/** A timer that never keeps a page's process alive by itself (Node's, which runs the tests). */
function later(run: () => void, ms: number) {
  const timer = setTimeout(run, ms)
  ;(timer as unknown as { unref?: () => void }).unref?.()
  return timer
}

/** At most `AT_ONCE` works at a time, the others in the order they came. */
class Gate {
  private free = AT_ONCE
  private readonly queue: Array<() => void> = []

  async through<T>(work: () => Promise<T>): Promise<T> {
    if (this.free) this.free--
    else await new Promise<void>((resolve) => this.queue.push(resolve))
    try {
      return await work()
    } finally {
      const next = this.queue.shift()
      if (next) next()
      else this.free++
    }
  }
}

/**
 * Keeps the slides' assets in the host's store and hands the engine the ones it lacks. Each asset
 * goes once, whoever asks for it meanwhile, on its own and in its own time (`TRANSFER_MS`): one that
 * never comes holds up no other, and what failed is tried again after a while.
 */
export class SlideAssets {
  private readonly kept = new Set<string>()
  /** The assets a save waited for already, to come or to be stored. */
  private readonly awaited = new Set<string>()
  /** The assets on their way now, to the store (`put <ref>`) and from it (`get <ref>`). */
  private readonly moving = new Map<string, Promise<unknown>>()
  private readonly puts = new Gate()
  private readonly gets = new Gate()
  /** The next try of what failed, and how many there were since all went well. */
  private retry: ReturnType<typeof setTimeout> | undefined
  private tries = 0
  private readonly store: AssetStore
  private readonly engine: AssetEngine
  private readonly times: { transfer: number; retry: number[] }

  constructor(store: AssetStore, engine: AssetEngine, times = { transfer: TRANSFER_MS, retry: RETRY_MS }) {
    this.store = store
    this.engine = engine
    this.times = times
  }

  /** Called when the engine took bytes, whoever asked for them: what it shows changed. */
  onTook: (() => void) | null = null

  /** Hands the engine what it lacks and keeps what it has; answers whether it took bytes. */
  async sync(): Promise<boolean> {
    if (!this.store.keeps()) return false
    const none = () => []
    const [named, wanted] = await Promise.all([this.engine.assets().catch(none as () => Asset[]), this.engine.wanted().catch(none as () => string[])])
    const [kept, came] = await Promise.all([Promise.all(named.map(({ asset, mime }) => this.keep(asset, mime))), this.bringAll(wanted)])
    this.tryAgain(kept.includes(false) || came.includes(null))
    return came.includes(true)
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
    await this.settle(() => this.engine.lacking(), (refs) => this.bringAll(refs), limit)
    return this.lacking()
  }

  /**
   * Gives the host's store a while to take what the slides show, before their own file, which only
   * names it, is saved; a moment when a save waited for the same before.
   */
  async keepShown(limit = ARRIVE_MS): Promise<void> {
    if (!this.store.keeps()) return
    const mimes = new Map<string, string>()
    const left = async () => {
      const shown = (await this.engine.shown()).filter(({ asset }) => !this.kept.has(asset))
      for (const { asset, mime } of shown) mimes.set(asset, mime)
      return shown.map(({ asset }) => asset)
    }
    await this.settle(left, (refs) => Promise.all(refs.map((ref) => this.keep(ref, mimes.get(ref) ?? 'application/octet-stream'))), limit)
  }

  /**
   * What the slides' own file is without, as it was written last: every asset a `.pptx` lacks; of a
   * `.kslide` (`names`) those it names and the host's store does not have, each given a while to go
   * there now, so what was put in while the file was written is not among them. Nobody else holds
   * what a store does not keep.
   */
  async missing(names: boolean, limit = ARRIVE_MS): Promise<string[]> {
    const unheld = await this.engine.unheld()
    if (!names) return unheld.map(({ asset }) => asset)
    const left = unheld.filter(({ asset }) => !this.kept.has(asset))
    if (this.store.keeps() && left.length) await this.waitFor(left.map(({ asset }) => asset), Promise.all(left.map((item) => this.stored(item))), limit)
    return left.map(({ asset }) => asset).filter((ref) => !this.kept.has(ref))
  }

  /**
   * Runs `work` on the assets `left` names, and on those that come to them meanwhile (pasted during
   * the wait), until a look finds none it has not tried; at most `limit`, and a moment for the last.
   */
  private async settle(left: () => Promise<string[]>, work: (refs: string[]) => Promise<unknown>, limit: number): Promise<void> {
    const until = Date.now() + limit
    const tried = new Set<string>()
    for (;;) {
      const refs = (await left()).filter((ref) => !tried.has(ref))
      if (!refs.length) return
      for (const ref of refs) tried.add(ref)
      await this.waitFor(refs, work(refs), Math.max(until - Date.now(), Math.min(limit, AGAIN_MS)))
    }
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
    const kept = await Promise.all((await this.engine.shown()).map(({ asset, mime }) => this.keep(asset, mime)))
    return kept.filter((there) => !there).length + (await this.lacking())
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

  /**
   * `work` on the asset `key` names, once for all who ask while it runs, through `gate`: `failed`
   * when it throws or takes longer than its time. It may still come then (a long video): `late` hears
   * what it answers, and it is sent again only once it ended or is three times over its time.
   */
  private move<T>(gate: Gate, key: string, failed: T, work: () => Promise<T>, late?: (answer: T) => void): Promise<T> {
    const under = this.moving.get(key) as Promise<T> | undefined
    if (under) return under
    const forget = () => {
      if (this.moving.get(key) === one) this.moving.delete(key)
    }
    const timed = () => new Promise<T>((resolve) => {
      let over = false
      const limit = later(() => {
        over = true
        resolve(failed)
      }, this.times.transfer)
      const lost = later(forget, 3 * this.times.transfer)
      void work().catch(() => failed).then((answer) => {
        clearTimeout(limit)
        clearTimeout(lost)
        forget()
        resolve(answer)
        if (over) late?.(answer)
      })
    })
    const one = gate.through(timed)
    this.moving.set(key, one)
    return one
  }

  /** Whether the host's store holds `ref`, put there now unless it was before. */
  private async keep(ref: string, mime: string): Promise<boolean> {
    if (this.kept.has(ref)) return true
    if (!this.store.keeps()) return false
    return this.move(this.puts, `put ${ref}`, false, async () => {
      const bytes = await this.engine.bytes(ref)
      if (bytes.byteLength && (await this.store.put(bytes, mime)) === ref) this.kept.add(ref)
      return this.kept.has(ref)
    })
  }

  /** Hands the engine `ref` from the host's store: whether what it shows changed, `null` when the store does not give it. */
  private async bring(ref: string): Promise<boolean | null> {
    if (!this.store.keeps()) return null
    const get = async () => {
      const asset = await this.store.get(ref)
      if (!asset) return null
      const took = await this.engine.give(ref, new Uint8Array(asset.bytes))
      // Kept only now: the engine refuses the bytes of another asset.
      this.kept.add(ref)
      return took
    }
    return this.move(this.gets, `get ${ref}`, null, get, (took) => took && this.onTook?.())
  }

  private async bringAll(refs: string[]): Promise<Array<boolean | null>> {
    const came = await Promise.all(refs.map((ref) => this.bring(ref)))
    if (came.includes(true)) this.onTook?.()
    return came
  }

  /** Sees to it that the host's store has an asset: puts there what the engine holds, else looks whether it is there. */
  private async stored({ asset, mime }: Asset): Promise<void> {
    if (!(await this.keep(asset, mime))) await this.bringAll([asset])
  }

  /** Runs `sync` again after a while when some asset `failed`: a store that was busy, a picture whose sender is still storing it. */
  private tryAgain(failed: boolean): void {
    clearTimeout(this.retry)
    if (!failed) this.tries = 0
    const wait = failed ? this.times.retry[this.tries] : undefined
    if (wait === undefined) return
    this.retry = later(() => {
      this.tries++
      void this.sync()
    }, wait)
  }
}
