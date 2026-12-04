import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import type { KitCommentAnchor, KitShownThread } from '@kition/sdk/protocol'
import { toast, useKitEditorState, useKitSession, usePresence, useRemoteSelections, type HostConnection, type KitEngineInfo, type KitPresence, type KitViewState, type KitModuleManifest, type PresenceRect, type Strings } from '@kition/sdk/editor'
import { useSlideView } from './useSlideView'
import { canvasColor } from './backdrop'
import { clipboardCommand } from './clipboard'
import { COPY_ROWS, copyPath } from './copyRows'
import { agentLeaseScope, useRemovedEdits, useSlideLeases } from './leases'
import kit from '../../kit.json'

/**
 * The engine, from this package's own folder: one slide at a time, on the host's canvas color.
 * Called after the host's theme is applied.
 */
export function slidesManifest(commentOnlyAs: string | null = null): KitModuleManifest {
  const canvas = canvasColor()
  return {
    kitId: 'kit.slide',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_slide_kit',
    documentClass: 'SlideDocument',
    // The web build embeds only a Japanese CJK face and Inter: build-engine.sh copies these from
    // kition-fonts, Chinese and the metric-compatible stand-ins for the fonts slides ask for.
    fonts: [
      'DroidSansFallbackFull.ttf',
      'Carlito-Regular.ttf',
      'Carlito-Bold.ttf',
      'Carlito-Italic.ttf',
      'Carlito-BoldItalic.ttf',
      'Caladea-Regular.ttf',
      'Caladea-Bold.ttf',
      'Arimo-Variable.ttf',
      'Arimo-Italic-Variable.ttf',
      'Tinos-Regular.ttf',
      'Tinos-Bold.ttf',
      'Cousine-Regular.ttf',
      'Cousine-Bold.ttf',
    ].map((file) => new URL(`./fonts/${file}`, document.baseURI).href),
    setup: [
      { method: 'setSingle', args: [true] },
      ...(canvas ? [{ method: 'setBackdrop', args: [canvas] }] : []),
      ...(commentOnlyAs !== null ? [{ method: 'setCommentOnly', args: [commentOnlyAs] }] : []),
    ],
    // What a commenter's read-only session runs (kit.json `collaboration.comments.commands`).
    commentCommands: kit.collaboration.comments.commands,
  }
}

/** Who comments here and how (Kit UI protocol `document.comments`, Kit Standard 2.0 rule M23). */
export type CommentAccess = { me: string | null; name?: string; canComment: boolean; othersReadOnly: boolean }

/**
 * The host's `document.comments`; without it the person is unknown, may comment unless the
 * document is read-only, and others' threads are writable.
 */
export function commentAccess(host: HostConnection): CommentAccess {
  const given = host.init.document.comments
  if (!given) return { me: null, canComment: host.readOnly !== true, othersReadOnly: false }
  return { me: given.me ?? null, ...(given.name ? { name: given.name } : {}), canComment: given.canComment === true, othersReadOnly: given.othersReadOnly === true }
}

/**
 * A commenter's document is read-only for its content yet takes comments: the session stays
 * read-only, and kit-editor lets the manifest's `commentCommands` through as long as they change only
 * comment objects. The engine, told to (`setCommentOnly`), writes them as the commenter.
 */
function isCommenter(host: HostConnection, access: CommentAccess) {
  return host.readOnly === true && access.canComment
}

export type SlideArea = { x0: number; y0: number; x1: number; y1: number }

/** What the editor reads from the engine's `inspect()`. */
export type SlidesInfo = {
  slides: number
  contentRevision: number
  current: number
  /** The current slide on the canvas. */
  area: SlideArea | null
  selected: number
  editingText: boolean
  /** Characters are selected in the text being edited (not only a caret). */
  textSelected: boolean
  selectedKinds: string[]
  /** The slides selected in the slide panel (indexes from 0, in deck order); the current one alone unless several are. */
  selectedSlides: number[]
  target: { kind: 'slides' | 'master' | 'layout'; master?: number; layout?: number }
  masters: Array<{ index: number; name: string; layouts: Array<{ index: number; name: string }> }>
}

