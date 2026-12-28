/**
 * Leases for live editing (Kit UI protocol 7b): before an edit of something another person may be
 * editing, the editor takes the lease of each object the edit changes, as the engine plans them
 * (`collaborationScopes`: a page-class host's scopes, see `bindings/wasm/src/live.rs`), and runs
 * the edit only when every one is granted. A refused edit does nothing: the gesture ends where it
 * began, nothing is written, the undo history stays, and the person is told who holds it, in their
 * colour (`withObjectLease`). Typing, the speaker notes and adding new shapes take no lease. The
 * dispatch itself is `./leaseDispatch`.
 */
import { useEffect, useMemo, useRef } from 'react'
import { colourOf, kitLeases, withObjectLease, type HostConnection, type KitEngine, type KitSession, type Strings } from '@kition/base/editor'
import { agentScopeFor, gestureState, installLeases, leaseDispatch, type LeaseKit } from './leaseDispatch'

const kit: LeaseKit = { kitLeases, withObjectLease, colourOf }

/** An agent's step takes the same leases as the person's command (`useKitSession`'s `agentLeaseScope`). */
export const agentLeaseScope = (command: string, params: Record<string, unknown>, doc: KitEngine) => agentScopeFor(doc, command, params)

/**
 * The session with leases around the person's edits: commands, and the engine tools' presses,
 * releases and keys. Without a host that serves leases (nobody to coordinate with) it is the
 * session as it is.
 */
export function useSlideLeases<T>(host: HostConnection, session: KitSession<T>, t: Strings): KitSession<T> {
  const doc = session.doc
  const available = host.init.capabilities.includes('lease')
  const holds = useMemo(gestureState, [doc])
  useEffect(() => (available ? installLeases(kitLeases(host)) : undefined), [host, available])
  useEffect(() => () => { void holds.pointer.end() }, [holds])
  const { run, tool } = session
  const calls = useMemo(() => {
    if (!available || !doc) return null
    const editingText = () => (doc.info.inspected as { editingText?: boolean } | undefined)?.editingText === true
    return leaseDispatch(host, { doc, run, tool }, editingText, holds, t, kit)
  }, [available, doc, host, holds, run, tool, t])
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
