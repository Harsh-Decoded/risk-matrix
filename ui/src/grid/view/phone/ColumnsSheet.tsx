// The columns of any of the grid's tables on a phone: one list, the shown ones first in the layout's order (the one a wide
// screen shows), every other one after them. A tick shows or hides a column, the arrows move a shown one, at once, on
// both screens. Only the lines in view are drawn (a table may have hundreds of columns), and the search finds any of them.
import { useState } from 'react'
import { ArrowDownIcon, ArrowUpIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { FieldGroup } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Note } from '@/components/app/text'
import { uniformOffsets } from '../../core/offsets'
import type { ColumnActions } from '../columnActions'
import { Screen, useScreen } from '../Screen'
import type { AnyCol } from '../tableView'
import { SHEET_LINE, SHEET_LINE_BUTTON, SHEET_LIST, SHEET_NOTE } from './look'
import { PhoneSheet } from './PhoneSheet'
import { TablePick } from './TablePick'

const LINE = 40

type Props = {
  tables: readonly { index: number; label: string }[]
  /** the table whose columns it lists */
  table: number
  onTable: (table: number) => void
  /** every column of a table, in its order */
  columnsOf: (table: number) => readonly AnyCol[]
  actions: ColumnActions
}

export function ColumnsSheet({ open, onClose, tables, table, onTable, columnsOf, actions }: Props & { open: boolean; onClose: () => void }) {
  return (
    <PhoneSheet open={open} onClose={onClose} title="Columns" about="In the order of the table, the same on a wide screen. Pinned columns stay at the left.">
      <FieldGroup>
        <TablePick tables={tables} value={table} onChange={onTable} />
        <ColumnList
          key={table}
          columns={columnsOf(table).filter((c) => !c.locked)}
          onShow={(col, show) => (show ? actions.show(table, col) : actions.hide(table, col))}
          onMove={(col, before) => actions.move(table, col, before)}
        />
      </FieldGroup>
    </PhoneSheet>
  )
}

function ColumnList({
  columns,
  onShow,
  onMove,
}: {
  columns: readonly AnyCol[]
  onShow: (col: string, show: boolean) => void
  /** the column `col` goes just before `before` */
  onMove: (col: string, before: string) => void
}) {
  const [search, setSearch] = useState('')
  const shown = columns.filter((c) => c.visible)
  const words = search.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const list = [...shown, ...columns.filter((c) => !c.visible)].filter((c) => words.every((w) => c.caption.toLowerCase().includes(w)))
  const offsets = uniformOffsets(list.length, LINE)
  const { ref, view, onScroll, room, first, last } = useScreen({ offsets, line: LINE })
  const lines = []
  for (let i = first; i <= last; i++) {
    const c = list[i]
    if (!c) continue
    const at = shown.indexOf(c)
    // a pinned column leads whatever its place, so a column moves among its like only
    const before = at > 0 && shown[at - 1]?.pinned === c.pinned ? shown[at - 1] : undefined
    const after = at >= 0 && shown[at + 1]?.pinned === c.pinned ? shown[at + 1] : undefined
    lines.push(
      <div key={c.id} className={SHEET_LINE} style={{ top: offsets.start(i), height: LINE }}>
        <button type="button" role="checkbox" aria-checked={c.visible} className={SHEET_LINE_BUTTON} onClick={() => onShow(c.id, !c.visible)}>
          <Checkbox checked={c.visible} tabIndex={-1} aria-hidden />
          <span className="min-w-0 truncate">{c.caption}</span>
        </button>
        {at >= 0 && (
          <>
            <Button variant="ghost" size="icon-lg" disabled={!before} aria-label={`Move ${c.caption} up`} onClick={() => before && onMove(c.id, before.id)}>
              <ArrowUpIcon />
            </Button>
            <Button variant="ghost" size="icon-lg" disabled={!after} aria-label={`Move ${c.caption} down`} onClick={() => after && onMove(after.id, c.id)}>
              <ArrowDownIcon />
            </Button>
          </>
        )}
      </div>,
    )
  }
  return (
    <div className="flex flex-col gap-2">
      <Input type="search" value={search} placeholder={`Search ${columns.length} columns`} aria-label="Search columns" autoComplete="off" onChange={(e) => setSearch(e.target.value)} />
      <div ref={ref} className={SHEET_LIST} onScroll={onScroll}>
        {list.length === 0 ? (
          <Note className={SHEET_NOTE}>No column matches</Note>
        ) : (
          <div className="relative" style={{ height: offsets.total }}>
            <Screen offsets={offsets} room={room} shift={view.top}>
              {lines}
            </Screen>
          </div>
        )}
      </div>
    </div>
  )
}