/**
 * `describe`, answering the same object while what it describes is the same: a drag sample or a
 * hover refreshes the engine's info without changing anything the editor reads from it, and the
 * editor's parts that read it then stay as they are.
 */
function steadyDescribe() {
  let last: { json: string; info: SlidesInfo } | null = null
  return (info: KitEngineInfo): SlidesInfo => {
    const next = describe(info)
    const json = JSON.stringify(next)
    if (last?.json === json) return last.info
    last = { json, info: next }
    return next
  }
}

/** Sets a state to `next` unless it holds the same thing already (a query answered as before). */
function keep<T>(set: (update: (was: T) => T) => void, next: T) {
  const json = JSON.stringify(next)
  set((was) => (JSON.stringify(was) === json ? was : next))
}

function describe(info: KitEngineInfo): SlidesInfo {
  const inspected = info.inspected as { contentRevision?: number; slides?: Array<{ area?: { x: number; y: number; width: number; height: number } | null }>; slide?: number; selection?: number; editingText?: boolean; textSelected?: boolean; selectedKinds?: string[]; selectedSlides?: number[]; target?: SlidesInfo['target']; masters?: SlidesInfo['masters'] }
  const slides = inspected.slides ?? []
  const current = inspected.slide ?? 0
  const area = slides[current]?.area
  return {
    slides: slides.length,
    contentRevision: inspected.contentRevision ?? 0,
    current,
    area: area ? { x0: area.x, y0: area.y, x1: area.x + area.width, y1: area.y + area.height } : null,
    selected: inspected.selection ?? 0,
    editingText: inspected.editingText === true,
    textSelected: inspected.textSelected === true,
    selectedKinds: inspected.selectedKinds ?? [],
    selectedSlides: Array.isArray(inspected.selectedSlides) ? inspected.selectedSlides : [current],
    target: inspected.target ?? { kind: 'slides' },
    masters: inspected.masters ?? [],
  }
}

/** `format.state`: the formatting at the selection. */
export type FormatState = {
  font?: string
  size?: number | null
  bold?: boolean
  italic?: boolean
  underline?: boolean
  strike?: boolean
  superscript?: boolean
  subscript?: boolean
  bullets?: boolean
  numbering?: boolean
  align?: string | null
  painter?: boolean
}

/** `file.inspect`: the slides' layouts, slides, sections, and fonts. */
export type DocumentFacts = {
  layouts: Array<{ id: number; name: string }>
  slides: Array<{ id: number; index: number; hidden: boolean; layout?: string; title?: string }>
  /** The sections in deck order, each with how many slides it has. */
  sections: Array<{ name: string; slides?: number }>
  fonts?: { major: string; minor: string }
  /** The theme's name (the current master's). */
  theme?: string | null
  selection?: { shapes: number[] }
}

/**
 * A host's comment thread as this editor marks it (Kit UI protocol 2.6 section 7k): where its
 * anchor is now (`comment.place`), in slide points. `rect` is its shape's box, `point` the point it
 * was left at; neither, the slide itself. `slide` null: nothing of it is left to mark.
 */
export type HostMark = KitShownThread & { slide: number | null; rect: { x: number; y: number; width: number; height: number } | null; point: { x: number; y: number } | null }

type Placed = { found?: boolean; slide?: number | null; rect?: HostMark['rect']; point?: HostMark['point'] }

/**
 * Commands that act on the selection and need nothing else (their `ids` default to it): from a
 * menu or a shortcut they run at once, never through a parameter form.
 */
const ON_SELECTION = new Set([
  'arrange.bringToFront',
  'arrange.bringForward',
  'arrange.sendBackward',
  'arrange.sendToBack',
  'arrange.group',
  'arrange.ungroup',
  'arrange.rotateLeft',
  'arrange.rotateRight',
  'arrange.flipHorizontal',
  'arrange.flipVertical',
  'image.reset',
])

