import { useEffect, useReducer, useRef } from 'react'
import { useReadOnly } from '@kition/base/editor'
import { useSlides } from './slides'

const SAVE_MS = 600

/**
 * The current slide's speaker notes, written to the slide a moment after typing stops. A viewer
 * reads them as text, and a slide without notes shows no notes area at all: nothing invites typing.
 */
export function NotesPane() {
  const { notes, notesDrafts, session, t } = useSlides()
  // A viewer reads the notes; only an editor writes them.
  const readOnly = useReadOnly()
  const slide = session.state?.currentId
  const [, redraw] = useReducer((count: number) => count + 1, 0)
  const timer = useRef<number | undefined>(undefined)
  const write = () => {
    window.clearTimeout(timer.current)
    void notesDrafts.write()
  }

  useEffect(() => {
    notesDrafts.changed = redraw
    return () => {
      notesDrafts.changed = null
      // A pane closed before the pause in typing writes what was typed.
      window.clearTimeout(timer.current)
      void notesDrafts.write()
    }
  }, [notesDrafts])
  // Another slide: what was typed on the last one goes to it now.
  useEffect(() => void notesDrafts.write(), [notesDrafts, slide])

  if (readOnly) {
    if (!notes.trim()) return null
    return (
      <div className="slides-notes" data-testid="slides-notes" data-read-only="true">
        <div className="slides-notes-read" role="region" aria-label={t('notes')} data-testid="slides-notes-text">{notes}</div>
      </div>
    )
  }

  // What is typed here and not yet the slide's notes, else those (`./notesDraft`).
  const text = notesDrafts.shown(slide)
  return (
    <div className="slides-notes" data-testid="slides-notes">
      <textarea
        value={text ?? ''}
        // Until this slide's notes are here: typed over the last one's, they would replace them.
        readOnly={text === null}
        placeholder={t('notesPlaceholder')}
        aria-label={t('notes')}
        spellCheck={false}
        onBlur={write}
        onChange={(event) => {
          if (!slide) return
          notesDrafts.type(slide, event.target.value)
          window.clearTimeout(timer.current)
          timer.current = window.setTimeout(write, SAVE_MS)
        }}
        data-testid="slides-notes-text"
      />
    </div>
  )
}
