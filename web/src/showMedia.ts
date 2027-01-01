import type { KitEngine } from '@kition/base/editor'
import { mediaType } from './motionSounds.ts'
import type { Clip, Cue, Playback } from './slidePlayer'

/** How often a clip's volume follows its fades and its end is looked for. */
const TICK_MS = 40

/** Which clip: its slide and its shape on it. Shapes of two slides can have one number. */
type Key = `${number}:${number}`

/** A clip in the show: its element, over the place it has on its slide. */
type Playing = {
  key: Key
  clip: Clip
  slide: number
  element: HTMLVideoElement | HTMLAudioElement
  /** The box a click plays or pauses it in. */
  box: HTMLDivElement
  /** Its bytes are in the element. */
  ready: Promise<void>
  /** It was started and has not come to its end: hidden or not, it goes on from where it is. */
  started: boolean
  /** It is to play as soon as its bytes are there, unless it is paused or stopped before. */
  asked: boolean
}

/**
 * The audio and video of a slide show: elements over the slide's canvas at the places the clips
 * have on the slide. A clip plays when its slide has come in (`autoplay`), as an animation's cue
 * says, or by a click on it, with its volume, fades, trimmed start and end; it starts again while it
 * loops, goes back to its start where it rewinds, and is gone when its slide is left, unless it
 * plays across slides. One the browser lets play only during a press or a key starts with the next.
 * While it is not playing a video shows the slide's own picture of it. A
 * playing video lies over what the slide draws above it.
 */
export class ShowMedia {
  private readonly layer: HTMLDivElement
  private readonly clips = new Map<Key, Playing>()
  private readonly urls = new Map<number, Promise<string>>()
  /** The clips the browser did not let play yet. */
  private readonly refused = new Set<Key>()
  private readonly timer: number
  private readonly sizes: ResizeObserver
  private slide = -1
  private size: [number, number] = [1, 1]
  private readonly doc: KitEngine
  private readonly stage: HTMLElement
  private readonly canvas: HTMLCanvasElement
  private readonly options: { controls: boolean; narration: boolean; label: string }

  constructor(doc: KitEngine, stage: HTMLElement, canvas: HTMLCanvasElement, options: { controls: boolean; narration: boolean; label: string }) {
    this.doc = doc
    this.stage = stage
    this.canvas = canvas
    this.options = options
    this.layer = document.createElement('div')
    this.layer.className = 'slides-show-media'
    this.layer.dataset.testid = 'slides-show-media'
    canvas.after(this.layer)
    this.timer = window.setInterval(() => this.tick(), TICK_MS)
    window.addEventListener('keydown', this.pressed, true)
    window.addEventListener('pointerdown', this.pressed, true)
    this.sizes = new ResizeObserver(() => this.place())
    this.sizes.observe(stage)
    this.sizes.observe(canvas)
  }

  private readonly pressed = (event: Event) => {
    // A press on a clip that waits is that clip's own: its click plays it.
    const own = (key: Key) => event.target instanceof Node && this.clips.get(key)?.box.contains(event.target) === true
    const refused = [...this.refused].filter((key) => !own(key))
    for (const key of refused) {
      this.refused.delete(key)
      this.play(key)
    }
  }

  close() {
    window.removeEventListener('keydown', this.pressed, true)
    window.removeEventListener('pointerdown', this.pressed, true)
    window.clearInterval(this.timer)
    this.sizes.disconnect()
    this.clear()
    for (const url of this.urls.values()) void url.then((made) => URL.revokeObjectURL(made), () => undefined)
    this.urls.clear()
    this.layer.remove()
  }

  /** No slide is shown any more: every clip ends, one that plays across slides too. */
  clear() {
    for (const key of [...this.clips.keys()]) this.remove(key)
  }

  /** The slide is left: its clips end, but for one that plays across slides and is playing. */
  leave() {
    for (const [key, playing] of this.clips) {
      if (playing.clip.acrossSlides && playing.started && !playing.element.paused) playing.box.hidden = true
      else this.remove(key)
    }
  }

