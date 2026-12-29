import { describe, expect, it } from 'vitest'
import type { BandItem } from './bands'
import { headHeightFor, lineHeightFor, lineHeights, phoneSizes, wideSizes } from './sizes'

describe('line heights', () => {
  it('keeps the row sizes at 12 px text and grows them with the text size and scale', () => {
    expect([22, 28, 34].map((b) => lineHeightFor(b, 12))).toEqual([22, 28, 34])
    expect(lineHeightFor(22, 16)).toBe(29)
    // 16 px text at a 125 % scale
    expect(lineHeightFor(22, 20)).toBe(37)
    // smaller text eases the line down a little, never below 16 px
    expect(lineHeightFor(22, 11)).toBe(20)
    expect(lineHeightFor(16, 8)).toBe(16)
  })

  it('gives the header a line a little taller than a data line', () => {
    expect(headHeightFor(22)).toBe(28)
    expect(headHeightFor(37)).toBe(43)
  })
})

describe('line heights on a phone', () => {
  it('hold their lines of text at every size, and a finger', () => {
    expect(phoneSizes(16, 1)).toMatchObject({ head: 44, foot: 48, rows: [48] })
    // 11 px text: the least a finger finds
    expect(phoneSizes(11, 1)).toMatchObject({ head: 36, foot: 36, rows: [36] })
  })

  it('give the rows of every table two lines: a second pinned name has a cell of its own, not a third line', () => {
    expect(phoneSizes(12, 3)).toMatchObject({ head: 36, foot: 38, rows: [38, 38, 38] })
  })
})

describe('the lines of an open sub-table', () => {
  const row = (key: string, depth: number, band: number): BandItem<string> => ({ kind: 'row', key, table: depth, depth, band, row: key, open: false, canOpen: false })
  const table = (rows: string[]): BandItem<string>[] => [
    row('a', 0, -1),
    { kind: 'title', key: 't', table: 1, depth: 1, band: 1, owner: 0, end: 3 + rows.length, text: '' },
    { kind: 'head', key: 'h', table: 1, depth: 1, band: 1 },
    ...rows.map((r) => row(r, 1, 1)),
    { kind: 'foot', key: 'f', table: 1, depth: 1, band: 1, rows },
  ]

  it('are all as tall as a row on a wide screen, with the box’s gap above and below', () => {
    expect(lineHeights(table(['x']), wideSizes(22, 2), 0)).toEqual([22, 22, 28, 22, 22])
    expect(lineHeights(table(['x']), wideSizes(22, 2), 6)).toEqual([22, 28, 28, 22, 28])
  })

  it('leave out the title on a phone, and the totals of a single row', () => {
    const s = phoneSizes(12, 2)
    expect(lineHeights(table(['x', 'y']), s, 0)).toEqual([38, 0, 36, 38, 38, 38])
    expect(lineHeights(table(['x']), s, 6)).toEqual([38, 6, 36, 38, 6])
  })
})
