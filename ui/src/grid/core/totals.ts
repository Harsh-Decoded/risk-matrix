// Totals: the kinds a column's total may show and how a totals cell reads, a column's footer summary over a table's rows,
// the grid's totals line of its top table, and the figures of a selected block (the status bar). A figure of a whole
// client (GridColumn.entity) counts once per client, a figure of one part of a client once per part, as the current
// grid's footer does. Loops, not spreads: Math.min(...values) fails on very long columns.
import type { Value } from './expr'
import type { FooterSummary } from './gridColumn'
import { partValues } from './entityParts'
import { cellValue, type Col } from './columns'

/** The kinds a column's total may show, in the order the menus list them. */
export const TOTAL_KINDS: readonly FooterSummary[] = ['sum', 'min', 'max', 'avg', 'count', 'none']
/** Each kind as the menus name it. */
export const TOTAL_WORDS: Record<FooterSummary, string> = { sum: 'Sum', min: 'Min', max: 'Max', avg: 'Average', count: 'Count', none: 'None' }
/** The word a totals cell shows before its figure: none for the sum, the figure a column adds up needs no word. */
const CELL_WORDS: Partial<Record<FooterSummary, string>> = { avg: 'Avg', count: 'Count', min: 'Min', max: 'Max' }

/** Sum, Min, Max and Average need figures; Count and None suit any column. */
export const totalFits = (c: Pick<Col<unknown>, 'kind'>, k: FooterSummary): boolean => k === 'count' || k === 'none' || c.kind === 'number' || c.kind === 'int'

/**
 * A totals cell's word (none for a sum) and text. A count is a whole number grouped the Indian way whatever the
 * column's format (a column in lakhs still counts its rows one by one); any other total reads as the column's figures
 * do (`format`). No value shows nothing.
 */
export function totalsText(kind: FooterSummary, v: Value, format: (v: number | string) => string): { word: string | undefined; text: string } {
  if (v === null || v === undefined || v === '') return { word: undefined, text: '' }
  const text = kind === 'count' && typeof v === 'number' ? v.toLocaleString('en-IN') : format(v)
  return { word: CELL_WORDS[kind], text }
}

/**
 * A summary of values: non-numbers are left out of everything but Count. The sum of figures that are all unknown is
 * unknown too, not zero; without any row it is zero.
 */
export function aggregate(values: Iterable<unknown>, kind: FooterSummary): number | null {
  if (kind === 'none') return null
  let all = 0
  let count = 0
  let n = 0
  let sum = 0
  let min = Number.POSITIVE_INFINITY
  let max = Number.NEGATIVE_INFINITY
  for (const v of values) {
    all += 1
    if (v !== null && v !== undefined && v !== '') count += 1
    if (typeof v !== 'number' || !Number.isFinite(v)) continue
    n += 1
    sum += v
    if (v < min) min = v
    if (v > max) max = v
  }
  switch (kind) {
    case 'count':
      return count
    case 'sum':
      return n || !all ? sum : null
    case 'avg':
      return n ? sum / n : null
    case 'min':
      return n ? min : null
    case 'max':
      return n ? max : null
  }
}

export type EntityOpts<R> = { entityKey?: (row: R) => string; stub?: (row: R) => boolean }

/** The values a column's footer reads: each entity's (or entity part's, or unit's) figure once, else every non-stub row's. */
export function footerValues<R>(rows: readonly R[], col: Col<R>, opts: EntityOpts<R>): unknown[] {
  const { entityKey, stub } = opts
  const src = col.source
  if (entityKey && src.entityPart) return partValues(rows, entityKey, src.entityPart, (r) => cellValue(col, r))
  if (entityKey && (src.entity || src.entityValue)) {
    const seen = new Set<string>()
    const out: unknown[] = []
    for (const r of rows) {
      const e = entityKey(r)
      if (seen.has(e)) continue
      seen.add(e)
      out.push(src.entityValue ? (src.entityValue(r) ?? null) : cellValue(col, r))
    }
    return out
  }
  // a unit's figure (an underlying's margin) repeats on each of its rows: once per unit
  const unitOf = src.unitOf
  const seen = unitOf ? new Set<string>() : undefined
  const out: unknown[] = []
  for (const r of rows) {
    if (stub?.(r)) continue
    if (unitOf && seen) {
      const u = unitOf(r)
      if (seen.has(u)) continue
      seen.add(u)
    }
    out.push(cellValue(col, r))
  }
  return out
}

/** The lines of the grid's top table when it is a level's table (its groups on screen) and how it reads their cells. */
export type TopLines<L, C> = { lines: readonly L[]; value: (line: L, c: C) => unknown }

/**
 * The grid's totals of the columns `cols` of its top table, by column id (a column whose summary is None has none).
 * A level's table (`top`) totals a column of its own (its count, its marked rows: no rows' column has its id), and any
 * summary but the sum, over its groups on screen; the sum of a rows' column, like every total of the rows' table, is
 * worked out from the rows under the groups shown (`rows`), a client's figure once.
 */
export function gridTotals<R, L, C extends Pick<Col<unknown>, 'id' | 'summary'>>(
  cols: readonly C[],
  rows: readonly R[],
  rowCol: (id: string) => Col<R> | undefined,
  opts: EntityOpts<R>,
  top?: TopLines<L, C>,
): Record<string, number | null> {
  const out: Record<string, number | null> = {}
  for (const c of cols) {
    if (c.summary === 'none') continue
    const rc = rowCol(c.id)
    if (top && (!rc || c.summary !== 'sum' || !rc.adds)) out[c.id] = aggregate(top.lines.map((l) => top.value(l, c)), c.summary)
    // the sum of what adds up by default; any column whose totals the user picked (Sum of a figure that does not add up
    // by default, Min, Max, Average, Count)
    else if (rc) out[c.id] = aggregate(footerValues(rows, rc, opts), c.summary)
  }
  return out
}

/** A selected cell as the status line counts it: an id (a token) is a cell, never a figure to add up. */
export const statOf = <V>(c: { kind: string }, v: V): V | string => (c.kind === 'id' && typeof v === 'number' ? String(v) : v)

/**
 * The lines a page adds under the grid's totals (expired contracts hidden): they stand for rows the grid does not list,
 * which its own filters and top N cannot narrow, so they are left out while any of them is on.
 */
export const pageFootLines = <L>(lines: readonly L[] | undefined, filtering: boolean): readonly L[] => (filtering || !lines ? [] : lines)

export type SelectionStats = { cells: number; figures: number; sum: number; avg: number | null; min: number | null; max: number | null }

/** The figures of a selected block: how many cells, how many of them figures, and their sum, average, min and max. */
export function selectionStats(values: Iterable<unknown>): SelectionStats {
  let cells = 0
  const list: number[] = []
  for (const v of values) {
    cells += 1
    if (typeof v === 'number' && Number.isFinite(v)) list.push(v)
  }
  return {
    cells,
    figures: list.length,
    sum: aggregate(list, 'sum') ?? 0,
    avg: aggregate(list, 'avg'),
    min: aggregate(list, 'min'),
    max: aggregate(list, 'max'),
  }
}
