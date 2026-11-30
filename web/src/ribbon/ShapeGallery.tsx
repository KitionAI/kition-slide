/**
 * The shape gallery: every preset shape
 * as an icon the engine draws from the preset's own geometry, in nine groups, named by its
 * tooltip. Choosing one picks it as the drawing tool: a drag on the slide draws it as large as the
 * drag, a click makes it 72 × 72 pt, and the tool goes back to Select with the new shape selected.
 * A right-click on a shape offers Lock Drawing Mode: the tool stays for shape after shape until
 * Escape. The Icons menu is the same gallery for a few shapes.
 */
import { PenToolIcon as PenTool, PencilIcon as Pencil, LockIcon as Lock, ShapesIcon as Shapes, SplineIcon as Spline, FaceSlightlySmilingIcon as Smile, type IconComponent } from '@kition/tessera/icons/react'
import { MenuItem, RibbonMenu } from '@kition/sdk/editor'
import { Gallery } from '@kition/tessera/ui'
import { useEffect, useState, type KeyboardEvent, type MouseEvent } from 'react'
import { useSlides } from '../slides'
import { useTools } from '../tools'

/** One sub-path of an icon: an SVG path in a square of `ICON_PT`, filled or not, stroked or not. */
type IconPath = { d: string; fill: boolean; stroke: boolean }
/** A preset's icon: its paths and the square that holds them all (`[x, y, side, side]`). */
type Icon = { view: [number, number, number, number]; paths: IconPath[] }
type Icons = Record<string, Icon>
type Preset = { name: string; label: string; category: string }

/** The icons' side, in the engine's points (drawn at that many CSS pixels). */
const ICON_PT = 20

/** The freeform tools, after the presets in Lines (Lucide icons: they have no preset geometry). */
const FREEFORM: Array<{ name: string; icon: IconComponent }> = [
  { name: 'curve', icon: Spline },
  { name: 'freeform', icon: PenTool },
  { name: 'scribble', icon: Pencil },
]

/** nine groups, in order, by the engine's category name. */
const GROUPS: Array<[category: string, key: string]> = [
  ['Lines', 'lines'],
  ['Rectangles', 'rectangles'],
  ['Basic Shapes', 'basicShapes'],
  ['Block Arrows', 'blockArrows'],
  ['Equation Shapes', 'equationShapes'],
  ['Flowchart', 'flowchart'],
  ['Stars and Banners', 'starsAndBanners'],
  ['Callouts', 'callouts'],
  ['Action Buttons', 'actionButtons'],
]

/** The Icons menu's shapes. */
const ICON_SHAPES = ['star5', 'heart', 'lightningBolt', 'sun', 'moon', 'cloud', 'smileyFace', 'chevron', 'rightArrow', 'flowChartDecision', 'flowChartMagneticDisk', 'flowChartDocument']

/** The icons of each open document, drawn once by its engine. */
const drawn = new WeakMap<object, Promise<Icons>>()

function usePresetIcons(): Icons {
  const { session } = useSlides()
  const doc = session.doc
  const [icons, setIcons] = useState<Icons>({})
  useEffect(() => {
    if (!doc) return undefined
    let stale = false
    let pending = drawn.get(doc)
    if (!pending) {
      pending = doc.invoke<string>('presetIcons', ICON_PT).then((json) => JSON.parse(json) as Icons).catch(() => ({}))
      drawn.set(doc, pending)
    }
    void pending.then((found) => {
      if (!stale) setIcons(found)
    })
    return () => {
      stale = true
    }
  }, [doc])
  return icons
}

/** The engine's presets (names, labels, groups), read once the document is open (the ribbon is drawn before). */
function usePresets() {
  const { query, session } = useSlides()
  const doc = session.doc
  const [presets, setPresets] = useState<Preset[]>([])
  useEffect(() => {
    if (!doc) return undefined
    let stale = false
    void query<Preset[]>('shape.presets').then((list) => {
      if (!stale && list?.length) setPresets(list)
    })
    return () => {
      stale = true
    }
  }, [query, doc])
  return presets
}

/** A preset's icon as the engine drew it, in the text's color (closed shapes lightly filled). */
function PresetIcon({ icon }: { icon: Icon | undefined }) {
  const [x, y, side] = icon?.view ?? [0, 0, ICON_PT]
  const pad = side * 0.06
  return (
    <svg width={ICON_PT} height={ICON_PT} viewBox={`${x - pad} ${y - pad} ${side + 2 * pad} ${side + 2 * pad}`} aria-hidden="true" focusable="false">
      {(icon?.paths ?? []).map((path, index) => (
        <path key={index} d={path.d} fill={path.fill ? 'currentColor' : 'none'} fillOpacity={path.fill ? 0.16 : undefined} stroke={path.stroke ? 'currentColor' : 'none'} strokeWidth={1.1} vectorEffect="non-scaling-stroke" strokeLinejoin="round" strokeLinecap="round" />
      ))}
    </svg>
  )
}

