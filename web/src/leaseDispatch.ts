/**
 * The lease dispatch of live editing (Kit UI protocol 7b), without React: the session's `run` and
 * `tool` under leases, for a host that coordinates them. The SDK calls it uses are passed in
 * (`LeaseKit`), so `leaseDispatch.test.mjs` runs it against a fake host.
 *
 * - A command, a key and a press take the leases the engine plans for them
 *   (`collaborationScopes`, `bindings/wasm/src/live.rs`). When the plan cannot be made (the
 *   planning copy or the engine fails), the edit is refused with a notice, never run unleased (L4).
 *   A refused command answers null, and one that carries what the person wrote in a comment is
 *   rejected: the shared comments panel runs it itself and takes an answer as written, so only a
 *   rejection gives the words back to the field and keeps the people they mention from being told.
 * - A press holds its leases until the release, which writes. Before it writes, the release
 *   reconfirms every lease the gesture holds (`kitLeases().reconfirm`): one that expired while the
 *   connection was down and is held by someone else now, or a host that cannot be reached, drops
 *   the gesture as Escape does, writes nothing and tells the person (L2).
 */
import type { HostConnection, KitEngine, KitLeases, KitSession, LeaseOptions, LeaseOutcome, Strings } from '@kition/base/editor'

type Params = Record<string, unknown>
type Scope = { type: 'page' | 'object'; page: string; id?: string }
type Granted = Extract<LeaseOutcome, { granted: true }>
type Refusal = Extract<LeaseOutcome, { granted: false }>

/** What of the SDK the dispatch uses. */
export type LeaseKit = {
  kitLeases: (host: HostConnection) => KitLeases
  withObjectLease: (host: HostConnection, scope: string | null, edit: () => void | Promise<void>, options?: LeaseOptions) => Promise<LeaseOutcome>
  colourOf: (principalId: string, color?: string) => string
}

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
export const parts = (scope: string): string[] => (scope.startsWith('[') ? JSON.parse(scope) : [scope])

/** The scopes an edit takes, as the engine plans them (null: none). Throws when it cannot plan. */
export async function scopeFor(doc: Pick<KitEngine, 'invoke'>, request: Params): Promise<string | null> {
  const scopes: string[] = JSON.parse(await doc.invoke<string>('collaborationScopes', JSON.stringify(request)))
  return scopes.length > 1 ? JSON.stringify(scopes) : (scopes[0] ?? null)
}

/**
 * What an agent's step takes (`useKitSession`'s `agentLeaseScope`): what the engine plans for the
 * same command, and the whole document when it cannot plan. The SDK takes an error for no lease.
 */
export const agentScopeFor = (doc: Pick<KitEngine, 'invoke'>, command: string, params: Params): Promise<string | null> =>
  scopeFor(doc, { command, params }).catch(() => '*')

/**
 * The SDK asks for one scope at a time; an edit of several objects asks for all of them, each
 * checked against the others' leases with the page-class rule, and gives back the ones it got when
 * one is refused. Grants are counted, so an edit inside a gesture that holds a scope keeps it.
 * `reconfirm` goes through the same queue but never answers from the counted grants: it asks the
 * host's list, and the host again when the list no longer has the lease. It calls the host's own
 * `acquire`, not the queued one, so it cannot wait on itself.
 */
