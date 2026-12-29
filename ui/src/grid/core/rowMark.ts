/**
 * A tinted row and why. One rule per page returns both, so the tint and its reason never disagree; several reasons are
 * joined, the worse first. `muted`: a row that is there for the record, not for action (an expired contract's booked
 * result).
 */
export type RowMark = { kind: string; tone: 'breach' | 'warn' | 'muted'; reason: string }

/**
 * The mark of a group that is one entity (the client C1): the one that all its rows have. Groups inside it and groups of
 * several entities have none.
 */
export function groupMark<T>(group: { value: string; rows: readonly T[] }, entityKey: ((row: T) => string) | undefined, markOf: (row: T) => RowMark | undefined): RowMark | undefined {
  const [first] = group.rows
  const mark = first !== undefined && entityKey ? markOf(first) : undefined
  return mark && group.rows.every((r) => entityKey!(r) === group.value && markOf(r)?.reason === mark.reason) ? mark : undefined
}