/** Picks gallery shape `name` as the tool, locked for drawing one after another or not. */
function useChoose() {
  const tools = useTools()
  const { session } = useSlides()
  return (name: string, lock: boolean) => {
    tools.select(name)
    // The binding chooses the tool too, so the lock holds whichever of the two the engine has first.
    void session.doc?.invoke('setToolLock', name, lock).catch(() => undefined)
  }
}

/** The shape galleries' columns. */
const COLUMNS = 10

/**
 * The cells of `names` (a Tessera `Gallery` per group, the groups one grid for the arrow keys
 * through `group`: Up and Down past a group's first or last row go on into the group above or
 * below at the same column, Right at a group's end and Left at its start into the next or previous
 * group), and the Lock Drawing Mode menu a right-click on one opens.
 */
function GalleryGroups({ groups, prefix, label }: { groups: Array<{ key: string | null; names: string[] }>; prefix: string; label: string }) {
  const { t } = useSlides()
  const tools = useTools()
  const icons = usePresetIcons()
  const choose = useChoose()
  const [locking, setLocking] = useState<{ name: string; x: number; y: number } | null>(null)
  const freeform = new Map(FREEFORM.map((tool) => [tool.name, tool.icon]))
  const offerLock = (name: string, event: MouseEvent | KeyboardEvent) => {
    // Not the editor's own context menu around it.
    event.stopPropagation()
    const cell = event.currentTarget as HTMLElement
    const gallery = cell.closest('.slides-shapes-gallery')?.getBoundingClientRect()
    const box = cell.getBoundingClientRect()
    const point = 'clientX' in event && (event.clientX || event.clientY) ? { x: event.clientX, y: event.clientY } : { x: box.left + box.width / 2, y: box.bottom }
    setLocking({ name, x: point.x - (gallery?.left ?? 0), y: point.y - (gallery?.top ?? 0) })
  }
  return (
    <div
      className="slides-shapes-gallery"
      data-testid={`${prefix}-gallery`}
      onPointerDown={(event) => event.button === 0 && !(event.target as HTMLElement).closest('.slides-shapes-gallery-lock') && setLocking(null)}
    >
      {groups.map(({ key, names }) => (
        <div key={key ?? 'all'}>
          {key ? <div className="slides-menu-heading">{t(`shapeGroup.${key}`)}</div> : null}
          <Gallery
            label={key ? t(`shapeGroup.${key}`) : label}
            cellRole="menuitem"
            group={prefix}
            columns={COLUMNS}
            cellSize={26}
            selected={tools.active}
            className="slides-shapes-gallery-grid"
            testId={key ? `${prefix}-group-${key}` : undefined}
            items={names.map((name) => {
              const Icon = freeform.get(name)
              return {
                key: name,
                label: t(`shape.${name}`),
                preview: Icon ? <Icon size={ICON_PT - 2} strokeWidth={1.5} aria-hidden="true" /> : <PresetIcon icon={icons[name]} />,
                testId: `${prefix}-${name}`,
              }
            })}
            onPick={(name) => choose(name, false)}
            onContextMenu={offerLock}
          />
        </div>
      ))}
      {locking ? (
        <div className="slides-shapes-gallery-lock" style={{ left: locking.x, top: locking.y }} data-testid={`${prefix}-lock-menu`}>
          <MenuItem icon={Lock} label={t('shapes.lock')} onSelect={() => choose(locking.name, true)} testId={`${prefix}-lock`} />
        </div>
      ) : null}
    </div>
  )
}

/** Insert › Shapes (also on Home and Shape Format): every shape the engine draws, in nine groups. */
export function ShapesMenu({ label, size = 'large', primary }: { label: string; size?: 'large' | 'small'; primary?: boolean }) {
  const presets = usePresets()
  const groups = GROUPS.map(([category, key]) => ({
    key,
    names: [...presets.filter((preset) => preset.category === category).map((preset) => preset.name), ...(key === 'lines' ? FREEFORM.map((tool) => tool.name) : [])],
  })).filter((group) => group.names.length > 0)
  return (
    <RibbonMenu icon={Shapes} label={label} size={size} testId="slides-shapes" primary={primary}>
      <GalleryGroups groups={groups} prefix="slides-shape" label={label} />
    </RibbonMenu>
  )
}

/** Insert › Icons: a few shapes, drawn and chosen as in the shape gallery. */
export function IconsMenu({ label }: { label: string }) {
  return (
    <RibbonMenu icon={Smile} label={label} size="large" testId="slides-icons">
      <GalleryGroups groups={[{ key: null, names: ICON_SHAPES }]} prefix="slides-icon" label={label} />
    </RibbonMenu>
  )
}
