// What a row's cell shows under levels. A client's figures are the client's line's, not each position's: a position row
// shows the column's own counterpart where it has one (its margin on its own), else leaves it blank; so does a figure of
// one part of the client (a segment's margin and its time) and a figure of a unit of rows (an underlying's margin, an
// account's netting benefit). Words that name the client (its name, PAN, status) stay. A row that only carries its
// client (funds and no positions) shows the client's own.
import type { Value } from './expr'
import { cellValue, type Col } from './columns'

/** What a row's cell shows instead of its own value: undefined = its own, null = blank, else that value. */
export type RowCell<T> = (row: T, c: Col<T>) => Value | undefined

/** The rule under levels (none without levels: every row shows its own values). */
export function rowCellOf<T>(levels: boolean, stub?: (row: T) => boolean): RowCell<T> | undefined {
  if (!levels) return undefined
  return (r, c) => {
    const s = c.source
    if (stub?.(r)) return undefined
    if (s.entity) {
      if (s.ownValue) return s.ownValue(r)
      if (s.money || c.figure || s.entityPart) return null
      return undefined
    }
    return s.unitOf ? null : undefined
  }
}

/** A row's cell as the grid shows, sorts and filters it under `cell` (as `cellValue` reads them). */
export function shownValue<T>(c: Col<T>, row: T, cell: RowCell<T> | undefined): Value {
  const v = cell?.(row, c)
  return v === undefined ? cellValue(c, row) : v
}
