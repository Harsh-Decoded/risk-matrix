import { describe, expect, it } from 'vitest'
import { drawnLines } from './drawnLines'

const span = (first: number, last: number) => ({ first, last })

describe('drawnLines', () => {
  it('draws the spare lines on both sides while the list rests', () => {
    expect(drawnLines(span(100, 120), span(100, 120), 1000, 10)).toEqual(span(90, 130))
  })

  it('keeps to the lines there are', () => {
    expect(drawnLines(span(0, 5), span(0, 5), 8, 10)).toEqual(span(0, 7))
    expect(drawnLines(span(3, 7), span(3, 7), 8, 10)).toEqual(span(0, 7))
  })

  it('adds nothing in the frame of a short scroll: the spare lines already cover it', () => {
    expect(drawnLines(span(104, 124), span(100, 120), 1000, 10)).toEqual(span(90, 130))
  })

  it('draws the rest of the window in the frame of a longer scroll, and only that', () => {
    expect(drawnLines(span(115, 135), span(100, 120), 1000, 10)).toEqual(span(95, 135))
    expect(drawnLines(span(85, 105), span(100, 120), 1000, 10)).toEqual(span(85, 125))
  })

  it('starts a jump with the window alone', () => {
    expect(drawnLines(span(500, 520), span(100, 120), 1000, 10)).toEqual(span(500, 520))
    expect(drawnLines(span(0, 20), span(500, 520), 1000, 10)).toEqual(span(0, 20))
  })

  it('does not pile up lines behind a scroll the background draw cannot follow', () => {
    // the window has moved on by its own height again and again: what is left behind stays within twice the spare
    const { first, last } = drawnLines(span(129, 160), span(100, 120), 1000, 10)
    expect(first).toBe(109)
    expect(last).toBe(160)
  })

  it('has nothing to draw for an empty list', () => {
    expect(drawnLines(span(0, -1), span(0, -1), 0, 10)).toEqual(span(0, -1))
  })
})
