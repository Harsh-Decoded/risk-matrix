// What a group shows for a column that does not add up (a name, a price, a percent, an underlying's margin): the one value
// all its rows share, else nothing. A client's own figure (an entity column) shows only on a group of whole clients: on
// part of a client it would read as that part's. Rows that only carry their client (a client with funds and no
// positions) say nothing about a position's column. A unit's figure (an underlying's margin, an account's netting
// benefit) shows only on a group that holds every row of one unit. Worked out the first time a group's cell asks, and kept with the
// group object: a live tick keeps the groups whose rows did not change, so a value is read again only when they did.
import type { GridColumn } from './gridColumn'
import type { Value } from './expr'
import type { LevelRow } from './levels'
import type { UnitCounts } from './unitCounts'

export type SameValue<T> = (g: LevelRow<T>, c: GridColumn<T>) => Value

const plain = (v: Value | undefined): Value => (v === undefined || v === '' ? null : v)

/**
 * The one value `c` has over a group's rows (null: none, or not one); `stub`: a row that only carries its entity; `units`:
 * how many rows each unit has (columns with `unitOf`).
 */
export function sameValueOf<T>(stub?: (row: T) => boolean, units?: UnitCounts<T>): SameValue<T> {
  const kept = new WeakMap<LevelRow<T>, Map<string, Value>>()
  return (g, c) => {
    let m = kept.get(g)
    if (!m) kept.set(g, (m = new Map()))
    if (m.has(c.id)) return m.get(c.id) ?? null
    let one: Value | undefined
    const unitOf = c.unitOf
    let unit: string | undefined
    let inUnit = 0
    if (c.value && (!c.entity || g.whole))
      for (const r of g.rows) {
        if (!c.entity && stub?.(r)) continue
        if (unitOf) {
          const k = unitOf(r)
          if (unit === undefined) unit = k
          else if (k !== unit) {
            one = null
            break
          }
          inUnit++
        }
        const v = plain(c.value(r))
        if (one === undefined) one = v
        else if (v !== one) {
          one = null
          break
        }
      }
    if (unitOf && unit !== undefined && one != null && units?.get(unitOf)?.get(unit) !== inUnit) one = null
    const out = plain(one)
    m.set(c.id, out)
    return out
  }
}
