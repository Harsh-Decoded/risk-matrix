import { fmtDate } from '@/lib/format'
// Levels: a grid can stack its rows into levels, each level a column. The top table lists the first column's groups, a
// group opens a table of the next column's groups inside it, and the last level opens the rows themselves. A group row
// counts its rows (and its marked rows), totals every additive column, and shows the largest figure of the others that
// ask for it.
import type { GridColumn } from './gridColumn'

/**
 * A column with a figure of its own for a group. Figures that add up over rows are totalled: money, Greeks, counts and quantities, and any figure its schema says sums
 * (`summary: 'sum'`); never a percent, a price or an id. Of a `largest` column the group has the largest one.
 */
export const hasTotals = <R,>(c: GridColumn<R>) =>
  !!c.value &&
  !c.locked &&
  c.summary !== 'none' &&
  (c.kind === 'number' || c.kind === 'int') &&
  (!!c.money || !!c.largest || c.kind === 'int' || c.summary === 'sum')

/**
 * The grid's entities (GridColumn.entity, e.g. a client or a PAN in a stock) for level tables: a group that holds whole
 * entities counts each entity's figure once and shows its text columns (several entities: the column's `combine`); a
 * group that holds only part of an entity leaves the entity's figures out.
 */
export type LevelEntities<T> = {
  key: (row: T) => string
  /** rows per entity over all the grid's rows */
  rowsPer: ReadonlyMap<string, number>
  /** every row of the grid (a part figure's rows per part, GridColumn.entityPart) */
  rows: readonly T[]
  /** the entity text columns */
  texts: readonly GridColumn<T>[]
  /** a row that only carries its entity (GridOpts.stub): it makes the entity's groups of entity columns, counts 0 */
  stub?: (row: T) => boolean
}

export function levelEntities<T>(
  rows: readonly T[],
  key: (row: T) => string,
  texts: readonly GridColumn<T>[],
  stub?: (row: T) => boolean,
): LevelEntities<T> {
  const rowsPer = new Map<string, number>()
  for (const r of rows) rowsPer.set(key(r), (rowsPer.get(key(r)) ?? 0) + 1)
  return { key, rowsPer, rows, texts, stub }
}

/** The text a group of whole entities shows for an entity text column: the one value, else the column's `combine`. */
export function entityText<T>(c: Pick<GridColumn<T>, 'combine'>, values: readonly string[]): string | undefined {
  const distinct = [...new Set(values)]
  if (distinct.length === 1) return distinct[0]
  return c.combine?.(values) ?? undefined
}

/** The group a row falls in for a column, in words when it has none ("No family"). */
export function groupText<R>(c: GridColumn<R>, row: R): string {
  const v = c.value?.(row)
  const s = v === null || v === undefined ? '' : String(v).trim()
  return s || `No ${c.header.toLowerCase()}`
}

/** One group of a level: its value, the path from the top, its rows and their totals. */
export type LevelRow<T> = {
  key: string
  value: string
  /** the groups above it and its own, top first: "of Family A, Branch 1" */
  path: readonly string[]
  count: number
  /** rows with each kind of mark (a shortfall …), when the grid marks rows */
  marks: Record<string, number>
  /** totals of the additive columns and the largest figures of the `largest` ones, by column id */
  sums: Record<string, number>
  /** entity text columns of a group that holds whole entities, by column id */
  texts?: Record<string, string>
  /** the group holds every row of each entity it has rows of */
  whole?: boolean
  rows: T[]
}

/** The values of a group's path as people read them: a day as 19-Oct-2026. */
export const pathWords = (path: readonly string[]): string[] => path.map(fmtDate)
