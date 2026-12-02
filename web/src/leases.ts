/**
 * Leases for live editing (Kit UI protocol 7b): before an edit of something another person may be
 * editing, the editor takes the lease of each object the edit changes, as the engine plans them
 * (`collaborationScopes`: a page-class host's scopes, see `bindings/wasm/src/live.rs`), and runs
 * the edit only when every one is granted. A refused edit does nothing: the gesture ends where it
 * began, nothing is written, the undo history stays, and the person is told who holds it, in their
 * colour (`withObjectLease`). Typing, the speaker notes and adding new shapes take no lease.
 */
import { useEffect, useMemo, useRef } from 'react'
import { kitLeases, withObjectLease, type HostConnection, type KitEngine, type KitSession, type LeaseOptions, type LeaseOutcome } from '@kition/sdk/editor'

type Params = Record<string, unknown>
type Session<T> = KitSession<T>
type Scope = { type: 'page' | 'object'; page: string; id?: string }

/** Whether two scopes collide as a page-class host decides it: a page and what is on it, two objects by id. */
export function collides(a: string, b: string) {
  if (a === b || a === '*' || b === '*') return true
  if (!a.startsWith('{') || !b.startsWith('{')) return false
  const left: Scope = JSON.parse(a)
  const right: Scope = JSON.parse(b)
  if (left.type === 'object' && right.type === 'object') return left.id === right.id
  return left.page === right.page
}

/** Several scopes travel as one JSON array. */
const parts = (scope: string): string[] => (scope.startsWith('[') ? JSON.parse(scope) : [scope])

async function scopeFor(doc: KitEngine, request: Params): Promise<string | null> {
  const scopes: string[] = JSON.parse(await doc.invoke<string>('collaborationScopes', JSON.stringify(request)))
  return scopes.length > 1 ? JSON.stringify(scopes) : (scopes[0] ?? null)
}

/** An agent's step takes the same leases as the person's command (`useKitSession`'s `agentLeaseScope`). */
export const agentLeaseScope = (command: string, params: Params, doc: KitEngine) => scopeFor(doc, { command, params })

/**
 * The SDK asks for one scope at a time; an edit of several objects asks for all of them, each
 * checked against the others' leases with the page-class rule, and gives back the ones it got when
 * one is refused. Grants are counted, so an edit inside a gesture that holds a scope keeps it.
 */
function install(host: HostConnection) {
  const store = kitLeases(host)
  const { acquire, release } = store
  const held = new Map<string, { count: number; grant: Extract<LeaseOutcome, { granted: true }> }>()
  let tail = Promise.resolve()
  const order = <T,>(work: () => Promise<T>) => {
    const step = tail.then(work)
    tail = step.then(() => {}, () => {})
    return step
  }
  const drop = async (keys: string[]) => {
    for (const key of keys) {
      const item = held.get(key)
      if (item && --item.count === 0) {
        held.delete(key)
        await release(key)
      }
    }
  }
  store.acquire = (scope, options) => order(async () => {
    if (!scope) return acquire(scope, options)
    const granted: string[] = []
    let result: LeaseOutcome = { granted: true, lease: null }
    try {
      for (const key of parts(scope)) {
        const other = store.list().find((item) => !item.holder.self && collides(key, item.scope))
        const mine = held.get(key)
        result = other ? { granted: false, reason: 'held', holder: other.holder } : (mine?.grant ?? (await acquire(key, options)))
        if (!result.granted) {
          await drop(granted)
          return result
        }
        if (mine) mine.count++
        else held.set(key, { count: 1, grant: result })
        granted.push(key)
      }
      return result
    } catch (error) {
      await drop(granted)
      throw error
    }
  })
  store.release = (scope) => order(() => drop(parts(scope)))
  return () => {
    store.acquire = acquire
    store.release = release
    void order(() => Promise.all([...held.keys()].map((key) => release(key))))
  }
}

/** One edit's leases, held from its start until `end`. */
class HeldEdit {
  private endEdit = () => {}
  private finished: Promise<unknown> = Promise.resolve()

  async start(host: HostConnection, scope: string | null): Promise<boolean> {
    await this.end()
    if (!scope) return true
    let ready!: (granted: boolean) => void
    const granted = new Promise<boolean>((resolve) => { ready = resolve })
    const duration = new Promise<void>((resolve) => { this.endEdit = resolve })
    this.finished = withObjectLease(host, scope, async () => {
      ready(true)
      await duration
    }).then((outcome) => { if (!outcome.granted) ready(false) }, () => ready(false))
    return granted
  }

  end() {
    this.endEdit()
    return this.finished
  }
}

/** A pointer gesture's leases: what the press takes, and what its release needs besides. */
class GestureLeases {
  private keys = new Set<string>()
  private edits: HeldEdit[] = []

