// Sorting rows. Figures compare as numbers, words in natural order (A2 before A10, case ignored), blanks last in
// either direction. A live tick moves few rows: sorting starts from the order the rows had before, which the
// browser's merge sort (TimSort) finishes in about one pass instead of a full n log n sort.

export type SortKind = 'number' | 'text'
export type SortSpec<R> = { value: (row: R) => unknown; kind: SortKind; desc: boolean }

const collator = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })

const isBlank = (v: unknown) => v === null || v === undefined || v === '' || (typeof v === 'number' && !Number.isFinite(v))

/** Two values of one column, ascending; blanks after everything. */
export function compareValues(a: unknown, b: unknown, kind: SortKind): number {
  const ba = isBlank(a)
  const bb = isBlank(b)
  if (ba || bb) return ba === bb ? 0 : ba ? 1 : -1
  if (kind === 'number' && typeof a === 'number' && typeof b === 'number') return a - b
  return collator.compare(String(a), String(b))
}

/** A comparator over several keys, the first deciding first; blanks stay last whichever way a key runs. */
export function comparatorOf<R>(specs: readonly SortSpec<R>[]): (a: R, b: R) => number {
  return (a, b) => {
    for (const s of specs) {
      const va = s.value(a)
      const vb = s.value(b)
      const blankA = isBlank(va)
      const blankB = isBlank(vb)
      if (blankA || blankB) {
        if (blankA !== blankB) return blankA ? 1 : -1
        continue
      }
      const c = compareValues(va, vb, s.kind)
      if (c !== 0) return s.desc ? -c : c
    }
    return 0
  }
}

/**
 * A sorter that remembers the order it gave last time and starts the next sort from it (see `sortRows`). Held by a
 * grid for its life; asking twice for the same rows gives the same order.
 */
export class WarmSorter<R> {
  private order: readonly string[] = []

  sort(rows: readonly R[], specs: readonly SortSpec<R>[], keyOf?: (r: R) => string): readonly R[] {
    if (!specs.length) return rows
    const out = sortRows(rows, specs, keyOf ? { order: this.order, keyOf } : undefined)
    if (keyOf) this.order = out.map(keyOf)
    return out
  }
}

/**
 * Sorts `rows` by `specs`, stably. With `previous` (the keys of the last sorted order) the rows are first laid in that
 * order (rows new since then at the end), so a tick that moved a few rows costs about one pass.
 */
export function sortRows<R>(rows: readonly R[], specs: readonly SortSpec<R>[], previous?: { order: readonly string[]; keyOf: (r: R) => string }): R[] {
  if (specs.length === 0) return [...rows]
  const cmp = comparatorOf(specs)
  if (!previous || previous.order.length === 0) return [...rows].sort(cmp)
  const byKey = new Map<string, R>()
  for (const r of rows) byKey.set(previous.keyOf(r), r)
  // a key two rows share would keep only one of them: those rows are sorted from scratch, every one kept
  if (byKey.size < rows.length) return [...rows].sort(cmp)
  const warm: R[] = []
  for (const k of previous.order) {
    const r = byKey.get(k)
    if (r !== undefined) {
      warm.push(r)
      byKey.delete(k)
    }
  }
  for (const r of byKey.values()) warm.push(r)
  return warm.sort(cmp)
}
