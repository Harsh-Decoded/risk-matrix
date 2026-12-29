// The columns of one table across: where each starts, which are pinned at the left, and which a sideways-scrolled
// window shows. Only the pinned columns and the ones in view (plus a margin) are drawn, so a grid of 150 columns costs
// what its visible 20 cost.

export type ColumnSpans = {
  /** `lefts[i]` = the width of the columns before i; `lefts[count]` = the table's width */
  readonly lefts: Float64Array
  readonly count: number
  /** the first `pinned` columns stay at the left while the rest scroll */
  readonly pinned: number
  readonly pinnedWidth: number
  readonly width: number
}

export function columnSpans(widths: readonly number[], pinned: number): ColumnSpans {
  const count = widths.length
  const lefts = new Float64Array(count + 1)
  for (let i = 0; i < count; i++) lefts[i + 1] = lefts[i]! + Math.max(0, widths[i] ?? 0)
  const p = Math.max(0, Math.min(pinned, count))
  return { lefts, count, pinned: p, pinnedWidth: lefts[p]!, width: lefts[count]! }
}

/** The first column at or right of `x` that has not ended (bisection over the column starts). */
function columnAt(s: ColumnSpans, x: number): number {
  let lo = s.pinned
  let hi = s.count - 1
  if (lo > hi) return s.count
  while (lo < hi) {
    const mid = (lo + hi + 1) >>> 1
    if (s.lefts[mid]! <= x) lo = mid
    else hi = mid - 1
  }
  return lo
}

/**
 * The scrolling columns in view: `[from, to)` among the unpinned ones, for a table whose content is scrolled `scroll`
 * px to the left inside a window `view` px wide, with `margin` px drawn beyond each side.
 */
export function visibleColumns(s: ColumnSpans, scroll: number, view: number, margin: number): { from: number; to: number } {
  if (s.count <= s.pinned || view <= 0) return { from: s.pinned, to: s.pinned }
  // the scrolling part starts behind the pinned columns
  const left = Math.max(s.pinnedWidth, scroll + s.pinnedWidth - margin)
  const right = scroll + view + margin
  if (right <= left) return { from: s.pinned, to: s.pinned }
  const from = columnAt(s, left)
  let to = columnAt(s, right)
  if (to < s.count && s.lefts[to]! < right) to += 1
  return { from, to: Math.max(from, Math.min(s.count, to)) }
}

/**
 * How far to scroll sideways so column `col` is fully in view beside the pinned columns (unchanged when it already
 * is; pinned columns never need a scroll).
 */
export function revealColumn(s: ColumnSpans, col: number, scroll: number, view: number): number {
  if (col < s.pinned || col >= s.count) return scroll
  const start = s.lefts[col]! - s.pinnedWidth
  const end = s.lefts[col + 1]! - s.pinnedWidth
  const room = Math.max(0, view - s.pinnedWidth)
  if (start < scroll) return Math.max(0, start)
  if (end > scroll + room) return Math.max(0, Math.min(start, end - room))
  return scroll
}

/**
 * How far a lane's scrolling columns have moved left while the one scroller is scrolled `scrollLeft` px. A lane stands
 * `indent` px in, in a window `view` px wide: one wider than the window moves with the scroll at once (its pinned cells
 * stay at the indent) until its last column meets the window's right edge; one that fits never moves.
 */
export function laneScroll(s: ColumnSpans, indent: number, view: number, scrollLeft: number): number {
  return Math.max(0, Math.min(scrollLeft, s.width + indent - view))
}

/**
 * The scroller's sideways position that shows column `col` of a lane `indent` px in whole, beside the lane's pinned
 * columns (unchanged when it shows already). `rowStart` (Home) goes back to the row's start: the scrolling columns move
 * back to their first even when the column itself is pinned. The scroller moves every lane; this one follows it only up
 * to its own stop, so a scroll past that stop (a wider band's) is kept while the column shows.
 */
export function revealInLane(s: ColumnSpans, col: number, scrollLeft: number, indent: number, view: number, rowStart = false): number {
  if (rowStart) return 0
  const own = laneScroll(s, indent, view, scrollLeft)
  const want = revealColumn(s, col, own, view - indent)
  return want === own ? scrollLeft : want
}
