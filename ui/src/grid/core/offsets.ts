// Where each item of a long list starts, and which items a scrolled window shows. Every item's height is known before
// it is drawn (rows, group rows, sub-table titles, headers and totals all have fixed heights), so the list is laid out
// from prefix sums and never measured: no item moves after it appears, and a jump to any place is one binary search.

/** Item positions of a list: `start(i)` from the top, the total height, and the item under an offset. */
export interface Offsets {
  readonly count: number
  readonly total: number
  start(i: number): number
  size(i: number): number
  /** the item covering offset `y` (clamped to the list; -1 for an empty list) */
  indexAt(y: number): number
}

/** A list where every item has the same height: positions are a multiplication. */
export function uniformOffsets(count: number, height: number): Offsets {
  const h = Math.max(1, height)
  return {
    count,
    total: count * h,
    start: (i) => Math.max(0, Math.min(i, count)) * h,
    size: () => h,
    indexAt: (y) => (count === 0 ? -1 : Math.max(0, Math.min(count - 1, Math.floor(y / h)))),
  }
}

/** A list of mixed heights: prefix sums (`starts[i]` = height of the items before i), searched by bisection. */
export function prefixOffsets(heights: ArrayLike<number>): Offsets {
  const count = heights.length
  const starts = new Float64Array(count + 1)
  for (let i = 0; i < count; i++) starts[i + 1] = starts[i]! + Math.max(0, heights[i] ?? 0)
  const total = starts[count]!
  return {
    count,
    total,
    start: (i) => starts[Math.max(0, Math.min(i, count))]!,
    size: (i) => (i >= 0 && i < count ? starts[i + 1]! - starts[i]! : 0),
    indexAt: (y) => {
      if (count === 0) return -1
      if (y <= 0) return 0
      if (y >= total) return count - 1
      // the last item whose start is at or above y
      let lo = 0
      let hi = count - 1
      while (lo < hi) {
        const mid = (lo + hi + 1) >>> 1
        if (starts[mid]! <= y) lo = mid
        else hi = mid - 1
      }
      return lo
    },
  }
}

/** Offsets for a list of heights, choosing the multiplication when every height is the same. */
export function offsetsOf(heights: readonly number[]): Offsets {
  const first = heights[0]
  if (first !== undefined && heights.every((h) => h === first)) return uniformOffsets(heights.length, first)
  return prefixOffsets(heights)
}

/** The items a window from `top` of height `height` shows: first and last index, both inclusive (empty: last < first). */
export function windowOf(o: Offsets, top: number, height: number): { first: number; last: number } {
  if (o.count === 0 || height <= 0) return { first: 0, last: -1 }
  const first = o.indexAt(Math.max(0, top))
  // an item that starts exactly at the window's bottom edge is not shown
  const last = o.indexAt(Math.max(top, top + height - 0.5))
  return { first, last }
}
