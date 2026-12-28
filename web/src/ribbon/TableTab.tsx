import { useEffect, useState } from 'react'
import { AlignVerticalJustifyCenterIcon as AlignVerticalJustifyCenter, BetweenHorizontalEndIcon as BetweenHorizontalEnd, BetweenHorizontalStartIcon as BetweenHorizontalStart, BetweenVerticalEndIcon as BetweenVerticalEnd, BetweenVerticalStartIcon as BetweenVerticalStart, Columns2Icon as Columns2, Grid2x2Icon as Grid2X2, MergeIcon as Merge, PaintBucketIcon as PaintBucket, PaintbrushIcon as Paintbrush, Rows3Icon as Rows3, SplitIcon as Split, TextCursorInputIcon as TextCursorInput, TrashIcon as Trash2, SquareDashedMousePointerIcon, SquareDashedIcon, AlignVerticalJustifyStartIcon, AlignVerticalJustifyEndIcon, RulerIcon as Ruler } from '@kition/tessera/icons/react'
import { Checkbox, Choice, CommandButton, MenuItem, RibbonButton, RibbonGroup, RibbonMenu, RibbonStack } from '@kition/base/editor'
import { useSlides } from '../slides'
import { ColorGrid, colorObject, RibbonNumber } from './common'

type Cell = [number, number]
type TableState = {
  id: number
  rows: number
  columns: number
  from: Cell
  to: Cell
  style: string
  styles: Array<[string, string]>
  rowHeight: number
  columnWidth: number
  canMerge: boolean
  canSplit: boolean
  verticalAlign: string
  options: Record<string, boolean>
}

const BORDER_EDGES = ['all', 'outside', 'inside', 'top', 'bottom', 'left', 'right', 'insideHorizontal', 'insideVertical', 'diagonalDown', 'diagonalUp'] as const
const PEN_WEIGHTS = [0.25, 0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6]

