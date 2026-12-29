// The Excel / CSV export of a grid, built here and written as a file by the server (POST /api/export). A table (the grid's own, or a sub-table) goes out alone, with its own columns and lines, or with
// every level under it: then each group is a line of its own ("Family: F1 (14)" in the first word column, stepped in
// per level, its totals in the figure columns) before what it holds, down to the rows. Figures go out as numbers with
// their sign, in the unit the column shows (thousands, lakhs, crores).
import type { GridColumn } from './gridColumn'
import type { Value } from './expr'
import type { ExportColumn, ExportRequest } from '@/grid/layoutApi'
import type { LevelRow } from './levels'
import { cellValue, type Col } from './columns'
import type { Nest } from './nest'
import { istParts } from '@/lib/format'

/** yyyyMMdd-HHmm in India time, as file names carry it. */
export function exportStamp(d: Date = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0')
  const x = istParts(d)
  return `${x.y}${p(x.mo + 1)}${p(x.d)}-${p(x.h)}${p(x.mi)}`
}

const DIVISOR: Record<string, number> = { thousands: 1_000, lakhs: 100_000, crores: 10_000_000 }

/** A figure column shown divided by its unit: an amount, or a count the user shows in thousands, lakhs or crores. */
const divided = <R>(c: Col<R>) => (c.kind === 'number' || c.kind === 'int') && DIVISOR[c.number.unit] !== undefined

/** The columns that go out: shown, with a value (action columns carry none), in the grid's order. */
export function exportColumns<R>(cols: readonly Col<R>[]): { cols: Col<R>[]; columns: ExportColumn[] } {
  const out = cols.filter((c) => c.visible && !c.locked && !!c.source.value)
  return {
    cols: out,
    columns: out.map((c): ExportColumn => {
      // a count in a unit is a fraction (2.50 lakh), written with the decimals it shows
      if (c.kind === 'number' || divided(c)) return { caption: c.caption, type: 'number', decimals: c.number.decimals }
      return { caption: c.caption, type: c.kind === 'int' ? 'int' : 'text' }
    }),
  }
}

/** A value as the file holds it: a figure in the column's unit, an id as its number, words as written. */
export function exportValue<R>(c: Col<R>, v: Value): string | number | null {
  if (v === null || v === undefined) return null
  if (c.kind === 'text' || c.kind === 'date') return typeof v === 'string' ? v : String(v)
  if (typeof v !== 'number') return null
  return divided(c) ? v / DIVISOR[c.number.unit]! : v
}

const fileName = (name: string, now: Date) => `${name.replace(/[^a-zA-Z0-9._-]+/g, '-').replace(/^-+|-+$/g, '') || 'grid'}-${exportStamp(now)}`

/**
 * A table's levels as group lines in the rows' columns: the grid's own table, or the one under the group `under`. With
 * `below`, each group's own groups and rows follow it, down to the last level; without, the table's groups alone.
 */
export function gridExport<T>(opts: {
  name: string
  format: 'csv' | 'xlsx'
  cols: readonly Col<T>[]
  rows: readonly T[]
  /** the rows under a group of the last level */
  rowsOf: (g: LevelRow<T>) => readonly T[]
  nest: Nest<T> | null
  levels: readonly GridColumn<T>[]
  under?: LevelRow<T>
  below: boolean
  now?: Date
}): ExportRequest {
  const { cols, columns } = exportColumns(opts.cols)
  const plain = (r: T) => cols.map((c) => exportValue(c, cellValue(c, r)))
  const lines: (string | number | null)[][] = []
  const { nest, under, below } = opts
  // a table of rows: the grid without levels, or the one under a group of the last level
  const flat = !nest || !opts.levels.length ? opts.rows : under && under.path.length >= opts.levels.length ? opts.rowsOf(under) : null
  if (flat) for (const r of flat) lines.push(plain(r))
  else if (nest) {
    // the label goes in the first word column, so a leading figure column keeps its group total
    const at = Math.max(0, cols.findIndex((c) => c.kind === 'text' || c.kind === 'date'))
    const from = under?.path.length ?? 0
    const walk = (groups: readonly LevelRow<T>[]) => {
      for (const g of groups) {
        const depth = g.path.length - 1
        const label = `${'  '.repeat(depth - from)}${opts.levels[depth]?.header ?? ''}: ${g.value} (${g.count})`
        lines.push(
          cols.map((c, i) => {
            if (i === at) return label
            const sum = g.sums[c.id]
            if (sum !== undefined && (c.adds || c.source.largest)) return exportValue(c, sum)
            return g.texts?.[c.id] ?? null
          }),
        )
        if (!below) continue
        const kids = nest.children(g)
        if (kids.length) walk(kids)
        else for (const r of opts.rowsOf(g)) lines.push(plain(r))
      }
    }
    walk(under ? nest.children(under) : nest.top())
  }
  const now = opts.now ?? new Date()
  return { format: opts.format, filename: fileName(opts.name, now), columns, rows: lines }
}

/** One table's own lines in its own shown columns, one line each. */
export function tableExport<N>(opts: { name: string; format: 'csv' | 'xlsx'; cols: readonly Col<unknown>[]; lines: readonly N[]; value: (n: N, c: Col<unknown>) => Value; now?: Date }): ExportRequest {
  const { cols, columns } = exportColumns(opts.cols)
  const now = opts.now ?? new Date()
  return {
    format: opts.format,
    filename: fileName(opts.name, now),
   
    columns,
    rows: opts.lines.map((n) => cols.map((c) => exportValue(c, opts.value(n, c)))),
  }
}
