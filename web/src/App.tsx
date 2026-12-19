import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  Button,
  HAND_TOOL,
  KitEditorProvider,
  EditorFrame,
  createKitStrings,
  fileTab,
  useEngineTools,
  type CommentAnchor,
  type CommentsOptions,
  type ExportOptions,
  type FrameTab,
  type HostConnection,
  type KitCanvasHandle,
  type RasterView,
} from '@kition/sdk/editor'
import { SlidesProvider, type Slides } from './slides'
import manifest from '../../kit.json'
import { CATALOGS, noteMissingStrings } from './strings'
import { SlidesPanel as PlainSlidesPanel } from './SlidesPanel'
import { NotesPane as PlainNotesPane } from './NotesPane'
import { SlideShow } from './SlideShow'
import { HomeTab as PlainHomeTab } from './ribbon/HomeTab'
import { InsertTab as PlainInsertTab } from './ribbon/InsertTab'
import { DrawTab as PlainDrawTab } from './ribbon/DrawTab'
import { DesignTab as PlainDesignTab } from './ribbon/DesignTab'
import { TransitionsTab as PlainTransitionsTab } from './ribbon/TransitionsTab'
import { SlideShowTab as PlainSlideShowTab } from './ribbon/SlideShowTab'
import { ViewTab as PlainViewTab } from './ribbon/ViewTab'
import { useSlideWheel } from './useSlideWheel'
import { SlideCanvas } from './SlideCanvas'
import { NotesPage } from './NotesPage'
import { MasterPanel as PlainMasterPanel } from './MasterPanel'
import { TaskPane as PlainTaskPane } from './TaskPane'
import { AnimationsTab as PlainAnimationsTab } from './ribbon/AnimationsTab'
import { ReviewTab as PlainReviewTab } from './ribbon/ReviewTab'
import { TableTab as PlainTableTab } from './ribbon/TableTab'
import { ContextTab as PlainContextTab } from './ribbon/ContextTab'
import { PictureFormatTab as PlainPictureFormatTab, ShapeFormatTab as PlainShapeFormatTab } from './ribbon/ShapeFormatTab'
import { ChartTab as PlainChartTab } from './ribbon/ChartTab'
import { RIBBON_MENUS } from './ribbon/menus'
import { useEngineBackdrop } from './backdrop'
import { focusEditor, returnKeyboardLater, takeKeyboardOnOpen, useKeyboardFallback } from './focus'
import { slideKeys, usePopupEscape } from './editorKeys'
import { drawSlideHandle } from './handles'
import { LinkDialog } from './LinkDialog'
import { GridDialog } from './GridDialog'
import { TableDialog } from './ribbon/TableGrid'
import { useEngineSnapping } from './gridSettings'
import { MAX_ZOOM, MIN_ZOOM, fitSlide, steppedCanvas } from './zoom'
import { useSystemClipboard } from './clipboard'
import { SlideContextMenu, type OpenMenu } from './ContextMenu'
import type { ContextTarget } from './contextMenus'
import { PICTURE_FORMATS, exportsSeveralFiles } from './exportFiles'
import { SlideAssets } from './assets'
import { hostAssetStore } from './hostAssets'
import { useSlideViewState } from './viewState'
import { copyRows } from './copyRows'

/**
 * The editor's panels and ribbon tabs, drawn again only when what they read changes: an engine
 * answer that changed nothing of the slides (a hover, a drag sample's overlays) renders the editor
 * itself, not every panel under it.
 */
const SlidesPanel = memo(PlainSlidesPanel)
const NotesPane = memo(PlainNotesPane)
const HomeTab = memo(PlainHomeTab)
const InsertTab = memo(PlainInsertTab)
const DrawTab = memo(PlainDrawTab)
const DesignTab = memo(PlainDesignTab)
const TransitionsTab = memo(PlainTransitionsTab)
const SlideShowTab = memo(PlainSlideShowTab)
const ViewTab = memo(PlainViewTab)
const MasterPanel = memo(PlainMasterPanel)
const TaskPane = memo(PlainTaskPane)
const AnimationsTab = memo(PlainAnimationsTab)
const ReviewTab = memo(PlainReviewTab)
const TableTab = memo(PlainTableTab)
const ContextTab = memo(PlainContextTab)
const PictureFormatTab = memo(PlainPictureFormatTab)
const ShapeFormatTab = memo(PlainShapeFormatTab)
const ChartTab = memo(PlainChartTab)

