/**
 * A tinted row and why. One rule per page returns both, so the tint and its reason never disagree; several reasons are
 * joined, the worse first. `muted`: a row that is there for the record, not for action (an expired contract's booked
 * result).
 */
export type RowMark = { kind: string; tone: 'breach' | 'warn' | 'muted'; reason: string }
