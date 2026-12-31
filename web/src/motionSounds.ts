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

/**
 * Plays the sounds of transitions and animations, one at a time: a new one ends the one before.
 * One element plays them all: some browsers let an element play later, without a press or a key just
 * before, only once it was told to during one, and this is made by the press that starts the show.
 */
export class MotionSounds {
  private readonly urls = new Map<number, Promise<string>>()
  private readonly player = new Audio()
  private closed = false
  /** Counts the sounds asked for, so that one read too late does not play over the next. */
  private asked = 0

  constructor(private readonly doc: KitEngine) {
    void this.player.play().catch(() => undefined)
  }

  private url(id: number) {
    const known = this.urls.get(id)
    if (known) return known
    const made = this.doc.invoke<Uint8Array>('soundData', id).then((bytes) => URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mediaType(bytes) })))
    this.urls.set(id, made)
    return made
  }

  play(id: number) {
    const turn = ++this.asked
    void this.url(id)
      .then((url) => {
        if (this.closed || turn !== this.asked) return undefined
        this.player.src = url
        return this.player.play()
      })
      // A browser that plays no sound yet, or a sound it cannot read: the slide moves without it.
      .catch(() => undefined)
  }

  stop() {
    this.asked += 1
    this.player.pause()
  }

  close() {
    this.stop()
    this.closed = true
    for (const url of this.urls.values()) void url.then((made) => URL.revokeObjectURL(made), () => undefined)
    this.urls.clear()
  }
}
