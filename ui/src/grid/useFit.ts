// The widths a table's columns need, measured over everything they show: the caption, the totals (the grid's own, and
// those of every sub-table of its kind, open or not), every line of the table, and the cells in view as drawn.
import { useCallback } from 'react'
import { clampWidth } from './core/columns'
import type { Value } from '@/grid/core/expr'
import { useLatest } from '@/hooks/use-latest'
import { headText } from './core/columns'
import { fitWidth, type TextFit } from './core/fitWidth'
import type { Node } from './core/modes'
import { ROWS_TABLE } from './core/sheet'
import { totalsText } from './core/totals'
import { totalLabel } from './core/words'
import type { GridModel } from './useGridModel'
import { drawnWidth } from './view/measureText'

/** px the triangle of a line that opens takes before the line's name, with its gap */
const TRIANGLE_ROOM = 18

export function useFit<T>(gid: string, model: GridModel<T>, measure: TextFit) {
  // read when a fit is asked for, so the headers' handlers stay the same across live ticks
  const latest = useLatest({ model, measure })
  /** The fitted widths of table `t`'s columns: those named, else every one shown. */
  return useCallback(
    (t: number, only?: readonly string[]): Map<string, number> => {
      const { model, measure } = latest.current
      const { nest, tables, leaves, totals, headTable, footUnder, nodesUnder } = model
      const out = new Map<string, number>()
      const table = tables[t]
      if (!table) return out
      // every group of a depth (1 = the top level's), then every line the table can show: a level's groups, or the rows
      const groupsAt = (depth: number) => (nest ? (depth === 1 ? nest.top() : nest.top().flatMap((g) => nest.under(g, depth))) : [])
      const lines: Node<T>[] = table.key === ROWS_TABLE ? leaves.map((row, i) => ({ row, i })) : groupsAt(t + 1).map((level, i) => ({ level, i }))
      // its totals lines: the grid's footer, and the totals under each group a table like it opens under
      const feet: { label: string; values: Record<string, Value> }[] = t === headTable ? [...totals] : []
      if (t >= 1) for (const g of groupsAt(t)) feet.push({ label: totalLabel(nodesUnder(g, t).length), values: footUnder(g, table) })
      const grid = document.querySelector(`[data-grid="${CSS.escape(gid)}"]`)
      const first = table.cols[0]?.id

      for (const c of table.all) {
        if (only ? !only.includes(c.id) : !c.visible || c.locked) continue
        const lead = c.id === first
        const textOf = (n: Node<T>) => ({ text: table.text(n, c, table.value(n, c)), before: lead && n.level ? TRIANGLE_ROOM : 0 })
        // a total reads as the column's figures do, at the column's own decimals
        const asFigure = (v: number | string) => table.text({ i: 0 }, c, v)
        // a host's cell is as wide as the columns joined into it too: what is drawn is theirs as well
        const joined = table.cols.find((x) => x.id === c.id)?.joined?.reduce((w, j) => w + j.width, 0) ?? 0
        const w = fitWidth(
          {
            caption: headText(c),
            figure: c.figure,
            lines: lines.map(textOf),
            totals: feet.map((f) => (lead ? { text: f.label, label: true } : totalsText(c.summary, f.values[c.id] ?? null, asFigure))),
            drawn: drawnWidth(grid, t, c.id) - joined,
            changing: !!c.changes,
          },
          measure,
        )
        out.set(c.id, clampWidth(w))
      }
      return out
    },
    [gid, latest],
  )
}
