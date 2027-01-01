import type { KitEngine } from '@kition/base/editor'

/** What the bytes of a sound or a film are, by how they start: an element plays them by this type. */
export function mediaType(bytes: Uint8Array, fallback = 'audio/mpeg'): string {
  const head = String.fromCharCode(...bytes.subarray(0, 12))
  if (head.startsWith('RIFF')) return 'audio/wav'
  if (head.startsWith('ID3')) return 'audio/mpeg'
  if (head.startsWith('fLaC')) return 'audio/flac'
  if (head.startsWith('OggS')) return fallback.endsWith('/ogg') ? fallback : 'audio/ogg'
  if (head.slice(4, 8) === 'ftyp') return fallback.startsWith('video/') ? fallback : 'audio/mp4'
  return fallback
}

/** How many sounds play at the same time; one more takes the place of the one that began first. */
const AT_ONCE = 6

/**
 * Plays the sounds of transitions and animations, over each other as a film of the slides has them.
 * The elements that play them are made by the press that starts the show and told to play at once:
 * some browsers let an element play later, without a press or a key just before, only after that.
 */
export class MotionSounds {
  private readonly urls = new Map<number, Promise<string>>()
  private readonly players = Array.from({ length: AT_ONCE }, () => new Audio())
  /** When each element last began a sound, in the order of all of them. */
  private readonly began = new Map<HTMLAudioElement, number>()
  private closed = false
  private count = 0
  /** Counts the slides left, so that a sound of one of them read too late does not play on the next. */
  private left = 0
  private readonly doc: KitEngine

  constructor(doc: KitEngine) {
    this.doc = doc
    for (const player of this.players) void player.play().catch(() => undefined)
  }

  private url(id: number) {
    const known = this.urls.get(id)
    if (known) return known
    const made = this.doc.invoke<Uint8Array>('soundData', id).then((bytes) => URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mediaType(bytes) })))
    this.urls.set(id, made)
    return made
  }

  /** Whether `player` has a sound to play to its end. */
  private sounds(player: HTMLAudioElement) {
    return this.began.has(player) && !player.ended && !player.error
  }

  play(id: number) {
    const { left } = this
    void this.url(id)
      .then((url) => {
        if (this.closed || left !== this.left) return undefined
        const since = (player: HTMLAudioElement) => this.began.get(player) ?? 0
        const player = this.players.find((one) => !this.sounds(one)) ?? this.players.reduce((first, one) => (since(one) < since(first) ? one : first))
        const turn = ++this.count
        this.began.set(player, turn)
        player.src = url
        return player.play().catch(() => void (this.began.get(player) === turn && this.began.delete(player)))
      })
      // A browser that plays no sound yet, or a sound it cannot read: the slide moves without it.
      .catch(() => undefined)
  }

  /** The slide is left: its sounds play to their end, and one that has not begun does not. */
  leave() {
    this.left += 1
  }

  /** Lets what plays come to its end, then closes; a press or a key closes at once. */
  finish() {
    this.leave()
    const done = () => {
      for (const kind of ['pointerdown', 'keydown']) window.removeEventListener(kind, done, true)
      this.close()
    }
    const ended = () => void (this.players.some((player) => this.sounds(player)) || done())
    for (const player of this.players) for (const kind of ['ended', 'error']) player.addEventListener(kind, ended)
    for (const kind of ['pointerdown', 'keydown']) window.addEventListener(kind, done, true)
    ended()
  }

  close() {
    if (this.closed) return
    this.closed = true
    for (const player of this.players) player.pause()
    for (const url of this.urls.values()) void url.then((made) => URL.revokeObjectURL(made), () => undefined)
    this.urls.clear()
  }
}