const HOST_TOOLS = { hand: HAND_TOOL }

/** The kit's names of `file.export`'s fields (their parameters' own names otherwise). */
const EXPORT_FIELD_LABELS: Record<string, string> = {
  layout: 'exportLayout',
  perPage: 'exportPerPage',
  includeHidden: 'exportIncludeHidden',
  textLayer: 'exportTextLayer',
  frame: 'exportFrame',
  dpi: 'exportDpi',
  fps: 'exportFps',
  secondsPerSlide: 'exportSlideTime',
  audio: 'exportAudio',
  quality: 'exportQuality',
  scale: 'exportScale',
}

/** Escape alone, the key that cancels. */
const plainEscape = (event: { key: string; shiftKey: boolean; altKey: boolean; metaKey: boolean; ctrlKey: boolean }) =>
  event.key === 'Escape' && !event.shiftKey && !event.altKey && !event.metaKey && !event.ctrlKey

/** The kinds of object Shape Format is for. */
const SHAPE_KINDS = ['shape', 'textBox', 'placeholder', 'connector', 'group']
/** The tabs that come and go with the selection; the others are the person's own choice. */
const CONTEXT_TABS = new Set(['shapeFormat', 'pictureFormat', 'tableDesign', 'tableLayout', 'chartDesign', 'playback', 'slideMaster'])

/**
 * The tab the selection brings forward: a table's, a chart's, a media
 * object's, a picture's, or a shape's tools; none while text is edited (its formatting is on Home)
 * or with nothing selected.
 */
export function contextTab(kinds: readonly string[], editing: boolean): string | null {
  if (kinds.includes('table')) return 'tableDesign'
  if (kinds.includes('chart')) return 'chartDesign'
  if (kinds.some((kind) => ['media', 'audio', 'video'].includes(kind))) return 'playback'
  if (editing) return null
  if (kinds.some((kind) => SHAPE_KINDS.includes(kind))) return 'shapeFormat'
  if (kinds.includes('picture')) return 'pictureFormat'
  return null
}

export function App({ host }: { host: HostConnection }) {
  const t = useMemo(() => {
    const strings = createKitStrings(CATALOGS, host.init.locale)
    return import.meta.env.DEV ? noteMissingStrings(strings, host.init.locale) : strings
  }, [host])
  return <SlidesProvider host={host} t={t}>{(slides) => <Editor slides={slides} />}</SlidesProvider>
}

/** The status bar's zoom (CM-S2): 10%–400%, − and + to the next multiple of 10% (zoom.ts). */
const ZOOM_CONTROL = { min: MIN_ZOOM, max: MAX_ZOOM, step: 'tens', testIds: { out: 'slides-zoom-out', in: 'slides-zoom-in' } } as const

