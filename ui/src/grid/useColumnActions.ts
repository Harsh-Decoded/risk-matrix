// What a column's header does to its own table's layout: sort, place, width, show or hide, totals, and whether the
// column is a level. Nothing here touches another table, so hiding a column in the stocks' table leaves the clients' as
// it is. A phone and a wide screen share the layout: whichever screen moves a column moves that one column.
import { useMemo } from 'react'
import { clampWidth } from './core/columns'
import { toast } from '@/lib/toast'
import { ROWS_TABLE, moveColumn, setColumn, setSort, setWidths, type SheetBody } from './core/sheet'
import type { NamedTab } from './core/tabsPref'
import type { ColumnActions } from './view/columnActions'
import type { TableView } from './view/tableView'

/** how long a hidden column's Undo stays (the design record's 9 s for an Undo message) */
const UNDO_MS = 9000

/** A width while its edge is dragged (drawn at once, stored when let go). */
export type DragWidth = { table: string; col: string; w: number }

export function useColumnActions<T>({
  tables,
  setBody,
  widthsOf,
  canGroup,
  levels,
  onDrag,
  lit,
  open,
  columns,
  formulas,
  format,
  onLevels,
}: {
  tables: readonly TableView<T>[]
  /** a change to the open layout, or to the tab named; gives the tab it went to (undefined: the tab named is gone) */
  setBody: (f: (b: SheetBody) => SheetBody, tab?: NamedTab) => NamedTab | undefined
  /** the fitted widths of a table's columns: those named, else every one shown */
  widthsOf: (table: number, only?: readonly string[]) => ReadonlyMap<string, number>
  /** the columns of the rows that may be levels, and the ones that are */
  canGroup: ReadonlySet<string>
  levels: readonly string[]
  onDrag: (w: DragWidth | null) => void
  onLevels: (ids: string[]) => void
} & Pick<ColumnActions, 'lit' | 'open' | 'columns' | 'formulas' | 'format'>): ColumnActions {
  return useMemo(() => {
    const key = (t: number) => tables[t]?.key ?? ROWS_TABLE
    return {
      sort: (t, col, desc) => setBody((b) => setSort(b, key(t), col, desc)),
      pin: (t, col, pinned) => setBody((b) => setColumn(b, key(t), col, { pinned })),
      hide: (t, col) => {
        const caption = tables[t]?.all.find((c) => c.id === col)?.caption ?? col
        const table = key(t)
        // the Undo goes into the layout and table the column was hidden in, whichever tab is open when it is pressed
        const tab = setBody((b) => setColumn(b, table, col, { visible: false }))
        const undo = () => setBody((b) => setColumn(b, table, col, { visible: true }), tab)
        toast.push({ tone: 'info', title: `Hidden in this table: ${caption}`, secondary: { label: 'Undo', onClick: () => void undo() } }, UNDO_MS)
      },
      show: (t, col) => setBody((b) => setColumn(b, key(t), col, { visible: true })),
      resize: (t, col, width, done) => {
        if (!done) return onDrag({ table: key(t), col, w: width })
        onDrag(null)
        setBody((b) => setColumn(b, key(t), col, { width: clampWidth(width) }))
      },
      fit: (t, col) => {
        const widths = widthsOf(t, [col])
        setBody((b) => setWidths(b, key(t), widths))
      },
      fitAll: (t) => {
        const widths = widthsOf(t)
        setBody((b) => setWidths(b, key(t), widths))
      },
      move: (t, col, before) => {
        const table = tables[t]
        if (!table) return
        // the table's own order (a phone shows it with what the levels above say left out): only `col` changes its place
        setBody((b) => moveColumn(b, key(t), table.all.filter((c) => !c.locked).map((c) => c.id), col, before))
      },
      lit,
      open,
      columns,
      formulas,
      format,
      summary: (t, col, summary) => setBody((b) => setColumn(b, key(t), col, { summary })),
      // a column of the rows' table that may group is a level to add or remove
      level: (t, col) => (tables[t]?.key === ROWS_TABLE && canGroup.has(col) ? (levels.includes(col) ? 'remove' : 'add') : null),
      toggleLevel: (col) => onLevels(levels.includes(col) ? levels.filter((x) => x !== col) : [...levels, col]),
    }
  }, [tables, setBody, widthsOf, canGroup, levels, onDrag, lit, open, columns, formulas, format, onLevels])
}