  /** Slide `slide` has come in: its clips are there, and those that play by themselves do. */
  enter(slide: number, { size, clips }: Playback) {
    this.slide = slide
    this.size = size
    for (const clip of clips) {
      const key: Key = `${slide}:${clip.id}`
      const known = this.clips.get(key)
      if (known) {
        known.box.hidden = false
        continue
      }
      this.add(key, slide, clip)
      if (clip.autoplay && (clip.video || this.options.narration)) this.play(key)
    }
    this.place()
  }

  /** An animation plays, pauses or stops a clip of the slide shown. */
  cue(cue: Cue) {
    if (cue.play !== undefined) this.play(`${this.slide}:${cue.play}`)
    if (cue.pause !== undefined) this.toggle(`${this.slide}:${cue.pause}`)
    if (cue.stop !== undefined) this.stop(`${this.slide}:${cue.stop}`)
  }

  private add(key: Key, slide: number, clip: Clip) {
    const element = document.createElement(clip.video ? 'video' : 'audio')
    element.preload = 'auto'
    if (element instanceof HTMLVideoElement) {
      element.playsInline = true
      element.controls = this.options.controls
    }
    const box = document.createElement('div')
    box.className = 'slides-show-clip'
    box.dataset.testid = `slides-show-clip-${clip.id}`
    box.dataset.video = String(clip.video)
    box.dataset.state = 'ready'
    box.title = this.options.label
    box.append(element)
    this.layer.append(box)
    const playing: Playing = { key, clip, slide, element, box, started: false, asked: false, ready: this.load(clip).then((url) => { element.src = url }) }
    // A click on a clip is the clip's, not the show's; its own controls take theirs.
    box.addEventListener('click', (event) => {
      if (event.button !== 0) return
      event.stopPropagation()
      if (!(element instanceof HTMLVideoElement && element.controls && playing.started)) this.toggle(key)
    })
    element.addEventListener('play', () => { box.dataset.state = 'playing' })
    element.addEventListener('pause', () => { if (playing.started) box.dataset.state = 'paused' })
    element.addEventListener('ended', () => this.ended(playing))
    element.addEventListener('error', () => this.failed(playing))
    void playing.ready.catch(() => this.failed(playing))
    this.clips.set(key, playing)
  }

