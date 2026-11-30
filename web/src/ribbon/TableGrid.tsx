/**
 * Insert › Table: a grid of cells to sweep over: the cells up to the one under the pointer light up, the heading says the
 * size, and a click inserts a table that size. Insert Table… asks for the rows and columns.
 */
import { TableIcon as Table } from '@kition/tessera/icons/react'
import { Button, Dialog, MenuItem, RibbonMenu, TextInput } from '@kition/sdk/editor'
import { useState } from 'react'
import { TableSizePicker } from '@kition/tessera/ui'
import { useSlides } from '../slides'
import { returnKeyboardLater } from '../focus'

/** The grid's size: 10 columns by 8 rows (the largest a sweep makes). */
const COLS = 10
const ROWS = 8
/** The largest table the dialog makes, each way (the engine's own bound is larger). */
const MOST = 75

/** Insert › Table: Tessera's `TableSizePicker` (arrow keys between cells, a focused cell lights the cells up to it as the pointer does), then Insert Table…. */
export function TableMenu({ primary }: { primary?: boolean }) {
  const { run, enabled, t, view } = useSlides()
  return (
    <RibbonMenu icon={Table} label={t('table')} size="large" disabled={!enabled('table.insert')} testId="slides-table" primary={primary}>
      <TableSizePicker
        rows={ROWS}
        columns={COLS}
        keys
        cellRole="menuitem"
        cellSize={18}
        cellMark="lit"
        testId="slides-table-grid"
        labelTestId="slides-table-size"
        labelClassName="slides-menu-heading"
        label={(rows, cols) => (rows ? t('tableGrid.size', { rows, cols }) : t('table'))}
        onPick={(rows, cols) => void run('table.insert', { rows, cols })}
      />
      <MenuItem icon={Table} label={t('tableGrid.insert')} onSelect={() => view.setTableDialog(true)} testId="slides-table-dialog-open" />
    </RibbonMenu>
  )
}

/** Insert Table…: how many rows and columns, then OK. */
export function TableDialog({ onClose }: { onClose: () => void }) {
  const { run, t } = useSlides()
  const [rows, setRows] = useState('2')
  const [cols, setCols] = useState('5')
  const count = (text: string) => {
    const value = Number(text)
    return Number.isInteger(value) && value >= 1 && value <= MOST ? value : null
  }
  const valid = count(rows) !== null && count(cols) !== null
  const close = () => {
    onClose()
    returnKeyboardLater()
  }
  const apply = () => {
    const [r, c] = [count(rows), count(cols)]
    if (r === null || c === null) return
    void run('table.insert', { rows: r, cols: c })
    close()
  }
  const field = (label: string, value: string, set: (text: string) => void, testId: string) => (
    <label className="slides-field-row">
      {label}
      <TextInput className="slides-number-field" type="number" min={1} max={MOST} step={1} value={value} onChange={(event) => set(event.target.value)} aria-label={label} aria-invalid={count(value) === null} data-testid={testId} />
    </label>
  )
  return (
    <Dialog
      title={t('tableDialog.title')}
      onClose={close}
      testId="slides-table-dialog"
      actions={
        <>
          <Button variant="ghost" onClick={close}>
            {t('cancel')}
          </Button>
          <Button variant="primary" disabled={!valid} onClick={apply} data-testid="slides-table-dialog-apply">
            {t('tableDialog.apply')}
          </Button>
        </>
      }
    >
      <form
        className="slides-link-form"
        onSubmit={(event) => {
          event.preventDefault()
          apply()
        }}
      >
        {field(t('tableDialog.cols'), cols, setCols, 'slides-table-dialog-cols')}
        {field(t('tableDialog.rows'), rows, setRows, 'slides-table-dialog-rows')}
      </form>
    </Dialog>
  )
}
