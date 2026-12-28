// Figures of one part of an entity (GridColumn.entityPart: a client's figure in one segment, repeated on that segment's
// rows): a footer counts each part once.
import type { Value } from './expr'

/** Each part's value once. */
export function partValues<R>(rows: readonly R[], entity: (r: R) => string, part: (r: R) => string, value: (r: R) => Value): Value[] {
  const first = new Map<string, R>()
  for (const r of rows) {
    const k = `${entity(r)}\u0001${part(r)}`
    if (!first.has(k)) first.set(k, r)
  }
  return [...first.values()].map((r) => value(r) ?? null)
}
