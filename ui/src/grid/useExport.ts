// The Excel export of a table: the grid's own, or the one under a group, alone (its own columns and lines) or with every
// level below it (group lines and rows in the rows' columns). The server writes the file.
import { useCallback, useState } from 'react'
import { exportGrid, type ExportRequest } from '@/grid/layoutApi'
import type { LevelRow } from '@/grid/core/levels'
import { useLatest } from '@/hooks/use-latest'
import { toast } from '@/lib/toast'
import { gridExport, tableExport } from './core/exportFile'
import type { GridModel } from './useGridModel'

export function useExport<T>(model: GridModel<T>, gridId: string) {
  const [exporting, setExporting] = useState(false)
  // the lines are read when an export is asked for, so the toolbar and the lines keep their handlers across live ticks
  const latest = useLatest({ model, gridId })
  const send = useCallback(async (make: () => ExportRequest) => {
    setExporting(true)
    try {
      await exportGrid(make())
    } catch (e) {
      toast.push({ tone: 'bad', title: 'Export did not work', body: e instanceof Error ? e.message : String(e) })
    } finally {
      setExporting(false)
    }
  }, [])
  /** The table under the group `under` (none: the grid's own). */
  const run = useCallback(
    (under: LevelRow<T> | undefined, below: boolean) =>
      void send(() => {
        const { model: m, gridId } = latest.current
        const depth = under?.path.length ?? 0
        const name = under ? m.titleOf(depth, under) : gridId
        const table = m.tables[depth]
        if (below || !table) return gridExport({ name, format: 'xlsx', cols: m.rowsAll, rows: m.leaves, rowsOf: m.rowsOf, nest: m.nest, levels: m.levelCols, under, below })
        const lines = under ? m.nodesUnder(under, depth) : m.nest ? m.nest.top().map((level, i) => ({ level, i })) : m.leaves.map((row, i) => ({ row, i }))
        return tableExport({ name, format: 'xlsx', cols: table.all, lines, value: (n, c) => table.value(n, c) })
      }),
    [latest, send],
  )
  const exportTop = useCallback((below: boolean) => run(undefined, below), [run])
  return { exporting, exportTop, exportUnder: run }
}
