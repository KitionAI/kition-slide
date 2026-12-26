import { useCallback, useEffect, useRef, useState } from 'react'
import { useReadOnly } from '@kition/sdk/editor'
import { notesToWrite, shownNotes, type NotesDraft } from './notesDraft'
import { useSlides } from './slides'

const SAVE_MS = 600

/**
 * The current slide's speaker notes, written to the slide a moment after typing stops. A viewer
 * reads them as text, and a slide without notes shows no notes area at all: nothing invites typing.
 */
export function NotesPane() {
  const { notes, run, session, t, facts } = useSlides()
  const index = session.state?.current ?? 0
  // A viewer reads the notes; only an editor writes them.
  const readOnly = useReadOnly()
  const slide = facts.slides[index]?.id
  // What is typed here and not yet the slide's notes; else the field shows those (`./notesDraft`).
  const [draft, setDraft] = useState<NotesDraft | null>(null)
  const latest = useRef({ draft, slide, notes })
  latest.current = { draft, slide, notes }
  const timer = useRef<number | undefined>(undefined)

  const type = (next: NotesDraft | null) => {
    latest.current.draft = next
    setDraft(next)
  }
  const write = useCallback(() => {
    window.clearTimeout(timer.current)
    const { draft: typed, slide: shown, notes: now } = latest.current
    if (!typed || typed.written) return
    const due = notesToWrite(typed, shown, now)
    type(due ? { ...typed, written: true } : null)
    if (due) void run('slide.notes', due)
  }, [run])
  const writeNow = useRef(write)
  writeNow.current = write

  // Once written, the notes are the slide's again.
  useEffect(() => {
    if (latest.current.draft?.written) type(null)
  }, [notes, slide])
  // A pane closed before the pause in typing writes what was typed.
  useEffect(() => () => writeNow.current(), [])

  if (readOnly) {
    if (!notes.trim()) return null
    return (
      <div className="slides-notes" data-testid="slides-notes" data-read-only="true">
        <div className="slides-notes-read" role="region" aria-label={t('notes')} data-testid="slides-notes-text">{notes}</div>
      </div>
    )
  }

  return (
    <div className="slides-notes" data-testid="slides-notes">
      <textarea
        value={shownNotes(draft, slide, notes)}
        placeholder={t('notesPlaceholder')}
        aria-label={t('notes')}
        spellCheck={false}
        onBlur={write}
        onChange={(event) => {
          // Typed for another slide a moment ago: that goes to it first.
          if (latest.current.draft?.slide !== slide) write()
          type({ slide, text: event.target.value, written: false })
          window.clearTimeout(timer.current)
          timer.current = window.setTimeout(() => writeNow.current(), SAVE_MS)
        }}
        data-testid="slides-notes-text"
      />
    </div>
  )
}
