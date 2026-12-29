// A lane: one table's cells across a line, laid out by a grid template: the pinned columns, a spacer column standing
// for the scrolling columns left of the window, then the columns in view. Shared by every line and header.
import type { CSSProperties } from 'react'
import type { AnyCol, TableView } from './tableView'

/** Where a lane sits across: its indent, its sticky stop, and the scrolling columns drawn ([from, to)). */
export type LaneGeom = { indent: number; stick: number; from: number; to: number }

/** The treegrid's row numbers (aria-rowindex): the grid's own header is the first row, then the list's lines. */
export const HEAD_ROW = 1
/** The row number of the list's line `index`; the lines stuck under the list follow its last line. */
export const lineRow = (index: number) => HEAD_ROW + 1 + index

export function laneTemplate<T>(t: TableView<T>, from: number, to: number): string {
  const parts: string[] = []
  for (let i = 0; i < t.spans.pinned; i++) parts.push(`${t.cols[i]?.width ?? 0}px`)
  parts.push(`${Math.max(0, (t.spans.lefts[from] ?? 0) - t.spans.pinnedWidth)}px`)
  for (let i = from; i < to; i++) parts.push(`${t.cols[i]?.width ?? 0}px`)
  return parts.join(' ')
}

/** The shown columns a lane draws: the pinned ones, then [from, to) of the scrolling ones, with their places. */
export function laneColumns<T>(t: TableView<T>, from: number, to: number): [AnyCol, number][] {
  const out: [AnyCol, number][] = []
  for (let i = 0; i < t.spans.pinned; i++) out.push([t.cols[i]!, i])
  for (let i = from; i < to; i++) if (t.cols[i]) out.push([t.cols[i]!, i])
  return out
}

/** A cell's place: a pinned cell sticks at its offset; the first scrolling cell starts after the spacer column. */
export function cellPlace<T>(t: TableView<T>, lane: LaneGeom, i: number, n: number): CSSProperties | undefined {
  if (i < t.spans.pinned) return { left: lane.indent + (t.spans.lefts[i] ?? 0) }
  return n === t.spans.pinned ? { gridColumnStart: t.spans.pinned + 2 } : undefined
}

