// How many rows each unit has (a client's underlying, an account), for the figures that belong to a unit of rows: a level
// line shows such a figure only when it holds all of them. Rows that only carry their client are no unit's.

/** Rows per unit key, per unit function. */
export type UnitCounts<T> = ReadonlyMap<(row: T) => string, ReadonlyMap<string, number>>

export function unitCountsOf<T>(rows: readonly T[], units: readonly ((row: T) => string)[], stub?: (row: T) => boolean): UnitCounts<T> {
  const out = new Map<(row: T) => string, Map<string, number>>()
  for (const unitOf of units) {
    const counts = new Map<string, number>()
    for (const r of rows) {
      if (stub?.(r)) continue
      const k = unitOf(r)
      counts.set(k, (counts.get(k) ?? 0) + 1)
    }
    out.set(unitOf, counts)
  }
  return out
}

/** The same units with the same counts (a live tick that only moved figures). */
export function sameUnitCounts<T>(a: UnitCounts<T>, b: UnitCounts<T>): boolean {
  if (a === b) return true
  if (a.size !== b.size) return false
  for (const [unitOf, counts] of a) {
    const other = b.get(unitOf)
    if (!other || other.size !== counts.size) return false
    for (const [k, n] of counts) if (other.get(k) !== n) return false
  }
  return true
}