/** Native table controls use the engine's selection, including merged-cell ownership. */
export function TableTab({ design = false }: { design?: boolean }) {
  const { run, query, session, enabled, t } = useSlides()
  const [table, setTable] = useState<TableState | null>(null)
  // The pen the Borders menu draws with, as in a table's Draw Borders group.
  const [pen, setPen] = useState({ color: 'text1', width: 1 })
  useEffect(() => {
    let stale = false
    void query<TableState>('table.state').then((state) => { if (!stale) setTable(state ?? null) })
    return () => { stale = true }
  }, [query, session.change.revision, session.state])
  if (!table) return null
  const editable = enabled('table.cellFormat')
  const act = (command: string, params: Record<string, unknown> = {}) => void run(command, { id: table.id, ...params })
  const select = (from: Cell, to: Cell) => act('table.selectCells', { from, to })
  const button = (command: string, icon: typeof Rows3, label: string, disabled = false) => (
    <CommandButton key={command} command={command} icon={icon} label={t(label)} disabled={!editable || disabled} params={{ id: table.id }} />
  )
  if (design) return <>
    <RibbonGroup label={t('table.styles')} icon={PaintBucket}>
      <Choice label={t('table.style')} testId="slides-table-style" value={table.style} disabled={!editable} onChange={(style) => act('table.style', { style })}
        choices={table.styles.some(([id]) => id === table.style) ? table.styles : [[table.style, table.style], ...table.styles]} />
      <RibbonMenu icon={PaintBucket} label={t('table.shading')} disabled={!editable} testId="slides-table-shading">
        <ColorGrid testId="slides-table-colors" onPick={(color) => act('table.cellFill', { fill: { color } })} />
        <MenuItem label={t('table.noFill')} onSelect={() => act('table.cellFill', { fill: { none: true } })} />
      </RibbonMenu>
    </RibbonGroup>
    <RibbonGroup label={t('table.drawBorders')} icon={Paintbrush}><RibbonStack>
      <RibbonMenu icon={Paintbrush} label={t('table.penColor')} disabled={!editable} swatch={pen.color.startsWith('#') ? pen.color : undefined} testId="slides-table-pen-color">
        <ColorGrid testId="slides-table-pen-colors" onPick={(_, color) => setPen({ ...pen, color })} />
      </RibbonMenu>
      <Choice label={t('table.penWeight')} testId="slides-table-pen-weight" value={String(pen.width)} disabled={!editable} onChange={(width) => setPen({ ...pen, width: Number(width) })}
        choices={PEN_WEIGHTS.map((width) => [String(width), t('table.points', { value: width })] as const)} />
    </RibbonStack><RibbonStack>
      <RibbonMenu icon={Grid2X2} label={t('table.borders')} disabled={!editable} testId="slides-table-borders">
        {BORDER_EDGES.map((edges) => <MenuItem key={edges} label={t(`table.border.${edges}`)} onSelect={() => act('table.border', { edges, color: colorObject(pen.color), width: pen.width })} />)}
        <MenuItem label={t('table.border.none')} onSelect={() => act('table.border', { edges: 'all', none: true })} />
      </RibbonMenu>
    </RibbonStack></RibbonGroup>
    <RibbonGroup label={t('table.options')} icon={Grid2X2}>
      <div className="kui-command-grid">{Object.entries(table.options).map(([key, checked]) => (
        <Checkbox key={key} label={t(`table.${key}`)} checked={checked} disabled={!editable} testId={`slides-table-${key}`} onChange={(on) => act('table.options', { [key]: on })} />
      ))}</div>
    </RibbonGroup>
  </>
  return <>
    <RibbonGroup label={t('table.selection')} icon={SquareDashedMousePointerIcon}>
      <RibbonMenu icon={SquareDashedMousePointerIcon} label={t('table.select')} testId="slides-table-select">
        <MenuItem label={t('table.selectCell')} onSelect={() => select(table.from, table.from)} />
        <MenuItem label={t('table.selectRow')} onSelect={() => select([table.from[0], 0], [table.from[0], table.columns - 1])} />
        <MenuItem label={t('table.selectColumn')} onSelect={() => select([0, table.from[1]], [table.rows - 1, table.from[1]])} />
        <MenuItem label={t('table.selectAll')} onSelect={() => select([0, 0], [table.rows - 1, table.columns - 1])} />
      </RibbonMenu>
      <CommandButton command="text.edit" icon={TextCursorInput} label={t('table.editCell')} params={{ id: table.id, cell: table.from }} />
      <span data-testid="slides-table-selection">{t('table.cellPosition', { row: table.from[0] + 1, col: table.from[1] + 1 })}</span>
    </RibbonGroup>
    <RibbonGroup label={t('table.rowsColumns')} icon={Rows3}><RibbonStack>
      {button('table.insertRowAbove', BetweenHorizontalStart, 'table.insertAbove')}
      {button('table.insertRowBelow', BetweenHorizontalEnd, 'table.insertBelow')}
    </RibbonStack><RibbonStack>
      {button('table.insertColumnLeft', BetweenVerticalStart, 'table.insertLeft')}
      {button('table.insertColumnRight', BetweenVerticalEnd, 'table.insertRight')}
    </RibbonStack><RibbonStack>
      {button('table.deleteRow', Trash2, 'table.deleteRow', table.rows <= 1)}
      {button('table.deleteColumn', Trash2, 'table.deleteColumn', table.columns <= 1)}
    </RibbonStack></RibbonGroup>
    <RibbonGroup label={t('table.mergeGroup')} icon={Merge}><RibbonStack>
      {button('table.merge', Merge, 'table.merge', !table.canMerge)}
      {button('table.split', Split, 'table.split', !table.canSplit)}
    </RibbonStack></RibbonGroup>
    <RibbonGroup label={t('table.size')} icon={Ruler}><RibbonStack>
      {(['rowHeight', 'columnWidth'] as const).map((field) => (
        <RibbonNumber key={field} label={t(`table.${field}`)} value={Math.round(table[field] * 100) / 100} min={4} max={4000} step={1} precision={2} width={140} disabled={!editable} testId={`slides-table-${field}`}
          onCommit={(value) => { if (value !== table[field]) act(`table.${field}`, { [field === 'rowHeight' ? 'height' : 'width']: value }) }} />
      ))}
    </RibbonStack><RibbonStack>
      {button('table.distributeRows', Rows3, 'table.distributeRows')}
      {button('table.distributeColumns', Columns2, 'table.distributeColumns')}
    </RibbonStack></RibbonGroup>
    <RibbonGroup label={t('table.alignment')} icon={AlignVerticalJustifyCenter}><RibbonStack>
      {(['top', 'center', 'bottom'] as const).map((anchor) => <RibbonButton key={anchor} icon={{ top: AlignVerticalJustifyStartIcon, center: AlignVerticalJustifyCenter, bottom: AlignVerticalJustifyEndIcon }[anchor]} label={t(`table.align.${anchor}`)} disabled={!editable} pressed={table.verticalAlign === anchor} onClick={() => act('table.cellFormat', { verticalAlign: anchor })} data-testid={`slides-table-align-${anchor}`} />)}
    </RibbonStack><RibbonStack>
      <RibbonMenu icon={SquareDashedIcon} label={t('table.margins')} disabled={!editable}>
        <MenuItem label={t('table.normalMargins')} onSelect={() => act('table.cellFormat', { insets: { left: 7.2, right: 7.2, top: 3.6, bottom: 3.6 } })} />
        <MenuItem label={t('table.noMargins')} onSelect={() => act('table.cellFormat', { insets: { left: 0, right: 0, top: 0, bottom: 0 } })} />
      </RibbonMenu>
    </RibbonStack></RibbonGroup>
  </>
}