/** The protocol's plain-text rule (UI-V6) for a label: one line, no control or bidirectional formatting characters. */
// eslint-disable-next-line no-control-regex
const labelText = (text: string) => text.replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069\u200e\u200f\u061c]+/g, ' ').trim().slice(0, 500)

function useSlidesState(host: HostConnection, t: Strings) {
  const access = useMemo(() => commentAccess(host), [host])
  const commenter = isCommenter(host, access)
  const manifest = useMemo(() => slidesManifest(commenter ? (access.me ?? '') : null), [commenter, access])
  // The host hands over the stored replica whatever the file's stamp (UI-R1); the engine records a
  // file changed outside Kition onto it as one `import` change (`open_with_replica`).
  const described = useMemo(steadyDescribe, [])
  // Live editing (Kit UI protocol `live-editing`): the SDK offers it once the engine is open; an
  // edit of what someone else may be editing takes its leases first (`./leases`).
  // The person's view (slide and zoom) as the host keeps it after each save (`./viewState`).
  const keptView = useRef<(() => KitViewState | undefined) | null>(null)
  const session = useSlideLeases(host, useKitSession(host, manifest, described, { agentLeaseScope, viewState: () => keptView.current?.() }), t)
  const editor = useKitEditorState(session, host, t, 'slides')
  const view = useSlideView()
  const { doc, change } = session
  const { query } = editor
  const [format, setFormat] = useState<FormatState>({})
  const [facts, setFacts] = useState<DocumentFacts>({ layouts: [], slides: [], sections: [] })
  const [notes, setNotes] = useState('')
  /** Whether the link dialog (Insert › Link, Cmd+K) is open. */
  const [linking, setLinking] = useState(false)
  /** Opens the slide's context menu for the selection as it is (Shift+F10): the canvas sets it. */
  const contextMenu = useRef<(() => void) | null>(null)

  // After every change: the selection's formatting, the slides' facts, the slide's notes. Not for
  // each step of a pointer gesture (`change.gesture`: a drag's moves): its release asks once.
  const current = session.state?.current ?? 0
  const gesture = change.gesture === true
  useEffect(() => {
    if (!doc || gesture) return
    let stale = false
    void (async () => {
      const [state, inspected, slide] = await Promise.all([
        query<FormatState>('format.state'),
        query<DocumentFacts>('file.inspect'),
        query<{ notes?: string }>('slide.inspect', { index: current, select: false }),
      ])
      if (stale) return
      keep(setFormat, state ?? {})
      if (inspected) keep(setFacts, { layouts: inspected.layouts ?? [], slides: inspected.slides ?? [], sections: inspected.sections ?? [], fonts: inspected.fonts, theme: inspected.theme, selection: inspected.selection })
      setNotes(slide?.notes ?? '')
    })()
    return () => {
      stale = true
    }
  }, [change.revision, current, doc, query, gesture])

  // Comment threads the host keeps (Kit UI protocol 2.6 section 7k, capability `comment-anchors`):
  // the host sends them all each time, the editor places each anchor on its slide now, and the
  // host asks whether anchors are still found.
  const hostComments = host.commentAnchors
  const [hostThreads, setHostThreads] = useState<KitShownThread[]>([])
  const [hostMarks, setHostMarks] = useState<HostMark[]>([])
  const latestQuery = useRef(query)
  latestQuery.current = query
  useEffect(() => (hostComments ? host.onComments(setHostThreads) : undefined), [host, hostComments])
  const placeAnchors = useCallback(async (anchors: KitCommentAnchor[]) => {
    if (!anchors.length) return [] as Placed[]
    const placed = await latestQuery.current<Placed[]>('comment.place', { anchors })
    return Array.isArray(placed) ? placed : []
  }, [])
  useEffect(() => {
    if (!hostComments || !doc) return
    host.locateComments(async (anchors) => {
      const placed = await placeAnchors(anchors)
      return anchors.map((_, index) => placed[index]?.found === true)
    })
  }, [host, hostComments, doc, placeAnchors])
  useEffect(() => {
    if (!doc || !hostThreads.length) {
      setHostMarks((was) => (was.length ? [] : was))
      return
    }
    if (gesture) return
    let stale = false
    void placeAnchors(hostThreads.map((thread) => thread.anchor)).then((placed) => {
      if (stale) return
      setHostMarks(hostThreads.map((thread, index) => {
        const at = placed[index]
        return { ...thread, slide: typeof at?.slide === 'number' ? at.slide : null, rect: at?.rect ?? null, point: at?.point ?? null }
      }))
    })
    return () => {
      stale = true
    }
  }, [hostThreads, session.state?.contentRevision, doc, placeAnchors, gesture])
  /** Where the person last pressed on the current slide with nothing under the pointer, in slide points. */
  const commentPoint = useRef<{ slide: number; x: number; y: number } | null>(null)

  // Presence (Kit UI protocol section 7e): the selected shapes as KDM object ids, the caret and
  // selected text by paragraph and character, and the slide shown, shared with the other people in
  // the slide file; and how often another writer deleted the shape being typed in.
  const [local, setLocal] = useState<KitPresence | null>(null)
  const [removed, setRemoved] = useState(0)
  useEffect(() => {
    if (!doc || gesture) return
    let stale = false
    void doc.invoke<string>('collaborationState').then((raw) => {
      if (stale) return
      const shared = JSON.parse(raw) as { presence?: KitPresence; removed?: number }
      if (shared.presence) keep(setLocal, shared.presence)
      setRemoved(shared.removed ?? 0)
    }, () => undefined)
    return () => {
      stale = true
    }
  }, [change.revision, session.state, doc, gesture])
  useRemovedEdits(host, removed, t('peerRemovedEdit'))
  const { peers } = usePresence(host, local)
  const wanted = useMemo(() => [...new Set(peers.flatMap((peer) => peer.selection))], [peers])
  const [boxes, setBoxes] = useState<Map<string, PresenceRect>>(() => new Map())
  useEffect(() => {
    if (!doc || !wanted.length) {
      setBoxes((was) => (was.size ? new Map() : was))
      return
    }
    if (gesture) return
    let stale = false
    void query<Array<PresenceRect & { id: string }>>('presence.locate', { ids: wanted }).then((placed) => {
      if (!stale) setBoxes(new Map((Array.isArray(placed) ? placed : []).map(({ id, ...rect }) => [id, rect])))
    })
    return () => {
      stale = true
    }
  }, [wanted, current, change.revision, doc, query, gesture])
  const locate = useCallback((id: string) => boxes.get(id) ?? null, [boxes])
  const remoteSelections = useRemoteSelections(peers, locate)

  /** Writes the slides in `extension`'s format beside them, through the host, and says where (`./copyRows`). */
  const writeCopy = async (extension: string): Promise<string | null> => {
    if (!doc) return null
    try {
      const { path, name } = host.init.document
      const bytes = await doc.invoke<Uint8Array>('bytesAs', `slides.${extension}`)
      const written = await host.exportFile(copyPath(path, name, extension), bytes)
      toast('success', t('copyWritten', { name: written.slice(written.lastIndexOf('/') + 1) }))
      // Saved as the kit's own format: the person goes on in the new file, in this tab (the host
      // replaces the tab only for a file this frame just wrote; the .pptx stays as last saved).
      if (extension === 'kslide') void host.peer.request('host/open', { link: { path: `/${written}` }, placement: 'tab' }).catch(() => undefined)
      return JSON.stringify({ path: written })
    } catch (error) {
      toast('error', t('copyFailed'), error instanceof Error ? error.message : String(error))
      return null
    }
  }
  const run: typeof editor.run = async (id, params) => {
    // The File menu's rows for the other format (Save as Kition Presentation, Export › PowerPoint).
    const extension = COPY_ROWS.get(id)
    if (extension) return writeCopy(extension)
    // A command the frame opens a dialog or a panel for (Export…, Print…, Properties…, New Comment,
    // Comments) opens it, never the parameter form.
    if (params === undefined && editor.opensFor(id)) return editor.run(id)
    // Link takes an address or a slide in its own dialog, not the parameter form.
    if (id === 'link.insert' && params === undefined) {
      setLinking(true)
      return null
    }
    if (['media.play', 'media.pause', 'media.stop'].includes(id)) {
      view.setPane('media')
      view.setMediaAction((previous) => ({ kind: id.slice(6), revision: previous.revision + 1 }))
      return null
    }
    if (id === 'show.fromStart' || id === 'show.fromCurrent') {
      view.present(id === 'show.fromStart' ? 0 : current)
      return null
    }
    // The ribbon's Copy, Cut and Paste go through the system clipboard.
    const viaClipboard = clipboardCommand(id, params)
    if (viaClipboard) return viaClipboard
    if (id === 'spelling.check' || id === 'accessibility.check') {
      view.setPane(id === 'spelling.check' ? 'spelling' : 'accessibility')
      return null
    }
    // Agent schemas keep conditional parameters optional. In the editor, a field-based
    // command still needs a form unless its native button intentionally uses defaults.
    const command = editor.byId.get(id)
    if (params === undefined && command && Object.keys(command.schema ?? {}).length > 0 && !['slide.new', 'slide.reset', 'view.slideMaster', 'master.insertLayout'].includes(id) && !ON_SELECTION.has(id)) {
      editor.ask(id)
      return null
    }
    return editor.run(id, params)
  }
  /**
   * The anchor of a new comment a host keeps (`comment.anchor`): the selected text or shapes, else
   * the point last pressed on the slide, else the slide, with the slide's title as its label. Null
   * in a read-only session without a replica yet (making one would be an edit).
   */
  const hostAnchor = async (): Promise<KitCommentAnchor | null> => {
    const point = commentPoint.current?.slide === current && !facts.selection?.shapes?.length ? commentPoint.current : null
    const anchor = await query<KitCommentAnchor | null>('comment.anchor', point ? { x: point.x, y: point.y } : {})
    if (!anchor) return null
    const title = facts.slides[Number(anchor.page)]?.title
    const label = title ? labelText(title) : ''
    return { ...anchor, ...(label ? { label } : {}) }
  }
  /** New Comment (Insert, Review, the context menu, Cmd+Alt+M): through the host when it keeps threads, else the frame's panel. */
  const newComment = () => run('comment.add')
  return {
    ...editor,
    run,
    /** The copy rows are the kit's own, not engine commands: they are there while slides are open. */
    enabled: (id: string) => (COPY_ROWS.has(id) ? doc != null : editor.enabled(id)),
    /** The frame's run without the editor's own routes (the clipboard's commands go through it). */
    plainRun: editor.run,
    session,
    format,
    facts,
    notes,
    view,
    linking,
    setLinking,
    contextMenu,
    access,
    commenter,
    newComment,
    hostAnchor,
    /** Whether the person may start a comment: through the host when it keeps threads, else in the file. */
    canNewComment: access.canComment && (!hostComments || host.hasService('comment.create')),
    hostComments,
    hostMarks,
    commentPoint,
    remoteSelections,
    peers,
    keptView,
  }
}

export type Slides = ReturnType<typeof useSlidesState>

const SlidesContext = createContext<Slides | null>(null)

export function SlidesProvider({ host, t, children }: { host: HostConnection; t: Strings; children: (slides: Slides) => React.ReactNode }) {
  const slides = useSlidesState(host, t)
  return <SlidesContext.Provider value={slides}>{children(slides)}</SlidesContext.Provider>
}

export function useSlides() {
  const slides = useContext(SlidesContext)
  if (!slides) throw new Error('useSlides outside SlidesProvider')
  return slides
}