function Editor({ slides }: { slides: Slides }) {
  const { session, t, view } = slides
  const { doc, change, state } = session
  // The slides' media in the host's asset store (assets.ts): kept there once, and the engine
  // handed the bytes of what it shows and lacks, at open and after every change.
  const assetStore = useMemo(() => hostAssetStore(slides.host), [slides.host])
  const slideAssets = useMemo(
    () =>
      doc
        ? new SlideAssets(assetStore, {
            assets: async () => JSON.parse(await doc.invoke<string>('assets')) as Array<{ asset: string; mime: string }>,
            bytes: (ref) => doc.invoke<Uint8Array>('assetBytes', ref),
            wanted: async () => JSON.parse(await doc.invoke<string>('wantedAssets')) as string[],
            give: (ref, bytes) => doc.invoke<boolean>('addAsset', ref, bytes),
          })
        : null,
    [assetStore, doc],
  )
  const settleTool = session.tool
  // Whether a pointer button is held in the editor: asset hand-over waits for its release.
  const pointerHeld = useRef(false)
  useEffect(() => {
    const down = () => { pointerHeld.current = true }
    const up = () => { pointerHeld.current = false }
    window.addEventListener('pointerdown', down, true)
    window.addEventListener('pointerup', up, true)
    window.addEventListener('pointercancel', up, true)
    return () => {
      window.removeEventListener('pointerdown', down, true)
      window.removeEventListener('pointerup', up, true)
      window.removeEventListener('pointercancel', up, true)
    }
  }, [])
  useEffect(() => {
    // Bytes handed over change what the slides show: the editor takes the engine's new state.
    // Once the document rests (a drag's previews move the revision on every frame and must ask
    // the engine nothing else), not on every revision.
    if (!slideAssets) return undefined
    const sync = () => void slideAssets.sync().then((took) => took && settleTool('tool', [], true))
    // While a button is held (a drag, a resize), wait for its release.
    if (!pointerHeld.current) {
      const rest = setTimeout(sync, 250)
      return () => clearTimeout(rest)
    }
    const release = () => setTimeout(sync, 250)
    window.addEventListener('pointerup', release, { once: true, capture: true })
    return () => window.removeEventListener('pointerup', release, { capture: true })
  }, [change.revision, slideAssets, settleTool])
  const canvas = useRef<KitCanvasHandle>(null)
  const canvasRegion = useRef<HTMLDivElement>(null)
  const viewMemory = useRef<RasterView | null>(null)
  useSlideWheel(canvasRegion, canvas, viewMemory, slides)
  useEngineBackdrop(doc, canvas)
  // Grid and guides: the person's settings steer the engine's snapping and arrow keys.
  useEngineSnapping(doc, view.grid)
  // A viewer's or a commenter's document: fixed for the session (UI-K7).
  const readOnly = slides.host.readOnly === true
  // The system clipboard: its key listener goes before the keyboard's safety net.
  useSystemClipboard({ run: slides.plainRun, query: slides.query, inOrder: session.inOrder, doc, readOnly, editingText: state?.editingText === true, textSelected: state?.textSelected === true, area: state?.area ?? null, canvas, t })
  useKeyboardFallback()
  usePopupEscape()
  // The slides just opened have the keyboard.
  useEffect(() => {
    if (doc) takeKeyboardOnOpen()
  }, [doc])
  const area = useRef(state?.area)
  area.current = state?.area
  // Fit fits the slide, and zoom steps go 10% at a time, from every entry (zoom.ts).
  const zoomCanvas = useMemo(() => steppedCanvas(canvas, () => area.current), [])
  const keys = slideKeys(slides, zoomCanvas)
  const [zoom, setZoom] = useState(1)
  // The person's view (the slide shown and the zoom), kept by the host and put back on open.
  const go = useCallback((index: number) => slides.run('slide.go', { index }), [slides])
  const keptView = useSlideViewState({ host: slides.host, doc, slides: slides.facts.slides, current: state?.current ?? 0, zoom, go, canvas })
  slides.keptView.current = keptView.current
  const [tab, setTab] = useState('home')
  /** The last tab the person chose that is not a contextual one: where a contextual tab goes back to. */
  const ownTab = useRef('home')
  const chooseTab = useCallback((id: string) => {
    setTab(id)
    if (!CONTEXT_TABS.has(id)) ownTab.current = id
  }, [])
  // Selecting an object brings its tab forward, and clearing the selection goes back to the tab
  // the person had; only when what the selection asks for changes, so a tab the person
  // picks meanwhile stays. A read-only document keeps its tab.
  const wanted = readOnly ? null : contextTab(state?.selectedKinds ?? [], state?.editingText === true)
  const lastWanted = useRef<string | null>(null)
  useEffect(() => {
    if (wanted === lastWanted.current) return
    lastWanted.current = wanted
    setTab(wanted ?? ownTab.current)
  }, [wanted])
  // The slide's context menu: open while set. Closing it gives the slide the
  // keyboard again, the text being edited first.
  const [menu, setMenu] = useState<OpenMenu | null>(null)
  const closeMenu = useCallback(() => {
    setMenu(null)
    focusEditor(slides.session.state?.editingText === true)
  }, [slides.session.state?.editingText])
  // Format Object… brings the object's own tab forward (stage 1), Shape Format for text.
  const formatObject = useCallback((target: ContextTarget) => chooseTab(contextTab(target.kinds, false) ?? 'shapeFormat'), [chooseTab])
  const engineTools = useEngineTools(session.tool, doc != null, change, { initial: 'select', hostTools: HOST_TOOLS, drawOverlay: drawSlideHandle })
  const endShow = view.endShow
  // The show ended: the editor goes to the slide shown last and has
  // the keyboard again.
  const showEnded = useCallback((last: number) => {
    endShow()
    if (last !== slides.session.state?.current) void slides.run('slide.go', { index: last })
    returnKeyboardLater()
  }, [endShow, slides])
  // Escape cancels first (KitPointer 4.4): the engine's tool has it while text is edited, shapes
  // are selected or a gesture is under way; else a tool other than Select gives way to Select
  // (a shape tool is put down). Only an Escape with nothing to cancel is left untaken,
  // and an open menu or panel takes Escape before all of them (usePopupEscape).
  // The engine's overlays are drawn by the slide's own canvas decoration (SlideCanvas): handed to
  // kit-editor's canvas, each tool answer would draw the canvas once more before the slide's pixels
  // it changed came back.
  // A person who may only comment selects with the Select tool (shapes, words) as anyone does: the
  // engine changes nothing for them but comments (`./commenterPointer`). They have no other engine
  // tool; a viewer has the hand tool alone (the frame's way for a read-only document).
  const commenter = slides.commenter
  const denyTools = engineTools.setDenied
  const setDenied = useCallback(
    (check: (id: string) => boolean, readOnly?: boolean) => (commenter ? denyTools((id) => id !== 'select' && !(id in HOST_TOOLS), false) : denyTools(check, readOnly)),
    [commenter, denyTools],
  )
  const tools = {
    ...engineTools,
    setDenied,
    decorate: null,
    keyDown: (event: Parameters<typeof engineTools.keyDown>[0]) => {
      if (keys.beforeTool(event, engineTools.keyDown)) return true
      if (engineTools.keyDown(event)) return true
      if (!plainEscape(event) || engineTools.active === 'select') return false
      engineTools.select('select')
      return true
    },
  }

  /** A contextual tab built from the engine's commands under its menus (Playback, Slide Master). */
  const contextual = (id: string) => <ContextTab menu={RIBBON_MENUS[id][0]} extra={RIBBON_MENUS[id].slice(1)} />
  const kinds = state?.selectedKinds ?? []
  const slideCount = state?.slides ?? 1
  const documentName = slides.host.init.document.name
  const currentSlide = state?.current ?? 0
  // File › Export… (CM-F8): the whole deck, the current slide, or a range of slides, for the
  // formats that hold slides. An outline is always the whole deck.
  const exportOptions = useMemo<ExportOptions>(() => {
    const slideFormats = ['pdf', 'mp4', ...PICTURE_FORMATS]
    return {
      baseName: () => documentName.replace(/\.[^.]+$/, '').replace(/[\\/:*?"<>|]/g, '_').trim() || 'Slides',
      defaultScope: 'deck',
      scopes: [
        // A PDF or movie starts with the whole deck. A picture starts with the current slide.
        { id: 'deck', label: t('exportAll'), formats: ['pdf', 'mp4'] },
        { id: 'current', label: t('exportCurrent', { slide: currentSlide + 1 }), formats: slideFormats, params: () => ({ pages: String(currentSlide + 1) }) },
        { id: 'all', label: t('exportAll'), formats: PICTURE_FORMATS, params: () => ({ pages: `1-${slideCount}` }) },
        { id: 'range', label: t('exportRange'), formats: slideFormats, range: true },
      ],
      // A picture of each slide: Choose… asks for a folder when All or the range holds more than one.
      multipleFiles: (value, scope) => exportsSeveralFiles(value.format, scope, value.pages, slideCount),
      formatLabels: { mp4: 'MP4', jpg: 'JPEG', txt: t('exportOutline') },
      fields: (value, _scope, made) =>
        made
          // Slides per page is a handout's.
          .filter((field) => field.name !== 'perPage' || value.layout === 'handouts')
          .map((field) => (EXPORT_FIELD_LABELS[field.name] ? { ...field, label: t(EXPORT_FIELD_LABELS[field.name]) } : field))
          .map((field) => (field.name === 'layout' && field.kind === 'choice' ? { ...field, options: field.options?.map((option) => ({ ...option, label: t(`exportLayout.${option.value}`) })) } : field)),
    }
  }, [t, documentName, slideCount, currentSlide])
  // Comments (CM-C; S5, owner 2026-12-03): threads in the slides (the shared CommentThread and
  // Comment of the KDM state, written to a .pptx as PowerPoint comments); a new thread goes on the
  // selected shapes, else the point last pressed on the slide, else the slide.
  const { commentPoint, query } = slides
  const { me: myId, name: myName } = slides.access
  const own = useCallback(
    (comment: { author: string; name?: string }) =>
      myId != null && (comment.author === myId || (!!myName && comment.author === myName && (comment.name ?? comment.author) === myName)),
    [myId, myName],
  )
  const commentOptions = useMemo<CommentsOptions>(
    () => ({
      markers: 'kit',
      revisionKey: state?.contentRevision,
      panel: true,
      // The panel finds threads by their text, lists the open, resolved, all or the person's own
      // (written by them or mentioning them), and sorts by slide order or newest first.
      searchable: true,
      filters: ['open', 'resolved', 'all', 'mine'],
      sort: 'position',
      // The place is fixed when New Comment is pressed (rule H4): the engine's `comment.anchor`
      // gives the selected words (or the word at the caret) with their range and quote, the
      // selected shapes, else the point last pressed on the slide, else the slide; `comment.add`
      // takes it as it is, whatever becomes of the selection while the comment is written.
      selectionAnchor: async (): Promise<CommentAnchor | null> => {
        const point = commentPoint.current?.slide === currentSlide ? commentPoint.current : null
        const found = await query<CommentAnchor | null>('comment.anchor', point ? { x: Math.round(point.x), y: Math.round(point.y) } : {})
        if (!found) return null
        const ids = found.ids ?? []
        const kind = found.range || found.quote ? 'comments.onText' : ids.length > 1 && !ids.some((id) => id.startsWith('pt:')) ? 'comments.onShape' : 'comments.onSlide'
        return { ...found, label: t(kind, { slide: Number(found.page ?? currentSlide) + 1 }) }
      },
      markerVariant: (anchor) => (anchor.range ? 'range' : 'pin'),
      // A comment's text is changed only by its author, whatever the role (D4, 2026-12-14): by
      // principal id, or by display name for a comment read from a file. An editor deletes any;
      // a commenter only their own.
      canEdit: (comment) => own(comment),
      canDelete: (comment) => !slides.commenter || own(comment),
    }),
    [commentPoint, currentSlide, query, state?.contentRevision, t, own, slides.commenter],
  )
  const tabs: FrameTab[] = [
    // File: Save a Copy…, Export…, Print…, Properties… (the host keeps Save, Open, and Close).
    // The kit's own rows: the slides' other format (`./copyRows`).
    fileTab(slides, { own: copyRows(slides.host.init.document.path, t) }),
    // Each tab's groups hold its commands; there is no catch-all group. A command no group shows is
    // in the Menus mode's menus, the context menus or a key (Edit's Duplicate, Select All).
    { id: 'home', label: t('tab.home'), ribbon: <HomeTab /> },
    { id: 'insert', label: t('tab.insert'), ribbon: <InsertTab /> },
    { id: 'draw', label: t('tab.draw'), ribbon: <DrawTab /> },
    { id: 'design', label: t('tab.design'), ribbon: <DesignTab /> },
    { id: 'transitions', label: t('tab.transitions'), ribbon: <TransitionsTab /> },
    { id: 'animations', label: t('tab.animations'), ribbon: <AnimationsTab /> },
    // Slide Show holds rehearsing too: there is no Record tab.
    { id: 'slideShow', label: t('tab.slideShow'), view: true, ribbon: <SlideShowTab /> },
    { id: 'review', label: t('tab.review'), view: true, ribbon: <ReviewTab /> },
    { id: 'view', label: t('tab.view'), view: true, ribbon: <ViewTab canvas={zoomCanvas} /> },
    ...(kinds.some((kind) => SHAPE_KINDS.includes(kind)) || state?.editingText ? [{ id: 'shapeFormat', label: t('tab.shapeFormat'), ribbon: <ShapeFormatTab /> }] : []),
    ...(kinds.includes('picture') ? [{ id: 'pictureFormat', label: t('tab.pictureFormat'), ribbon: <PictureFormatTab /> }] : []),
    ...(kinds.includes('table')
      ? [
          { id: 'tableDesign', label: t('tab.tableDesign'), ribbon: <TableTab design /> },
          { id: 'tableLayout', label: t('tab.tableLayout'), ribbon: <TableTab /> },
        ]
      : []),
    ...(kinds.includes('chart') ? [{ id: 'chartDesign', label: t('tab.chartDesign'), ribbon: <ChartTab /> }] : []),
    ...(kinds.some((kind) => ['media', 'audio', 'video'].includes(kind)) ? [{ id: 'playback', label: t('tab.playback'), ribbon: contextual('playback') }] : []),
    ...((state?.target.kind ?? 'slides') !== 'slides' ? [{ id: 'slideMaster', label: t('tab.slideMaster'), ribbon: contextual('slideMaster') }] : []),
  ]
  const activeTab = tabs.some((item) => item.id === tab) ? tab : tabs.some((item) => item.id === ownTab.current) ? ownTab.current : 'home'

  return (
    <div className="slides-editor" data-dark={view.dark}>
    <KitEditorProvider editor={slides} tools={tools}>
      <EditorFrame
        tabs={tabs}
        tab={activeTab}
        onTab={chooseTab}
        canvas={zoomCanvas}
        zoom={doc ? zoom : null}
        onFit={() => canvas.current && fitSlide(canvas.current, state?.area)}
        zoomControl={ZOOM_CONTROL}
        autosave
        exportOptions={exportOptions}
        commentOptions={commentOptions}
        ownKeys={manifest.ui.keys}
        onKeyDown={keys.afterTool}
        status={
          <>
            <span data-testid="slides-status">{state ? t('slideOf', { slide: state.current + 1, slides: state.slides }) : ''}</span>
            {state && state.selected > 0 ? <span>{t('selected', { count: state.selected })}</span> : null}
            {slides.remoteSelections.filter((item) => item.label).map((item) => (
              <span key={item.principal} className="slides-peer-selection" style={{ borderColor: item.color }} data-testid="slides-peer-selection" data-peer={item.name}>
                {t('peerSelected', { name: item.name, count: slides.remoteSelections.filter((other) => other.principal === item.principal).length })}
              </span>
            ))}
          </>
        }
        statusEnd={
          <>
            {/* A reader presents from the status bar: a viewer's ribbon may be hidden (toolbar 'none'). */}
            {readOnly ? (
              <Button variant="ghost" onClick={() => view.present(currentSlide)} disabled={!doc} data-testid="slides-status-show">
                {t('tab.slideShow')}
              </Button>
            ) : null}
            <Button variant="ghost" aria-pressed={view.notesOpen} onClick={() => view.setNotesOpen((open) => !open)}>
              {t('notes')}
            </Button>
          </>
        }
        sidebar={view.mode !== 'sorter' ? ((state?.target.kind ?? 'slides') !== 'slides' ? <MasterPanel /> : <SlidesPanel canvasRegion={canvasRegion} />) : null}
        panels={<TaskPane />}
      >
        <div className="kui-row">
          <div className="slides-main" ref={canvasRegion}>
            {view.mode === 'sorter' ? <SlidesPanel /> : view.mode === 'notesPage' ? <NotesPage /> : <>
              <SlideCanvas canvas={canvas} viewMemory={viewMemory} onZoom={setZoom} onMenu={setMenu} overlays={engineTools.decorate} />
              {view.notesOpen ? <NotesPane /> : null}
            </>}
          </div>
        </div>
        {slides.linking ? <LinkDialog onClose={() => slides.setLinking(false)} /> : null}
        {view.gridDialog ? <GridDialog onClose={() => view.setGridDialog(false)} /> : null}
        {view.tableDialog ? <TableDialog onClose={() => view.setTableDialog(false)} /> : null}
        {menu ? <SlideContextMenu menu={menu} onClose={closeMenu} onFormat={formatObject} /> : null}
        {view.showing != null && doc ? <SlideShow doc={doc} from={view.showing.from} slides={state?.slides ?? 1} onEnd={showEnded} hint={t('endShow')} options={view.showing} /> : null}
      </EditorFrame>
    </KitEditorProvider>
    </div>
  )
}
