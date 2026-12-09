import { useEffect, useRef, useState } from 'react'
import { useReadOnly } from '@kition/sdk/editor'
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
  const [text, setText] = useState(notes)
  const editing = useRef(false)
  const timer = useRef<number | undefined>(undefined)

  // The engine's notes win unless the person is typing in this pane.
  useEffect(() => {
    if (!editing.current) setText(notes)
  }, [notes, index])

  const commit = (value: string, slide: number) => {
    window.clearTimeout(timer.current)
    const id = facts.slides[slide]?.id
    if (value !== notes && id) void run('slide.notes', { text: value, id })
  }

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
        value={text}
        placeholder={t('notesPlaceholder')}
        aria-label={t('notes')}
        spellCheck={false}
        onFocus={() => {
          editing.current = true
        }}
        onBlur={() => {
          editing.current = false
          commit(text, index)
        }}
        onChange={(event) => {
          const value = event.target.value
          setText(value)
          window.clearTimeout(timer.current)
          timer.current = window.setTimeout(() => commit(value, index), SAVE_MS)
        }}
        data-testid="slides-notes-text"
      />
    </div>
  )
}
