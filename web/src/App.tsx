import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import {
  Button,
  HAND_TOOL,
  KitEditorProvider,
  EditorFrame,
  createKitStrings,
  useEngineTools,
  type FrameTab,
  type HostConnection,
  type KitCanvasHandle,
  type RasterView,
} from '@kition/sdk/editor'
import { SlidesProvider, type Slides } from './slides'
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
import { MoreCommands as PlainMoreCommands } from './ribbon/MoreCommands'
import { RIBBON_MENUS } from './ribbon/menus'
import { FileTab } from './ribbon/FileTab'
import { ExportDialog } from './ExportDialog'
import { useEngineBackdrop } from './backdrop'
import { focusEditor, returnKeyboardLater, takeKeyboardOnOpen, useKeyboardFallback } from './focus'
import { slideKeys, usePopupEscape } from './editorKeys'
import { drawSlideHandle } from './handles'
import { LinkDialog } from './LinkDialog'
import { GridDialog } from './GridDialog'
import { TableDialog } from './ribbon/TableGrid'
import { useEngineSnapping } from './gridSettings'
import { ZoomBox } from './ZoomBox'
import { steppedCanvas } from './zoom'
import { useSystemClipboard } from './clipboard'
import { SlideContextMenu, type OpenMenu } from './ContextMenu'
import type { ContextTarget } from './contextMenus'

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
const MoreCommands = memo(PlainMoreCommands)

const HOST_TOOLS = { hand: HAND_TOOL }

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

function Editor({ slides }: { slides: Slides }) {
  // Slide's comment.list lists raw comments on one slide. The shared frame expects
  // KitCommon threads, which Slide displays through its own comment.threads pane.
  const frameCommands = useMemo(() => {
    const commands = new Map(slides.byId)
    commands.delete('comment.list')
    return commands
  }, [slides.byId])
  const { session, t, view } = slides
  const { doc, change, state } = session
  const canvas = useRef<KitCanvasHandle>(null)
  const canvasRegion = useRef<HTMLDivElement>(null)
  const viewMemory = useRef<RasterView | null>(null)
  useSlideWheel(canvasRegion, canvas, viewMemory, slides)
  useEngineBackdrop(doc, canvas)
  // Grid and guides: the person's settings steer the engine's snapping and arrow keys.
  useEngineSnapping(doc, view.grid)
  // The system clipboard: its key listener goes before the keyboard's safety net.
  useSystemClipboard({ run: slides.plainRun, query: slides.query, inOrder: session.inOrder, doc, readOnly: slides.host.readOnly === true, editingText: state?.editingText === true, textSelected: state?.textSelected === true, area: state?.area ?? null, canvas, t })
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
  const wanted = slides.host.readOnly === true ? null : contextTab(state?.selectedKinds ?? [], state?.editingText === true)
  const lastWanted = useRef<string | null>(null)
  useEffect(() => {
    if (wanted === lastWanted.current) return
    lastWanted.current = wanted
    setTab(wanted ?? ownTab.current)
  }, [wanted])
  const [exporting, setExporting] = useState(false)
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
  const tools = {
    ...engineTools,
    decorate: null,
    keyDown: (event: Parameters<typeof engineTools.keyDown>[0]) => {
      if (keys.beforeTool(event, engineTools.keyDown)) return true
      if (engineTools.keyDown(event)) return true
      if (!plainEscape(event) || engineTools.active === 'select') return false
      engineTools.select('select')
      return true
    },
  }

  /** A tab's own groups, then the engine's commands under its menus that no group shows. */
  const more = (id: string, content: ReactNode = null) => (
    <>
      {content}
      <MoreCommands menus={RIBBON_MENUS[id] ?? []} />
    </>
  )
  const contextual = (id: string) => more(id, <ContextTab menu={RIBBON_MENUS[id][0]} extra={RIBBON_MENUS[id].slice(1)} />)
  const kinds = state?.selectedKinds ?? []
  const tabs: FrameTab[] = [
    // File: Export (the host keeps Save, Open, and Close).
    { id: 'file', label: t('tab.file'), view: true, ribbon: <FileTab onExport={() => setExporting(true)} /> },
    { id: 'home', label: t('tab.home'), ribbon: more('home', <HomeTab />) },
    { id: 'insert', label: t('tab.insert'), ribbon: more('insert', <InsertTab />) },
    { id: 'draw', label: t('tab.draw'), ribbon: more('draw', <DrawTab />) },
    { id: 'design', label: t('tab.design'), ribbon: more('design', <DesignTab />) },
    { id: 'transitions', label: t('tab.transitions'), ribbon: more('transitions', <TransitionsTab />) },
    { id: 'animations', label: t('tab.animations'), ribbon: more('animations', <AnimationsTab />) },
    { id: 'slideShow', label: t('tab.slideShow'), view: true, ribbon: more('slideShow', <SlideShowTab />) },
    { id: 'record', label: t('tab.record'), ribbon: more('record', <SlideShowTab record />) },
    { id: 'review', label: t('tab.review'), view: true, ribbon: more('review', <ReviewTab />) },
    { id: 'view', label: t('tab.view'), view: true, ribbon: more('view', <ViewTab canvas={zoomCanvas} />) },
    ...(kinds.some((kind) => SHAPE_KINDS.includes(kind)) || state?.editingText ? [{ id: 'shapeFormat', label: t('tab.shapeFormat'), ribbon: <ShapeFormatTab /> }] : []),
    ...(kinds.includes('picture') ? [{ id: 'pictureFormat', label: t('tab.pictureFormat'), ribbon: <PictureFormatTab /> }] : []),
    ...(kinds.includes('table')
      ? [
          { id: 'tableDesign', label: t('tab.tableDesign'), ribbon: more('tableDesign', <TableTab design />) },
          { id: 'tableLayout', label: t('tab.tableLayout'), ribbon: more('tableLayout', <TableTab />) },
        ]
      : []),
    ...(kinds.includes('chart') ? [{ id: 'chartDesign', label: t('tab.chartDesign'), ribbon: more('chartDesign', <ChartTab />) }] : []),
    ...(kinds.some((kind) => ['media', 'audio', 'video'].includes(kind)) ? [{ id: 'playback', label: t('tab.playback'), ribbon: contextual('playback') }] : []),
    ...((state?.target.kind ?? 'slides') !== 'slides' ? [{ id: 'slideMaster', label: t('tab.slideMaster'), ribbon: contextual('slideMaster') }] : []),
  ]
  const activeTab = tabs.some((item) => item.id === tab) ? tab : tabs.some((item) => item.id === ownTab.current) ? ownTab.current : 'home'

  return (
    <div className="slides-editor" data-dark={view.dark}>
    <KitEditorProvider editor={{ ...slides, byId: frameCommands }} tools={tools}>
      <EditorFrame
        tabs={tabs}
        tab={activeTab}
        onTab={chooseTab}
        canvas={zoomCanvas}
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
            <Button variant="ghost" aria-pressed={view.notesOpen} onClick={() => view.setNotesOpen((open) => !open)}>
              {t('notes')}
            </Button>
            {doc ? <ZoomBox canvas={zoomCanvas} zoom={zoom} /> : null}
          </>
        }
        sidebar={view.mode !== 'sorter' ? ((state?.target.kind ?? 'slides') !== 'slides' ? <MasterPanel /> : <SlidesPanel />) : null}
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
        {exporting ? <ExportDialog onClose={() => setExporting(false)} /> : null}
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
