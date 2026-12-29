// A level's groups with their totals, the same groups and figures as the shared level rule (grid/model/levels
// `levelRows`: a client's figure once per whole client, a part figure once per part), worked out faster for a grid that
// opens many groups on every live tick. What all groups of one data share is worked out once (the basis): each row's
// figures of the columns that add up, read once into a typed array, and each part figure's rows per part over the whole
// book. A group then adds arrays instead of reading every column of every row again.
import type { GridColumn } from './gridColumn'
import { entityText, groupText, type LevelEntities, type LevelRow } from './levels'

export type GroupBasis<T> = {
  sumCols: readonly GridColumn<T>[]
  /** formula columns worked out again from each group's totals (by their place in `sumCols`); `own`: see `formulaColumns` */
  totals: readonly { id: string; of: (sums: Readonly<Record<string, number>>) => number | null }[]
  /** a row's figures of `sumCols` in their order (NaN: not a figure), read once */
  figs: (row: T) => Float64Array
  /** per part function (a figure of one part of an entity), the rows of each part over all the grid's rows */
  partCounts: ReadonlyMap<(row: T) => string, ReadonlyMap<string, number>>
  entities?: LevelEntities<T>
  markOf?: (row: T) => string | undefined
}

const partKey = (entity: string, part: string) => `${entity}\u0001${part}`

export function groupBasis<T>(sumCols: readonly GridColumn<T>[], entities: LevelEntities<T> | undefined, markOf?: (row: T) => string | undefined): GroupBasis<T> {
  const cache = new Map<T, Float64Array>()
  const figs = (row: T) => {
    let f = cache.get(row)
    if (!f) {
      f = new Float64Array(sumCols.length)
      for (let k = 0; k < sumCols.length; k++) {
        const v = sumCols[k]!.value?.(row)
        f[k] = typeof v === 'number' && Number.isFinite(v) ? v : Number.NaN
      }
      cache.set(row, f)
    }
    return f
  }
  const partCounts = new Map<(row: T) => string, Map<string, number>>()
  if (entities)
    for (const c of sumCols) {
      const part = c.entityPart ?? (c.entity ? c.finer?.part : undefined)
      if (!part || partCounts.has(part)) continue
      const counts = new Map<string, number>()
      for (const r of entities.rows) {
        const k = partKey(entities.key(r), part(r))
        counts.set(k, (counts.get(k) ?? 0) + 1)
      }
      partCounts.set(part, counts)
    }
  // a formula over totals (a ratio of sums) is worked out from the group's totals once they are in
  const totals = sumCols.flatMap((c) => {
    const of = (c as { totalsOf?: (sums: Readonly<Record<string, number>>) => number | null }).totalsOf
    return of ? [{ id: c.id, of }] : []
  })
  return { sumCols, totals, figs, partCounts, entities, markOf }
}

/** The parts' figure added once per part, when the group holds every row of each part (undefined: it cuts one, or none has it). */
function finerTotal<T>(parts: ReadonlyMap<string, { first: T; n: number }>, counts: ReadonlyMap<string, number>, value: (row: T) => number | null): number | undefined {
  let total: number | undefined
  for (const [pk, s] of parts) {
    if (s.n !== counts.get(pk)) return undefined
    const v = value(s.first)
    if (v !== null && Number.isFinite(v)) total = (total ?? 0) + v
  }
  return total
}

/** undefined: none of the rows has a figure. */
function largestOf<T>(rows: readonly T[], figure: (row: T) => number): number | undefined {
  let largest: number | undefined
  for (const r of rows) {
    const v = figure(r)
    if (v === v && (largest === undefined || v > largest)) largest = v
  }
  return largest
}

