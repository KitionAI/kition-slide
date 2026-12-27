import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import { toast, useKitEditorState, useKitSession, usePresence, useRemoteSelections, type HostConnection, type KitEngineInfo, type KitPresence, type KitViewState, type KitModuleManifest, type PresenceRect, type Strings } from '@kition/sdk/editor'
import { seriesLooksInEntries } from './chartSeries'
import { useSlideView } from './useSlideView'
import { canvasColor } from './backdrop'
import { clipboardCommand } from './clipboard'
import { NotKept, SlideAssets } from './assets'
import { COPY_ROWS, copyPath } from './copyRows'
import { hostAssetStore } from './hostAssets'
import { NotesDrafts, type SlideNotes } from './notesDraft'
import { useOwnFile } from './ownFile'
import { agentLeaseScope, useRemovedEdits, useSlideLeases } from './leases'
import { letCommenterPoint } from './commenterPointer'
import kit from '../../kit.json'

/**
 * The engine, from this package's own folder: one slide at a time, on the host's canvas color.
 * Called after the host's theme is applied.
 */
export function slidesManifest(commentOnlyAs: string | null = null, identity: { me: string; name: string } | null = null): KitModuleManifest {
  const canvas = canvasColor()
  return {
    kitId: 'kit.slide',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_slide_kit',
    documentClass: 'SlideDocument',
    setup: [
      { method: 'setSingle', args: [true] },
      ...(canvas ? [{ method: 'setBackdrop', args: [canvas] }] : []),
      ...(commentOnlyAs !== null ? [{ method: 'setCommentOnly', args: [commentOnlyAs] }] : []),
      // The person writes comments as themselves, whatever a command names (decision D5).
      ...(identity ? [{ method: 'setIdentity', args: [identity.me, identity.name] }] : []),
    ],
    // What a commenter's read-only session runs (kit.json `collaboration.comments.commands`).
    commentCommands: kit.collaboration.comments.commands,
    sharedComments: kit.collaboration.comments.shared,
  }
}

/** Who comments here and how (Kit UI protocol `document.comments`, Kit Standard 2.0 rule M23). */
export type CommentAccess = { me: string | null; name?: string; canComment: boolean }

/**
 * The host's `document.comments`; without it the person is unknown and may comment unless the
 * document is read-only. What they may change of others' comments is the shared rule (CM-C12).
 */
