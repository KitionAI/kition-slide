/**
 * Speaker notes being typed. The field shows the slide's own notes, focused or not, until the
 * person types in it; what they typed belongs to the slide they typed it for, and only that is
 * written. So notes someone else changes meanwhile show at once in a field nobody typed in, and
 * leaving it writes nothing.
 */
export type NotesDraft = {
  /** The slide's id (`slide:<n>`); absent for a slide whose id the editor has not read yet. */
  slide?: string
  text: string
  /** Sent to the engine: shown until the slide's notes come back. */
  written: boolean
}

/** What the field shows on `slide`, whose notes are `notes`. */
export function shownNotes(draft: NotesDraft | null, slide: string | undefined, notes: string): string {
  return draft && draft.slide === slide ? draft.text : notes
}

/** The `slide.notes` call that writes what was typed, while `slide` with `notes` is shown; null when there is nothing to write. */
export function notesToWrite(draft: NotesDraft | null, slide: string | undefined, notes: string): { id: string; text: string } | null {
  if (!draft || draft.written) return null
  const id = draft.slide ?? slide
  if (!id || (id === slide && draft.text === notes)) return null
  return { id, text: draft.text }
}