/** Groups `rows` by `col` under `path`, with each group's count, marks, totals and (whole entities, or one entity) texts; by name. */
export function groupRows<T>(rows: readonly T[], col: GridColumn<T>, path: readonly string[], b: GroupBasis<T>): LevelRow<T>[] {
  const { sumCols, figs, entities, markOf } = b
  const stub = entities?.stub
  const map = new Map<string, LevelRow<T>>()
  for (const r of rows) {
    const value = groupText(col, r)
    // a stub only makes groups of its entity: by the entity's own columns (a client's family), or by the column that
    // names it (the client code); it has no stock to be grouped under
    if (stub?.(r) && !col.entity && value !== entities?.key(r)) continue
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
  const n = sumCols.length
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
    let whole = !!entities
    if (entities) for (const [e, c] of seen) if (c !== entities.rowsPer.get(e)) whole = false
    g.whole = whole
    // the rows' figures added once for every plain column, the entities' first rows' for the entity columns
    const rowSum = new Float64Array(n)
    const rowHas = new Uint8Array(n)
    for (const r of g.rows) {
      const f = figs(r)
      for (let k = 0; k < n; k++) {
        const v = f[k]!
        if (v === v) {
          rowSum[k] = rowSum[k]! + v
          rowHas[k] = 1
        }
      }
    }
    let entSum: Float64Array | null = null
    let entHas: Uint8Array | null = null
    // each part function's parts in the group: its first row and its rows
    const partsOf = new Map<(row: T) => string, Map<string, { first: T; n: number }>>()
    const partsIn = (part: (row: T) => string, ent: LevelEntities<T>) => {
      let parts = partsOf.get(part)
      if (!parts) {
        parts = new Map()
        for (const r of g.rows) {
          const pk = partKey(ent.key(r), part(r))
          const s = parts.get(pk)
          if (s) s.n++
          else parts.set(pk, { first: r, n: 1 })
        }
        partsOf.set(part, parts)
      }
      return parts
    }
    for (let k = 0; k < n; k++) {
      const c = sumCols[k]!
      if (c.largest) {
        const largest = largestOf(g.rows, (r) => figs(r)[k]!)
        if (largest !== undefined) g.sums[c.id] = largest
        continue
      }
      const part = c.entityPart
      const counts = part ? b.partCounts.get(part) : undefined
      if (entities && part && counts) {
        const parts = partsIn(part, entities)
        let total: number | undefined
        let cut = false
        for (const [pk, s] of parts) {
          const v = figs(s.first)[k]!
          if (v !== v) continue
          if (s.n !== counts.get(pk)) {
            cut = true
            break
          }
          total = (total ?? 0) + v
        }
        if (!cut && total !== undefined) g.sums[c.id] = total
        continue
      }
      if (entities && c.entity) {
        if (!whole) {
          // a group that cuts its clients: the finer figure of the whole parts it holds (a client's margin in each
          // underlying), else nothing
          const finer = c.finer
          const counts = finer ? b.partCounts.get(finer.part) : undefined
          if (finer && counts) {
            const t = finerTotal(partsIn(finer.part, entities), counts, finer.value)
            if (t !== undefined) g.sums[c.id] = t
          }
          continue
        }
        if (!entSum || !entHas) {
          entSum = new Float64Array(n)
          entHas = new Uint8Array(n)
          for (const r of first.values()) {
            const f = figs(r)
            for (let j = 0; j < n; j++) {
              const v = f[j]!
              if (v === v) {
                entSum[j] = entSum[j]! + v
                entHas[j] = 1
              }
            }
          }
        }
        if (entHas[k]) g.sums[c.id] = entSum[k]!
        continue
      }
      if (rowHas[k]) g.sums[c.id] = rowSum[k]!
    }
    for (const t of b.totals) {
      const v = t.of(g.sums)
      if (v === null || !Number.isFinite(v)) delete g.sums[t.id]
      else g.sums[t.id] = v
    }
    // words (a client's name) are the same in part of an entity as in all of it: a group of one client's rows (an underlying
    // of one client) names its client too; only the figures wait for whole entities
    if (entities && (whole || first.size === 1)) {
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