export function commentAccess(host: HostConnection): CommentAccess {
  const given = host.init.document.comments
  if (!given) return { me: null, canComment: host.readOnly !== true }
  return { me: given.me ?? null, ...(given.name ? { name: given.name } : {}), canComment: given.canComment === true }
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
  /** The current slide's id (`slide:<n>`). */
  currentId?: string
  /** Every slide's id, in deck order: a comment's anchor names its slide by it (`page`). */
  slideIds: string[]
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
  /** Each layout by the id slide.layout takes: its type, or `layout:<identity>` for a custom one. */
  masters: Array<{ index: number; name: string; layouts: Array<{ index: number; id: string; name: string }> }>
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
  const inspected = info.inspected as { contentRevision?: number; slides?: Array<{ id?: string; area?: { x: number; y: number; width: number; height: number } | null }>; slide?: number; selection?: number; editingText?: boolean; textSelected?: boolean; selectedKinds?: string[]; selectedSlides?: number[]; target?: SlidesInfo['target']; masters?: SlidesInfo['masters'] }
  const slides = inspected.slides ?? []
  const current = inspected.slide ?? 0
  const area = slides[current]?.area
  return {
    slides: slides.length,
    contentRevision: inspected.contentRevision ?? 0,
    current,
    currentId: slides[current]?.id,
    slideIds: slides.map((slide) => slide.id ?? ''),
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

/** `format.state`: the formatting at the selection, as set (`null`: inherited) and, under `effective`, in effect. */
export type FormatStateRead = { painter?: boolean; effective?: FormatState }

/** The formatting in effect at the selection, as the ribbon shows it (`format.state`'s `effective`). */
export type FormatState = {
  fontFamily?: string
  fontSize?: number | null
  bold?: boolean
  italic?: boolean
  underline?: boolean
  strikethrough?: boolean
  superscript?: boolean
  subscript?: boolean
  bullets?: boolean
  numbering?: boolean
  align?: string | null
  painter?: boolean
}

/** `file.inspect`: the slides' layouts, slides, sections, and fonts. */
export type DocumentFacts = {
  /** Each layout by the id slide.layout takes: its type, or `layout:<identity>` for a custom one. */
  layouts: Array<{ id: string; name: string }>
  /** Each slide by its id (`slide:<n>`), in deck order. */
  slides: Array<{ id: string; hidden: boolean; layout?: string; title?: string }>
  /** The sections in deck order, each by its id (`section:<identity>`) with its slides' ids. */
  sections: Array<{ id: string; name: string; slides?: string[] }>
  fonts?: { major: string; minor: string }
  /** The theme's name (the current master's). */
  theme?: string | null
  selection?: { shapes: number[] }
}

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

function useSlidesState(host: HostConnection, t: Strings) {
  const access = useMemo(() => commentAccess(host), [host])
  const commenter = isCommenter(host, access)
  const manifest = useMemo(
    () => slidesManifest(commenter ? (access.me ?? '') : null, access.me ? { me: access.me, name: access.name ?? '' } : null),
    [commenter, access],
  )
  // The host hands over the stored KDM state whatever the file's stamp (UI-R1); the engine records a
  // file changed outside Kition onto it as one `import` change (`open_with_kdm_state`).
  const described = useMemo(steadyDescribe, [])
  // Live editing (Kit UI protocol `live-editing`): the SDK offers it once the engine is open; an
  // edit of what someone else may be editing takes its leases first (`./leases`).
  // The person's view (slide and zoom) as the host keeps it after each save (`./viewState`).
  const keptView = useRef<(() => KitViewState | undefined) | null>(null)
  const leased = useSlideLeases(host, useKitSession(host, manifest, described, { agentLeaseScope, viewState: () => keptView.current?.() }), t)
  const { doc } = leased
  // The slides' media in the host's asset store (assets.ts).
  const assets = useMemo(
    () =>
      doc
        ? new SlideAssets(hostAssetStore(host), {
            assets: async () => JSON.parse(await doc.invoke<string>('assetsToKeep')) as Array<{ asset: string; mime: string }>,
            shown: async () => JSON.parse(await doc.invoke<string>('shownAssets')) as Array<{ asset: string; mime: string }>,
            lacking: async () => JSON.parse(await doc.invoke<string>('lackingAssets')) as string[],
            revision: () => doc.invoke<number>('contentRevision'),
            bytes: (ref) => doc.invoke<Uint8Array>('assetBytes', ref),
            wanted: async () => JSON.parse(await doc.invoke<string>('wantedAssets')) as string[],
            give: (ref, bytes) => doc.invoke<boolean>('addAsset', ref, bytes),
            unheld: async () => JSON.parse(await doc.invoke<string>('unheldAssets')) as Array<{ asset: string; mime: string }>,
          })
        : null,
    [host, doc],
  )
  const session = useOwnFile(host, leased, assets, t)
  const editor = useKitEditorState(session, host, t, 'slides')
  const view = useSlideView()
  const { change } = session
  const { query } = editor
  // A commenter selects shapes and words with the pointer as anyone does (`./commenterPointer`).
  if (commenter && doc) letCommenterPoint(doc)
  const [format, setFormat] = useState<FormatState>({})
  const [facts, setFacts] = useState<DocumentFacts>({ layouts: [], slides: [], sections: [] })
  const [notes, setNotes] = useState<SlideNotes>({ slide: undefined, text: '' })
  /** The speaker notes typed and not yet the slides' (`./notesDraft`): kept while the pane is closed. */
  const commands = useRef<typeof editor.run | null>(null)
  const [notesDrafts] = useState(() => new NotesDrafts(async (call) => ((await commands.current?.('slide.notes', call)) ?? null) !== null))
  /** Whether the link dialog (Insert › Link, Cmd+K) is open. */
  const [linking, setLinking] = useState(false)
  /** Opens the slide's context menu for the selection as it is (Shift+F10): the canvas sets it. */
  const contextMenu = useRef<(() => void) | null>(null)

  // After every change: the selection's formatting, the slides' facts, the slide's notes. Not for
  // each step of a pointer gesture (`change.gesture`: a drag's moves): its release asks once.
  const current = session.state?.current ?? 0
  const currentId = session.state?.currentId
  const gesture = change.gesture === true
  useEffect(() => {
    if (!doc || gesture) return
    let stale = false
    void (async () => {
      const [state, inspected, slide] = await Promise.all([
        query<FormatStateRead>('format.state'),
        query<DocumentFacts>('file.inspect'),
        query<{ id?: string; notes?: string }>('slide.inspect', { index: current, select: false }),
      ])
      if (stale) return
      keep(setFormat, state ? { ...state.effective, painter: state.painter } : {})
      if (inspected) notesDrafts.keepThose((inspected.slides ?? []).map((slide) => slide.id))
      if (inspected) keep(setFacts, { layouts: inspected.layouts ?? [], slides: inspected.slides ?? [], sections: inspected.sections ?? [], fonts: inspected.fonts, theme: inspected.theme, selection: inspected.selection })
      keep(setNotes, { slide: slide?.id ?? currentId, text: slide?.notes ?? '' })
    })()
    return () => {
      stale = true
    }
  }, [change.revision, current, currentId, doc, query, gesture, notesDrafts])
  useEffect(() => notesDrafts.read(notes), [notesDrafts, notes])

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
    void query<Array<{ id: string; area: PresenceRect }>>('presence.locate', { ids: wanted }).then((placed) => {
      if (!stale) setBoxes(new Map((Array.isArray(placed) ? placed : []).map(({ id, area }) => [id, area])))
    })
    return () => {
      stale = true
    }
  }, [wanted, current, change.revision, doc, query, gesture])
  const locate = useCallback((id: string) => boxes.get(id) ?? null, [boxes])
  const remoteSelections = useRemoteSelections(peers, locate)

  /**
   * Writes the slides in `extension`'s format beside them, through the host, and says where
   * (`./copyRows`). A `.kslide` names its pictures and media: each is in the host's store first
   * (`SlideAssets.writeKept`). A `.pptx` holds them, and the engine refuses one while it lacks some.
   */
  const writeCopy = async (extension: string): Promise<string | null> => {
    if (!doc || !assets) return null
    try {
      const { path, name } = host.init.document
      const write = () => doc.invoke<Uint8Array>('bytesAs', `slides.${extension}`)
      const bytes = await (extension === 'kslide' ? assets.writeKept(write) : assets.arrive().then(write))
      const written = await host.exportFile(copyPath(path, name, extension), bytes)
      toast('success', t('copyWritten', { name: written.slice(written.lastIndexOf('/') + 1) }))
      // Saved as the kit's own format: the person goes on in the new file, in this tab (the host
      // replaces the tab only for a file this frame just wrote; the .pptx stays as last saved).
      if (extension === 'kslide') void host.peer.request('host/open', { link: { path: `/${written}` }, placement: 'tab' }).catch(() => undefined)
      return JSON.stringify({ path: written })
    } catch (error) {
      const why = error instanceof NotKept ? (error.count ? t('copyMediaNotKept', { count: error.count }) : t('copyKeptChanging')) : error instanceof Error ? error.message : String(error)
      toast('error', t('copyFailed'), why)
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
    // The Alt Text form opens with the selected shape's own text and mark: what is left in it stays,
    // and an emptied field, which the form leaves out, clears the text. Of several shapes it opens
    // empty, and their texts change only by what is written in it.
    if (id === 'shape.altText' && params?.altText === undefined) {
      const selected = facts.selection?.shapes ?? []
      const one = selected.length === 1 && params?.ids === undefined
      if (params !== undefined) return editor.run(id, one ? { ...params, altText: '' } : params)
      const read = one ? await query<{ shape?: { altText?: string; decorative?: boolean } }>('shape.inspect', { id: selected[0] }) : null
      editor.ask(id, { altText: read?.shape?.altText, decorative: read?.shape?.decorative === true })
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
    // What an export draws is here before it is drawn (the engine refuses one that lacks a picture).
    if (id === 'file.print' || (id === 'file.export' && params !== undefined)) await assets?.arrive().catch(() => 0)
    // Agent schemas keep conditional parameters optional. In the editor, a field-based
    // command still needs a form unless its native button intentionally uses defaults.
    const command = editor.byId.get(id)
    if (params === undefined && command && Object.keys(command.schema ?? {}).length > 0 && !['slide.new', 'slide.reset', 'view.slideMaster', 'master.insertLayout'].includes(id) && !ON_SELECTION.has(id)) {
      editor.ask(id)
      return null
    }
    // The shared chart controls give a series' look as `seriesFormat`: written in the series' entry,
    // the one form drawing.chart takes (./chartSeries).
    if (id === 'drawing.chart' && params?.seriesFormat !== undefined) {
      return editor.run(id, await seriesLooksInEntries(params, () => editor.query('drawing.describe', {})))
    }
    return editor.run(id, params)
  }
  commands.current = run
  /** New Comment (Insert, Review, the context menu, Cmd+Alt+M): the frame's panel, a thread in the slides (S5). */
  const newComment = () => run('comment.add')
  return {
    ...editor,
    run,
    /** The copy rows are the kit's own, not engine commands: they are there while slides are open. */
    enabled: (id: string) => (COPY_ROWS.has(id) ? doc != null : editor.enabled(id)),
    /** The frame's run without the editor's own routes (the clipboard's commands go through it). */
    plainRun: editor.run,
    session,
    assets,
    format,
    facts,
    /** The current slide's speaker notes, and what was typed as notes and is not written yet. */
    notes: notes.text,
    notesDrafts,
    view,
    linking,
    setLinking,
    contextMenu,
    access,
    commenter,
    newComment,
    /** Whether the person may start a comment (a thread in the slides). */
    canNewComment: access.canComment,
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
