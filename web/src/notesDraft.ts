/**
 * Speaker notes being typed. The field shows the slide's own notes, focused or not, until the
 * person types in it. What they typed belongs to the slide they typed it on, is written to that one
 * alone, and is kept until the engine took it: a write that failed is tried again. So notes someone
 * else changes meanwhile show at once in a field nobody typed in, and leaving it writes nothing.
 */

/** The notes last read from the engine, and the slide (`slide:<n>`) they are of. */
export type SlideNotes = { slide: string | undefined; text: string }

type Draft = { text: string; sending: boolean; written: boolean }

export class NotesDrafts {
  /** Called when what the field shows changed. */
  changed: (() => void) | null = null
  private readonly drafts = new Map<string, Draft>()
  /** What was last written to a slide whose notes have not been read as that since. */
  private readonly sent = new Map<string, string>()
  private notes: SlideNotes = { slide: undefined, text: '' }
  private readonly send: (call: { id: string; text: string }) => Promise<boolean>

  /** `send` runs `slide.notes` and answers whether it succeeded. */
  constructor(send: (call: { id: string; text: string }) => Promise<boolean>) {
    this.send = send
  }

  /** What the field shows on `slide`; null while its notes have not been read: nothing can be typed yet. */
  shown(slide: string | undefined): string | null {
    if (!slide) return null
    return this.drafts.get(slide)?.text ?? (this.notes.slide === slide ? this.notes.text : null)
  }

  /** The notes read again: what was written is the slide's now, or someone else changed it since. */
  read(notes: SlideNotes): void {
    if (notes === this.notes) return
    this.notes = notes
    if (!notes.slide) return
    if (this.sent.get(notes.slide) === notes.text) this.sent.delete(notes.slide)
    if (this.drafts.get(notes.slide)?.written) this.drafts.delete(notes.slide)
    this.changed?.()
  }

  /** The person typed `text` as the notes of `slide`. */
  type(slide: string, text: string): void {
    this.drafts.set(slide, { text, sending: false, written: false })
    this.changed?.()
  }

  /** Forgets what was typed on slides the deck (`slides`) no longer has. */
  keepThose(slides: readonly string[]): void {
    for (const slide of this.drafts.keys()) if (!slides.includes(slide)) this.drafts.delete(slide)
  }

  /** Writes what was typed and is not written yet, each to its slide; what fails stays for the next time. */
  async write(): Promise<void> {
    await Promise.all([...this.drafts].map(([slide, draft]) => this.writeOne(slide, draft)))
  }

  private async writeOne(slide: string, draft: Draft): Promise<void> {
    if (draft.sending || draft.written) return
    const before = this.notes
    // Typed back to what it was, and nothing else written since.
    if (before.slide === slide && before.text === draft.text && !this.sent.has(slide)) {
      this.drafts.delete(slide)
      return
    }
    draft.sending = true
    this.sent.set(slide, draft.text)
    const done = await this.send({ id: slide, text: draft.text }).catch(() => false)
    draft.sending = false
    // Typed on meanwhile: that is written on its own.
    if (!done || this.drafts.get(slide) !== draft) return
    // Shown until the slide's notes are read again, unless they were.
    if (this.notes !== before || before.slide !== slide) this.drafts.delete(slide)
    else draft.written = true
    this.changed?.()
  }
}
