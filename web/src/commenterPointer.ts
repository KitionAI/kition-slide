/**
 * A person who may only comment presses and drags on a slide as anyone does: the engine selects
 * shapes and words for them and changes nothing else (the binding's `pointer`: a drag that would
 * move, size or draw does nothing for them, and any other change is refused), so they can comment
 * on exactly what they point at (rule H9).
 *
 * The engine worker of the installed SDK refuses every pointer call of a read-only document. A
 * commenter's pointer goes to the engine as the kit module's own method instead (`invoke`), which
 * the worker runs under its read-only backstop (a call that changed the slides is undone and
 * refused), and the engine's facts are read again when the gesture ends, as the tool call does.
 * Keys and typed text stay refused.
 */
import type { KitEngine } from '@kition/base/editor'

const pointing = new WeakSet<KitEngine>()

/** Lets the commenter's pointer reach `doc`'s engine tools; once per document. */
export function letCommenterPoint(doc: KitEngine): void {
  if (pointing.has(doc)) return
  pointing.add(doc)
  const tool = doc.tool.bind(doc)
  doc.tool = (async (name, args = [], settled = false, quiet = false) => {
    if (name !== 'pointer') return tool(name, args, settled, quiet)
    const answer = await doc.invoke<string | null>('pointer', ...args)
    if (settled) await doc.refreshInfo()
    return { value: answer == null ? null : JSON.parse(answer), changed: settled }
  }) as KitEngine['tool']
}
