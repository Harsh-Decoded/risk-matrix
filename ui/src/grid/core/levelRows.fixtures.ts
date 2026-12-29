// The grouping rules in their plainest form, one pass per rule: what `groupRows`, the fast version the grid uses, must
// agree with.
import type { Value } from './expr'
import type { GridColumn } from './gridColumn'
import { entityText, groupText, type LevelEntities, type LevelRow } from './levels'

const partKey = (entity: string, part: string) => `${entity}\u0001${part}`

/** Rows per part over all of the grid's rows. */
function partCounts<R>(rows: readonly R[], entity: (r: R) => string, part: (r: R) => string): Map<string, number> {
  const out = new Map<string, number>()
  for (const r of rows) {
    const k = partKey(entity(r), part(r))
    out.set(k, (out.get(k) ?? 0) + 1)
  }
  return out
}

/** Each part's first row and its rows among `rows`. */
function partsOf<R>(rows: readonly R[], entity: (r: R) => string, part: (r: R) => string): Map<string, { first: R; n: number }> {
  const seen = new Map<string, { first: R; n: number }>()
  for (const r of rows) {
    const k = partKey(entity(r), part(r))
    const s = seen.get(k)
    if (s) s.n++
    else seen.set(k, { first: r, n: 1 })
  }
  return seen
}

/**
 * A group's total of a part figure: each part's value once. A part without the figure (another segment's rows) is
 * left out; a part held only in part makes the total blank (undefined), as does a group with no part carrying it.
 */
function partSum<R>(
  rows: readonly R[],
  entity: (r: R) => string,
  part: (r: R) => string,
  counts: ReadonlyMap<string, number>,
  value: (r: R) => Value,
): number | undefined {
  let total: number | undefined
  for (const [k, s] of partsOf(rows, entity, part)) {
    const v = value(s.first)
    if (typeof v !== 'number' || !Number.isFinite(v)) continue
    if (s.n !== counts.get(k)) return undefined
    total = (total ?? 0) + v
  }
  return total
}

/**
 * Groups rows by one column, totalling `sumCols` and counting the marks `markOf` gives (entity figures once per whole
 * entity, see LevelEntities). Sorted by the group's name.
 */
export function levelRows<T>(
  rows: readonly T[],
  col: GridColumn<T>,
  path: readonly string[],
  sumCols: readonly GridColumn<T>[],
  markOf?: (row: T) => string | undefined,
  entities?: LevelEntities<T>,
): LevelRow<T>[] {
  const map = new Map<string, LevelRow<T>>()
  const stub = entities?.stub
  for (const r of rows) {
    // a stub only makes groups of entity columns (a stock nobody holds has no client)
    if (stub?.(r) && !col.entity) continue
    const value = groupText(col, r)
    let g = map.get(value)
    if (!g) {
      const p = [...path, value]
      g = { key: p.join('\u0001'), value, path: p, count: 0, marks: {}, sums: {}, rows: [] }
      map.set(value, g)
    }
    if (!stub?.(r)) g.count++
    g.rows.push(r)
    const mark = markOf?.(r)
    if (mark) g.marks[mark] = (g.marks[mark] ?? 0) + 1
  }
  // a figure of one part of each entity (GridColumn.entityPart): its rows per part over the grid
  const parts = new Map<string, ReadonlyMap<string, number>>()
  if (entities)
    for (const c of sumCols) if (c.entityPart) parts.set(c.id, partCounts(entities.rows, entities.key, c.entityPart))
  for (const g of map.values()) {
    // each entity's first row and its rows in the group: whole when the group has all of them
    const first = new Map<string, T>()
    const seen = new Map<string, number>()
    if (entities)
      for (const r of g.rows) {
        const e = entities.key(r)
        if (!first.has(e)) first.set(e, r)
        seen.set(e, (seen.get(e) ?? 0) + 1)
      }
    const whole = !!entities && [...seen].every(([e, n]) => n === entities.rowsPer.get(e))
    for (const c of sumCols) {
      const counts = parts.get(c.id)
      if (entities && c.entityPart && counts) {
        const total = partSum(g.rows, entities.key, c.entityPart, counts, (r) => c.value?.(r))
        if (total !== undefined) g.sums[c.id] = total
        continue
      }
      if (entities && c.entity && !whole) continue
      const over = entities && c.entity ? [...first.values()] : g.rows
      for (const r of over) {
        const v = c.value?.(r)
        if (typeof v === 'number' && Number.isFinite(v)) g.sums[c.id] = (g.sums[c.id] ?? 0) + v
      }
    }
    if (entities && whole) {
      const texts: Record<string, string> = {}
      for (const c of entities.texts) {
        const values = [...first.values()].map((r) => {
          const v = c.value?.(r)
          return v === null || v === undefined ? '' : String(v)
        })
        const t = entityText(c, values)
        if (t !== undefined) texts[c.id] = t
      }
      g.texts = texts
    }
  }
  return [...map.values()].sort((a, b) => (a.value < b.value ? -1 : a.value > b.value ? 1 : 0))
}