  async extend(host: HostConnection, scope: string | null) {
    const extra = scope ? parts(scope).filter((key) => !this.keys.has(key)) : []
    if (!extra.length) return true
    const edit = new HeldEdit()
    if (!(await edit.start(host, JSON.stringify(extra)))) return false
    extra.forEach((key) => this.keys.add(key))
    this.edits.push(edit)
    return true
  }

  async end() {
    this.keys.clear()
    await Promise.all(this.edits.splice(0).map((edit) => edit.end()))
  }
}

const comments: LeaseOptions = { permission: 'comment' }
/** Keys that edit the selected shapes rather than text (when no text is edited). */
const EDIT_KEYS = /^(Backspace|Delete|Arrow(Up|Down|Left|Right))$/

/**
 * The session with leases around the person's edits: commands, and the engine tools' presses,
 * releases and keys. Without a host that serves leases (nobody to coordinate with) it is the
 * session as it is.
 */
export function useSlideLeases<T>(host: HostConnection, session: Session<T>): Session<T> {
  const doc = session.doc
  const available = host.init.capabilities.includes('lease')
  const holds = useMemo(() => ({ pointer: new GestureLeases(), refused: false, blocked: null as string | null }), [doc])
  useEffect(() => (available ? install(host) : undefined), [host, available])
  useEffect(() => () => { void holds.pointer.end() }, [holds])
  const editingText = () => (doc?.info.inspected as { editingText?: boolean } | undefined)?.editingText === true
  const latest = useRef(session)
  latest.current = session
  const { run: send, tool: input } = session
  const calls = useMemo(() => {
    if (!available || !doc) return null
    const run: Session<T>['run'] = async (command, params = {}, ...rest) => {
      const scope = await scopeFor(doc, { command, params }).catch(() => null)
      if (!scope) return send(command, params, ...rest)
      let answer: Awaited<ReturnType<Session<T>['run']>> = null
      await withObjectLease(host, scope, async () => { answer = await send(command, params, ...rest) }, command.startsWith('comment.') ? comments : undefined)
      return answer
    }
    const tool: Session<T>['tool'] = async <R,>(name: Parameters<Session<T>['tool']>[0], args: unknown[] = [], settled = false) => {
      const perform = () => input<R>(name, args, settled)
      if (name === 'pointer') {
        const pointer = JSON.parse(String(args[0]))
        if (pointer.action === 'down') {
          await holds.pointer.end()
          holds.refused = false
          holds.blocked = null
          const scope = await scopeFor(doc, { pointer }).catch(() => null)
          // Pressing what another person holds still selects it; only moving it is refused.
          const others = kitLeases(host).list().filter((lease) => !lease.holder.self)
          if (scope && parts(scope).some((key) => others.some((lease) => collides(key, lease.scope)))) {
            holds.blocked = scope
            return perform()
          }
          holds.refused = !(await holds.pointer.extend(host, scope))
          return holds.refused ? null : perform()
        }
        if (pointer.action === 'drag') {
          if (holds.blocked) {
            // The press became a drag of a held shape: say who holds it, and end the gesture
            // where it began.
            const scope = holds.blocked
            holds.blocked = null
            holds.refused = true
            await withObjectLease(host, scope, async () => {})
            return await input<R>('toolKey', ['Escape', '{}', pointer.zoom], true)
          }
          return holds.refused ? null : perform()
        }
        if (pointer.action === 'up') {
          holds.blocked = null
          try {
            if (holds.refused) return null
            if (!(await holds.pointer.extend(host, await scopeFor(doc, { pointer }).catch(() => null)))) {
              holds.refused = true
              return await input<R>('toolKey', ['Escape', '{}', pointer.zoom], true)
            }
            return await perform()
          } finally {
            await holds.pointer.end()
            holds.refused = false
          }
        }
      }
      if (name === 'toolKey' && EDIT_KEYS.test(String(args[0])) && !editingText()) {
        const scope = await scopeFor(doc, { key: String(args[0]), mods: args[1] ?? '{}' }).catch(() => null)
        if (scope) {
          let result: R | null = null
          await withObjectLease(host, scope, async () => { result = await perform() })
          return result
        }
      }
      return perform()
    }
    return { run, tool }
  }, [available, doc, host, holds, input, send])
  return calls ? { ...session, ...calls } : session
}

/** Tells the person once each time another writer removed the text they were editing. */
export function useRemovedEdits(host: HostConnection, removed: number, title: string) {
  const told = useRef(removed)
  useEffect(() => {
    if (removed > told.current) host.notify({ level: 'info', title })
    told.current = removed
  }, [host, removed, title])
}