export function installLeases(store: KitLeases) {
  const { acquire, release, reconfirm } = store
  const held = new Map<string, { count: number; grant: Granted }>()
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
  const other = (key: string) => store.list().find((item) => !item.holder.self && collides(key, item.scope))
  store.acquire = (scope, options) => order(async () => {
    if (!scope) return acquire(scope, options)
    const granted: string[] = []
    let result: LeaseOutcome = { granted: true, lease: null }
    try {
      for (const key of parts(scope)) {
        const holder = other(key)
        const mine = held.get(key)
        result = holder ? { granted: false, reason: 'held', holder: holder.holder } : (mine?.grant ?? (await acquire(key, options)))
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
  store.reconfirm = (scope, options) => order(async () => {
    let result: LeaseOutcome = { granted: true, lease: null }
    for (const key of parts(scope)) {
      const mine = store.list().find((item) => item.holder.self && item.scope === key)
      const holder = other(key)
      result = mine ? { granted: true, lease: mine } : holder ? { granted: false, reason: 'held', holder: holder.holder } : await acquire(key, options)
      if (!result.granted) return result
      const counted = held.get(key)
      if (counted) counted.grant = result
    }
    return result
  })
  return () => {
    store.acquire = acquire
    store.release = release
    store.reconfirm = reconfirm
    void order(() => Promise.all([...held.keys()].map((key) => release(key))))
  }
}

/** One edit's leases, held from its start until `end`. */
class HeldEdit {
  private endEdit = () => {}
  private finished: Promise<unknown> = Promise.resolve()

  async start(kit: LeaseKit, host: HostConnection, scope: string | null): Promise<boolean> {
    await this.end()
    if (!scope) return true
    let ready!: (granted: boolean) => void
    const granted = new Promise<boolean>((resolve) => { ready = resolve })
    const duration = new Promise<void>((resolve) => { this.endEdit = resolve })
    this.finished = kit.withObjectLease(host, scope, async () => {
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
export class GestureLeases {
  private keys = new Set<string>()
  private edits: HeldEdit[] = []

  async extend(kit: LeaseKit, host: HostConnection, scope: string | null) {
    const extra = scope ? parts(scope).filter((key) => !this.keys.has(key)) : []
    if (!extra.length) return true
    const edit = new HeldEdit()
    if (!(await edit.start(kit, host, JSON.stringify(extra)))) return false
    extra.forEach((key) => this.keys.add(key))
    this.edits.push(edit)
    return true
  }

  /** Whether the session still holds every lease the gesture took; the first refusal otherwise. */
  async confirm(kit: LeaseKit, host: HostConnection): Promise<Refusal | null> {
    const store = kit.kitLeases(host)
    for (const key of this.keys) {
      const outcome = await store.reconfirm(key)
      if (!outcome.granted) return outcome
    }
    return null
  }

  async end() {
    this.keys.clear()
    await Promise.all(this.edits.splice(0).map((edit) => edit.end()))
  }
}

/** One document's gesture state, kept while the dispatch is made again. */
export const gestureState = () => ({ pointer: new GestureLeases(), refused: false, blocked: null as string | null })
export type GestureState = ReturnType<typeof gestureState>

const comments: LeaseOptions = { permission: 'comment' }
/** Keys that edit the selected shapes rather than text (when no text is edited). */
const EDIT_KEYS = /^(Backspace|Delete|Arrow(Up|Down|Left|Right))$/

/** The comment commands that carry what the person wrote. */
const WRITTEN = new Set(['comment.add', 'comment.reply', 'comment.edit'])

/** The person's comment was not written. `cancelled`: they were told why already, so nobody tells them again. */
const notWritten = (message: string, reason: 'cancelled' | 'read-only') => Object.assign(new Error(message), { data: { reason } })

/** Tells the person why an edit was not made: who holds what it changes, or that nobody can be reached. */
function tellRefusal(host: HostConnection, kit: LeaseKit, t: Strings, refusal: Refusal) {
  if (refusal.reason === 'held') {
    const { holder } = refusal
    const title = holder ? t('leaseHeld', { name: holder.name }) : t('leaseHeldSomeone')
    const coloured = holder && (holder.color || host.init.capabilities.includes('notice-color'))
    host.notify(coloured ? { level: 'info', title, color: kit.colourOf(holder.principalId, holder.color) } : { level: 'info', title })
  } else if (refusal.reason === 'unavailable') {
    host.notify({ level: 'warning', title: t('leaseUnreachable') })
  }
}

/**
 * The session's `run` and `tool` with leases around the person's edits: commands, and the engine
 * tools' presses, releases and keys.
 */
export function leaseDispatch<T>(
  host: HostConnection,
  session: Pick<KitSession<T>, 'run' | 'tool'> & { doc: Pick<KitEngine, 'invoke'> },
  editingText: () => boolean,
  holds: GestureState,
  t: Strings,
  kit: LeaseKit,
) {
  const { doc, run: send, tool: input } = session
  // L4: an edit whose leases cannot be planned is refused, with a notice.
  const plan = (request: Params) => scopeFor(doc, request).then(
    (scope) => ({ ok: true as const, scope }),
    () => {
      host.notify({ level: 'warning', title: t('leasePlanFailed') })
      return { ok: false as const, scope: null }
    },
  )
  const run: KitSession<T>['run'] = async (command, params = {}, ...rest) => {
    const refuse = (reason: 'cancelled' | 'read-only') => {
      if (WRITTEN.has(command)) throw notWritten(t('leasePlanFailed'), reason)
      return null
    }
    const planned = await plan({ command, params })
    if (!planned.ok) return refuse('cancelled')
    if (!planned.scope) return send(command, params, ...rest)
    let answer: Awaited<ReturnType<KitSession<T>['run']>> = null
    const outcome = await kit.withObjectLease(host, planned.scope, async () => { answer = await send(command, params, ...rest) }, command.startsWith('comment.') ? comments : undefined)
    return outcome.granted ? answer : refuse(outcome.reason === 'read-only' ? 'read-only' : 'cancelled')
  }
  const tool: KitSession<T>['tool'] = async <R,>(name: Parameters<KitSession<T>['tool']>[0], args: unknown[] = [], settled = false) => {
    const perform = () => input<R>(name, args, settled)
    if (name === 'pointer') {
      const pointer = JSON.parse(String(args[0]))
      if (pointer.action === 'down') {
        await holds.pointer.end()
        holds.refused = false
        holds.blocked = null
        const planned = await plan({ pointer })
        if (!planned.ok) {
          holds.refused = true
          return null
        }
        const { scope } = planned
        // Pressing what another person holds still selects it; only moving it is refused.
        const others = kit.kitLeases(host).list().filter((lease) => !lease.holder.self)
        if (scope && parts(scope).some((key) => others.some((lease) => collides(key, lease.scope)))) {
          holds.blocked = scope
          return perform()
        }
        holds.refused = !(await holds.pointer.extend(kit, host, scope))
        return holds.refused ? null : perform()
      }
      if (pointer.action === 'drag') {
        if (holds.blocked) {
          // The press became a drag of a held shape: say who holds it, and end the gesture
          // where it began.
          const scope = holds.blocked
          holds.blocked = null
          holds.refused = true
          await kit.withObjectLease(host, scope, async () => {})
          return await input<R>('toolKey', ['Escape', '{}', pointer.zoom], true)
        }
        return holds.refused ? null : perform()
      }
      if (pointer.action === 'up') {
        holds.blocked = null
        try {
          if (holds.refused) return null
          const escape = () => input<R>('toolKey', ['Escape', '{}', pointer.zoom], true)
          const planned = await plan({ pointer })
          if (!planned.ok) return await escape()
          // The release writes: the leases the press took must still be this session's (L2).
          const lost = await holds.pointer.confirm(kit, host)
          if (lost) {
            tellRefusal(host, kit, t, lost)
            return await escape()
          }
          if (!(await holds.pointer.extend(kit, host, planned.scope))) return await escape()
          return await perform()
        } finally {
          await holds.pointer.end()
          holds.refused = false
        }
      }
    }
    if (name === 'toolKey' && EDIT_KEYS.test(String(args[0])) && !editingText()) {
      const planned = await plan({ key: String(args[0]), mods: args[1] ?? '{}' })
      if (!planned.ok) return null
      if (planned.scope) {
        let result: R | null = null
        await kit.withObjectLease(host, planned.scope, async () => { result = await perform() })
        return result
      }
    }
    return perform()
  }
  return { run, tool }
}
