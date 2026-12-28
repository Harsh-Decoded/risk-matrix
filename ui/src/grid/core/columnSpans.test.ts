import { describe, expect, it } from 'vitest'
import { columnSpans, laneScroll, revealColumn, revealInLane, visibleColumns, type ColumnSpans } from './columnSpans'

// 2 pinned columns of 100, then 20 columns of 50 (table width 1200)
const spans = columnSpans([100, 100, ...Array.from({ length: 20 }, () => 50)], 2)

describe('column spans', () => {
  it('adds up the widths and the pinned part', () => {
    expect(spans.width).toBe(1200)
    expect(spans.pinnedWidth).toBe(200)
    expect(spans.lefts[5]).toBe(350)
  })

  it('lists only the scrolling columns in view, with a margin', () => {
    // 400 px window, no scroll: the scrolling part shows 200 px = columns 2..5
    expect(visibleColumns(spans, 0, 400, 0)).toEqual({ from: 2, to: 6 })
    // scrolled 125 px: columns from x 325 to 525 → 4 (300-350) .. 8 (500-550)
    expect(visibleColumns(spans, 125, 400, 0)).toEqual({ from: 4, to: 9 })
    // a 100 px margin draws two more on each side (never the pinned ones)
    expect(visibleColumns(spans, 125, 400, 100)).toEqual({ from: 2, to: 11 })
  })

  it('handles a table with nothing to scroll', () => {
    const all = columnSpans([80, 80], 2)
    expect(visibleColumns(all, 0, 500, 50)).toEqual({ from: 2, to: 2 })
    expect(visibleColumns(spans, 0, 0, 50)).toEqual({ from: 2, to: 2 })
  })

  it('scrolls a column into view beside the pinned ones', () => {
    // column 10 spans 600-650; the scrolling room is 400 - 200 = 200 px
    expect(revealColumn(spans, 10, 0, 400)).toBe(250)
    // already in view: unchanged
    expect(revealColumn(spans, 10, 300, 400)).toBe(300)
    // left of the view: scroll back to its start
    expect(revealColumn(spans, 3, 300, 400)).toBe(50)
    // pinned: no scroll needed
    expect(revealColumn(spans, 1, 300, 400)).toBe(300)
  })
})

describe('a lane in the one scroller', () => {
  // a sub-table two levels in (indent 40) in an 800 px window: one pinned column of 150, then 10 columns of 120
  const band = columnSpans([150, ...Array.from({ length: 10 }, () => 120)], 1)
  const indent = 40
  const view = 800
  /** where column `col` starts and ends in the window, the scroller at `scrollLeft` (the pinned cells stick at the indent) */
  const placeOf = (s: ColumnSpans, col: number, scrollLeft: number, at = indent) => {
    const x = at - laneScroll(s, at, view, scrollLeft)
    return { start: x + s.lefts[col]!, end: x + s.lefts[col + 1]! }
  }

  it('moves a lane wider than the window with the scroll at once, up to its last column', () => {
    // 1350 px wide, 40 px in: it stops after 1350 + 40 - 800 = 590 px
    expect(laneScroll(band, indent, view, 0)).toBe(0)
    expect(laneScroll(band, indent, view, 25)).toBe(25)
    expect(laneScroll(band, indent, view, 900)).toBe(590)
    // a lane that fits never moves
    expect(laneScroll(columnSpans([100, 100], 1), indent, view, 300)).toBe(0)
  })

  it('brings a column back out from under the pinned cells (End, then Left)', () => {
    const end = revealInLane(band, 10, 0, indent, view)
    expect(end).toBe(590)
    expect(placeOf(band, 10, end).end).toBe(view)
    const back = revealInLane(band, 1, end, indent, view)
    expect(back).toBe(0)
    // the column starts at the pinned cell's right edge (40 + 150), not 40 px under it
    expect(placeOf(band, 1, back).start).toBe(indent + band.pinnedWidth)
  })

  it('shows every column whole beside the pinned cells, from wherever the scroll was', () => {
    for (const from of [0, 35, 200, 590, 900]) {
      for (let col = band.pinned; col < band.count; col++) {
        const { start, end } = placeOf(band, col, revealInLane(band, col, from, indent, view))
        expect(start).toBeGreaterThanOrEqual(indent + band.pinnedWidth)
        expect(end).toBeLessThanOrEqual(view)
      }
    }
  })

  it('keeps a scroll past the lane’s stop while the column shows, and leaves a lane that fits alone', () => {
    // a wider band took the scroll to 900; this lane stopped at 590, where column 10 shows
    expect(revealInLane(band, 10, 900, indent, view)).toBe(900)
    expect(revealInLane(columnSpans([100, 100, 100], 1), 2, 300, indent, view)).toBe(300)
  })

  it('brings a caption out from under the pinned caption of the grid’s own header', () => {
    // 150 px pinned, then 100 px columns; scrolled 500, column 5 (viewport 50..150) is wholly under the pinned caption
    const head = columnSpans([150, ...Array.from({ length: 20 }, () => 100)], 1)
    const left = revealInLane(head, 5, 500, 0, view)
    expect(left).toBe(400)
    expect(placeOf(head, 5, left, 0).start).toBe(head.pinnedWidth)
  })

  it('goes back to the row’s start for Home, even on a pinned column', () => {
    expect(revealInLane(band, 0, 590, indent, view)).toBe(590)
    expect(revealInLane(band, 0, 590, indent, view, true)).toBe(0)
  })
})
