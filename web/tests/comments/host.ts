/**
 * A host that keeps comment threads itself (Kit UI protocol 2.6 section 7k), for
 * tests/comments.mjs, which checks the Slide editor does not use them (it keeps comments in the
 * slides, S5): it serves `comment.create` (a new thread per anchor, shown back to the kit with
 * `comments/show` as a host does once the person posts), hears `comments/activated`, and asks
 * `comments/locate`. For tests/comment-panel.mjs it also finds people to mention
 * (`people.mention`, from `people`) and records whom it is asked to tell (`people.notify`). It keeps the document's KDM state next to the file (capability `kdm-state`), as a
 * co-editing host keeps its room, so anchors made in one session are found in the next; `reopen`
 * opens the document again, as `viewer` or `commenter` too, or another file `put` gave it.
 */
import { mountKit, type KitConnection } from '@kition/base/host'
import type { KitCommentAnchor, KitPerson, KitShownThread, StoredKdmState } from '@kition/base/protocol'
import { modesInit, roleInit } from '@kition/base/dev-host'

type CommentsHost = {
  connection: KitConnection | null
  created: KitCommentAnchor[]
  activated: string[]
  /** The people `people.mention` finds, and each `people.notify` call it was given. */
  people: KitPerson[]
  notified: { people: string[]; message: string; anchor?: KitCommentAnchor }[]
  threads: KitShownThread[]
  show: (threads: KitShownThread[]) => void
  locate: (anchors: KitCommentAnchor[]) => Promise<boolean[]>
  reopen: (role: string | null, path?: string) => Promise<void>
  /** Puts a file (its bytes in base64) in the workspace, for `reopen` to open. */
  put: (path: string, base64: string) => void
  /** How many times the kit stored a document's KDM state (a commenter's comments live there). */
  kdmStateWrites: number
}

declare global {
  interface Window {
    commentsHost: CommentsHost
  }
}

const THEME = { colorScheme: 'light' as const, tokens: { '--kit-primary': '#5645d4', '--kit-surface': '#ffffff', '--kit-surface-muted': '#fafaf9', '--kit-canvas': '#f6f5f4', '--kit-text': '#1a1a1a', '--kit-text-muted': '#5d5b54', '--kit-border': '#e5e3df' } }

const host: CommentsHost = {
  connection: null,
  created: [],
  activated: [],
  people: [
    { id: 'user:ada', name: 'Ada Lovelace' },
    { id: 'user:grace', name: 'Grace Hopper' },
    { id: 'user:alan', name: 'Alan Turing' },
  ],
  notified: [],
  threads: [],
  show: (threads) => {
    host.threads = threads
    host.connection?.showComments(threads)
  },
  locate: (anchors) => host.connection?.locateComments(anchors) ?? Promise.resolve(anchors.map(() => false)),
  reopen: (role, path) => open(role, path),
  put: (path, base64) => {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))
    files.set(path, { bytes: bytes.buffer, version: (files.get(path)?.version ?? 0) + 1 })
  },
  kdmStateWrites: 0,
}
window.commentsHost = host

const status = document.getElementById('status') as HTMLElement
const frame = document.getElementById('kit') as HTMLIFrameElement
const params = new URLSearchParams(location.search)
const sample = 'Sample.kslide'
const files = new Map<string, { bytes: ArrayBuffer; version: number }>()
const kdmStates = new Map<string, StoredKdmState>()

async function open(role: string | null, path = sample) {
  host.connection?.close()
  status.textContent = 'opening…'
  if (!files.has(sample)) files.set(sample, { bytes: await (await fetch(new URL('../../sample/Sample.kslide', import.meta.url))).arrayBuffer(), version: 1 })
  const file = files.get(path)!
  frame.src = `${new URL('../../index.html', import.meta.url).href}?${Date.now()}`
  host.connection = await mountKit(frame, {
    origin: location.origin,
    host: { name: 'Comments test host', version: '1' },
    document: { path, name: path, bytes: file.bytes.slice(0), version: String(file.version), ...roleInit(role) },
    theme: THEME,
    locale: 'en-US',
    shortcuts: [],
    ui: { modes: modesInit(params.get('modes')) },
    handlers: {
      read: ({ path: wanted }) => {
        const found = files.get(wanted)
        if (!found) throw new Error(`${wanted} is not in the workspace`)
        return { bytes: found.bytes.slice(0), version: String(found.version), size: found.bytes.byteLength }
      },
      stamp: ({ path: wanted }) => ({ version: files.has(wanted) ? String(files.get(wanted)!.version) : null }),
      write: ({ path: wanted, bytes }) => {
        const version = (files.get(wanted)?.version ?? 0) + 1
        files.set(wanted, { bytes, version })
        return { path: wanted, version: String(version) }
      },
      changed: () => {},
      kdmStateRead: ({ path: wanted }) => kdmStates.get(wanted) ?? null,
      kdmStateWrite: ({ path: wanted, ...stored }) => {
        kdmStates.set(wanted, stored)
        host.kdmStateWrites += 1
      },
      services: {
        'comment.create': ({ anchor }) => {
          host.created.push(anchor)
          const id = `thread-${host.created.length}`
          host.show([...host.threads, { id, anchor, resolved: false, count: 1 }])
          return { thread: id }
        },
        'people.mention': ({ query, limit }) => {
          const wanted = query.toLowerCase()
          return { people: host.people.filter((person) => person.name.toLowerCase().includes(wanted)).slice(0, limit ?? 8) }
        },
        'people.notify': ({ people, message, anchor }) => {
          host.notified.push({ people, message, ...(anchor ? { anchor } : {}) })
          return { notified: people }
        },
      },
      comments: { activated: (id) => host.activated.push(id) },
    },
  })
  status.textContent = `${path} open in ${host.connection.kit.id}`
}

open(params.get('role')).catch((error: unknown) => {
  status.textContent = `failed: ${error instanceof Error ? error.message : String(error)}`
})
