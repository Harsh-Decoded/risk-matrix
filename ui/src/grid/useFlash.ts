// The live changes of the figures on screen: the watched columns of every line are compared once per data, as far as
// the cells show them (a figure that reads the same has not changed), and a cell asks for its mark while it draws. A
// change of how the figures read is not compared: the lines are read again as they now show.
import { useCallback, useMemo } from 'react'
import { rowDecimals } from './core/columns'
import type { Node } from './core/modes'
import { shownFigure } from './core/numberFormat'
import { useChanges, type LiveEntry } from './useChanges'
import type { AnyCol, ShownLine, TableView } from './view/tableView'

export type Flash<T> = (n: Node<T>, c: AnyCol) => string | undefined

export function useFlash<T>({
  data,
  tables,
  view,
  watch,
  lines,
  keyOf,
}: {
  /** the rows as they came: each new array is compared once */
  data: readonly T[]
  tables: readonly TableView<T>[]
  /**
   * how the figures read and which rows the page lists: a new one (a format, the money unit, a filter or top N, the levels,
   * another layout, a page's own filter) takes the lines as they now read, so only new data shows as a change
   */
  view: unknown
  /** the columns whose changes show, by id */
  watch: readonly string[]
  /** the lines on screen */
  lines: () => Iterable<ShownLine<T>>
  /** a line's lasting key (none: its changes are not followed) */
  keyOf: (n: Node<T>) => string | undefined
}): Flash<T> {
  // each table's watched columns, looked up once (a tick compares every line)
  const colsOf = useMemo(() => tables.map((t) => watch.map((id) => t.all.find((x) => x.id === id && x.changes))), [tables, watch])
  const entries = useCallback(
    function* (): Generator<LiveEntry> {
      for (const { table, node } of lines()) {
        const k = keyOf(node)
        const t = tables[table]
        const cols = colsOf[table]
        if (k === undefined || !t || !cols) continue
        const shown = (c: AnyCol) => {
          const v = t.value(node, c)
          return typeof v === 'number' ? shownFigure(v, { unit: c.number.unit, decimals: node.row === undefined ? c.decimals : rowDecimals(c, node.row) }) : null
        }
        yield [k, cols.map((c) => (c ? shown(c) : null))]
      }
    },
    [lines, keyOf, tables, colsOf],
  )
  const changeOf = useChanges(data, view, watch, entries)
  return useCallback(
    (n, c) => {
      const k = c.changes ? keyOf(n) : undefined
      return k === undefined || !c.changes ? undefined : changeOf(k, c.id, c.changes)
    },
    [keyOf, changeOf],
  )
}