  /** The bytes of a clip's media as an element plays them, once for all the clips that have them. */
  private load({ media, contentType }: Clip): Promise<string> {
    const known = this.urls.get(media)
    if (known) return known
    const made = this.doc
      .invoke<Uint8Array>('soundData', media)
      .then((bytes) => URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mediaType(bytes, contentType) })))
    this.urls.set(media, made)
    return made
  }

  /** This browser cannot play the clip: the slide's picture of it is there, and nothing over it. */
  private failed(playing: Playing) {
    if (this.clips.get(playing.key) !== playing) return
    playing.started = false
    playing.asked = false
    playing.box.dataset.state = 'failed'
    delete playing.box.dataset.full
  }

  private remove(key: Key) {
    const playing = this.clips.get(key)
    if (!playing) return
    this.clips.delete(key)
    this.refused.delete(key)
    playing.started = false
    playing.element.pause()
    playing.element.removeAttribute('src')
    playing.box.remove()
  }

  private play(key: Key) {
    const playing = this.clips.get(key)
    if (!playing) return
    playing.asked = true
    void playing.ready.then(() => {
      // Left, paused or stopped before its bytes were there.
      if (this.clips.get(key) !== playing || !playing.asked) return undefined
      playing.asked = false
      if (!playing.started) this.toStart(playing)
      playing.started = true
      this.level(playing)
      if (playing.clip.fullScreen && playing.clip.video) playing.box.dataset.full = 'true'
      return playing.element.play()
    }).catch((error: unknown) => {
      if (this.clips.get(key) !== playing) return
      const why = error instanceof DOMException ? error.name : ''
      // A pause came before it began to play.
      if (why === 'AbortError') return
      if (why !== 'NotAllowedError') return this.failed(playing)
      this.stop(key)
      this.refused.add(key)
    })
  }

  private toggle(key: Key) {
    this.refused.delete(key)
    const playing = this.clips.get(key)
    if (playing?.asked) playing.asked = false
    else if (playing?.started && !playing.element.paused) playing.element.pause()
    else this.play(key)
  }

  private stop(key: Key) {
    const playing = this.clips.get(key)
    this.refused.delete(key)
    if (!playing) return
    playing.started = false
    playing.asked = false
    playing.element.pause()
    this.toStart(playing)
    playing.box.dataset.state = 'ready'
    delete playing.box.dataset.full
  }

  private toStart({ clip, element }: Playing) {
    const start = clip.trimStart / 1000
    if (Math.abs(element.currentTime - start) > 0.01) element.currentTime = start
  }

  /** The clip came to its end (its file's, or where its end is cut off). */
  private ended(playing: Playing) {
    if (!playing.started) return
    if (playing.clip.loop) {
      this.toStart(playing)
      void playing.element.play().catch(() => undefined)
      return
    }
    const last = !playing.clip.rewind && !playing.clip.hide && playing.clip.video && !playing.clip.fullScreen
    playing.started = false
    playing.element.pause()
    // The last picture of a video stays, unless it goes back to its start or is there only while it plays.
    playing.box.dataset.state = last ? 'ended' : 'ready'
    delete playing.box.dataset.full
    if (!last) this.toStart(playing)
    // One that played across slides is done with once its slide is left.
    if (playing.slide !== this.slide) this.remove(playing.key)
  }

  /** Where the clip ends, in seconds; infinite before its length is known. */
  private end({ clip, element }: Playing) {
    const { duration } = element
    if (!Number.isFinite(duration)) return Infinity
    // Cuts that would leave nothing are none, as in a film of the slides.
    return clip.trimStart + clip.trimEnd < duration * 1000 ? duration - clip.trimEnd / 1000 : duration
  }

  /** Its volume at this moment, with its fades. */
  private level(playing: Playing) {
    const { clip, element } = playing
    const at = element.currentTime - clip.trimStart / 1000
    const left = this.end(playing) - element.currentTime
    const fade = (time: number, over: number) => (over > 0 ? Math.min(1, Math.max(0, time / (over / 1000))) : 1)
    const volume = Math.min(1, Math.max(0, clip.volume)) * fade(at, clip.fadeIn) * fade(left, clip.fadeOut)
    if (Math.abs(element.volume - volume) > 0.004) element.volume = volume
  }

  private tick() {
    for (const playing of [...this.clips.values()]) {
      if (!playing.started || playing.element.paused) continue
      // The person's own hand on the volume (the clip's controls) counts where it does not fade.
      if (playing.clip.fadeIn > 0 || playing.clip.fadeOut > 0) this.level(playing)
      if (playing.clip.trimEnd > 0 && playing.element.currentTime >= this.end(playing)) this.ended(playing)
    }
  }

  /** Puts the layer over the slide's picture on the stage, and each clip at its place on it. */
  private place() {
    const stage = this.stage.getBoundingClientRect()
    const box = this.canvas.getBoundingClientRect()
    const [width, height] = this.size
    // The slide is drawn into the canvas box keeping its proportions (object-fit: contain).
    const scale = Math.min(box.width / width, box.height / height)
    if (!(scale > 0)) return
    const place = (element: HTMLElement, x: number, y: number, w: number, h: number) =>
      Object.assign(element.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` })
    place(this.layer, box.left - stage.left + (box.width - width * scale) / 2, box.top - stage.top + (box.height - height * scale) / 2, width * scale, height * scale)
    for (const { clip, box: at } of this.clips.values()) {
      const [x, y, w, h] = clip.frame ?? [0, 0, 0, 0]
      place(at, x * scale, y * scale, w * scale, h * scale)
    }
  }
}
