/**
 * Other people on the slide shown (Kit UI protocol 7b, 7e and history by author): their selected
 * shapes, carets with their names and selected text, the shapes they hold, and, on a version opened
 * from the history, what each author changed, each in that person's colour. The SDK's
 * `CollaborationOverlay` draws them over the canvas; this asks the engine where each one is
 * (`collaborationPlaces`, in slide points) and turns that into the canvas's pixels. Nothing here
 * enters the slides, an export, a print or a thumbnail.
 */
import { useEffect, useMemo, useState } from 'react'
import { CollaborationOverlay, useHistoryAuthors, useLeases, type CollaborationLocate, type HostConnection, type KitEngine, type KitPeerPresence, type PresenceRect, type RasterView } from '@kition/base/editor'
import type { SlideArea } from './slides'

type Target = Parameters<CollaborationLocate>[0]

export function SlideCollaboration({ host, peers, doc, revision, area, view }: { host: HostConnection; peers: readonly KitPeerPresence[]; doc: KitEngine | null; revision: unknown; area: SlideArea | null; view: RasterView }) {
  const { leases } = useLeases()
  const authors = useHistoryAuthors(host.historyAuthors)
  const targets: Target[] = []
  for (const peer of peers) {
    targets.push(...peer.selection)
    if (peer.caret) targets.push(peer.caret)
    if (peer.textRange) targets.push(peer.textRange, peer.textRange.focus)
  }
  for (const lease of leases) if (!lease.holder.self) targets.push(lease.scope)
  for (const entry of authors) targets.push(...entry.objects)
  const keys = JSON.stringify([...new Set(targets.map((target) => JSON.stringify(target)))])
  const [places, setPlaces] = useState(() => new Map<string, PresenceRect[]>())
  useEffect(() => {
    if (!doc || keys === '[]') {
      setPlaces((was) => (was.size ? new Map() : was))
      return
    }
    let active = true
    const names: string[] = JSON.parse(keys)
    void doc
      .invoke<string>('collaborationPlaces', JSON.stringify(names.map((name) => JSON.parse(name))))
      .then((raw) => {
        const rects: PresenceRect[][] = JSON.parse(raw)
        if (active) setPlaces(new Map(names.map((name, index) => [name, rects[index] ?? []])))
      })
      .catch(() => {
        if (active) setPlaces(new Map())
      })
    return () => {
      active = false
    }
  }, [keys, doc, revision])
  const locate = useMemo<CollaborationLocate>(() => (target) => {
    if (!area) return null
    const rects = places.get(JSON.stringify(target)) ?? []
    return rects.map((rect) => ({
      x: (area.x0 + rect.x - view.x) * view.zoom,
      y: (area.y0 + rect.y - view.y) * view.zoom,
      width: rect.width * view.zoom,
      height: rect.height * view.zoom,
    }))
  }, [places, area?.x0, area?.y0, view.x, view.y, view.zoom])
  return <CollaborationOverlay locate={locate} />
}
