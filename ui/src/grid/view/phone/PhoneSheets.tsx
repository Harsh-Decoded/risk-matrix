// Everything the grid asks or shows beside its lines on a phone, each a sheet from the bottom: the layouts, the filter,
// the columns, the rest of the tools, the look, one column (from its caption) and one line in full.
import { useCallback, type ReactNode } from 'react'
import type { LevelRow } from '@/grid/core/levels'
import type { RowAction } from '@/grid/types'
import type { Node } from '../../core/modes'
import { MODE_WORDS } from '../../core/sheet'
import type { GridModel } from '../../useGridModel'
import type { PhoneSheetsState } from '../../usePhoneSheets'
import type { Sheets } from '../../useSheets'
import type { ColumnActions } from '../columnActions'
import { lookWords, type LookFieldsProps } from '../LookFields'
import type { AnyCol } from '../tableView'
import { ColumnSheet } from './ColumnSheet'
import { ColumnsSheet } from './ColumnsSheet'
import { detailOf } from './detail'
import { DetailsSheet } from './DetailsSheet'
import { FilterSheet } from './FilterSheet'
import { LayoutsSheet } from './LayoutsSheet'
import { LookSheet } from './LookSheet'
import { ToolsSheet } from './ToolsSheet'

const NO_COLUMNS: readonly AnyCol[] = []

export function PhoneSheets<T>(p: {
  state: PhoneSheetsState
  model: GridModel<T>
  /** the lines' places by key */
  index: ReadonlyMap<string, number>
  /** the grid's tables in words ("Client table") */
  tables: readonly { index: number; label: string }[]
  sheets: Sheets
  actions: ColumnActions
  look: LookFieldsProps
  onSets: () => void
  onGroupBy: () => void
  /** how many formula columns the layout has */
  formulas: number
  onFormulas: () => void
  /** conditions in groups for a table's filter */
  onConditions: (table: number) => void
  rowMenu?: (n: Node<T>) => RowAction[]
  exporting: boolean
  onExport: (below: boolean) => void
  onExportUnder: (g: LevelRow<T>, below: boolean) => void
  extra?: ReactNode
}) {
  const { state, model, actions } = p
  const { tool, table, column, line, close } = state
  const { tables, levelCols, mode, L } = model
  const columnsOf = useCallback((t: number) => tables[t]?.all ?? NO_COLUMNS, [tables])
  const detail = line.key ? detailOf(model, model.items[p.index.get(line.key) ?? -1], p.rowMenu) : null
  /** Leaves the sheets for a window: opened once they have let go of the focus. */
  const leaveFor = (open: () => void) => () => {
    close()
    setTimeout(open)
  }
  const top = (tables[0]?.all ?? NO_COLUMNS).filter((c) => !c.locked)
  const named = p.tables[0]?.label ?? ''
  const at = tables[column.table]
  return (
    <>
      <LayoutsSheet open={tool === 'layouts'} onClose={close} sheets={p.sheets} onSets={leaveFor(p.onSets)} />
      <FilterSheet open={tool === 'filter'} onClose={close} tables={p.tables} columnsOf={columnsOf} filterFor={model.filterFor} onConditions={(t) => leaveFor(() => p.onConditions(t))()} />
      <ColumnsSheet open={tool === 'columns'} onClose={close} tables={p.tables} table={tables[table] ? table : 0} onTable={state.setTable} columnsOf={columnsOf} actions={actions} />
      <ToolsSheet
        open={tool === 'tools'}
        onClose={close}
        grouping={L ? `${levelCols.map((c) => c.header).join(' › ')}, as ${MODE_WORDS[mode]}` : 'No levels: one flat table'}
        onGroupBy={leaveFor(p.onGroupBy)}
        columns={`${top.filter((c) => c.visible).length} of ${top.length} shown${p.tables.length > 1 ? ` in the ${named}` : ''}`}
        onColumns={() => state.onColumns(0)}
        formulas={p.formulas ? `${p.formulas} formula column${p.formulas === 1 ? '' : 's'}` : 'None yet'}
        onFormulas={leaveFor(p.onFormulas)}
        look={lookWords(p.look)}
        onLook={() => state.setTool('look')}
        hasLevels={L > 0}
        exporting={p.exporting}
        onExport={p.onExport}
        extra={p.extra}
      />
      <LookSheet
        open={tool === 'look'}
        onClose={close}
        look={p.look}
        onReset={() => {
          p.sheets.reset()
          close()
        }}
      />
      <ColumnSheet
        open={column.open}
        onClose={close}
        table={at}
        what={p.tables.length > 1 ? (p.tables.find((t) => t.index === column.table)?.label ?? '') : ''}
        col={column.col}
        filterFor={model.filterFor}
        actions={actions}
        onColumns={() => state.onColumns(column.table)}
        opener={state.columnOpener}
      />
      <DetailsSheet open={line.open && detail !== null} onClose={close} detail={detail} onExport={(g, below) => p.onExportUnder(g as LevelRow<T>, below)} />
    </>
  )
}
