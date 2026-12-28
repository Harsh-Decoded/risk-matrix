import { describe, expect, it } from 'vitest'
import type { BandItem } from './bands'
import { offsetsOf } from './offsets'
import { stuckBand } from './stuckBand'

// F (its clients A, B), G: A holds three rows. Rows are 10 px, headers 10 px; titles 10 px, or 0 on a phone
const row = (key: string, depth: number, band: number): BandItem<string> => ({ kind: 'row', key, table: depth, depth, band, row: key, open: false, canOpen: false })
const items: BandItem<string>[] = [
  row('F', 0, -1),
  { kind: 'title', key: 'F/t', table: 1, depth: 1, band: 1, owner: 0, end: 12, text: '' },
  { kind: 'head', key: 'F/h', table: 1, depth: 1, band: 1 },
  row('A', 1, 1),
  { kind: 'title', key: 'A/t', table: 2, depth: 2, band: 4, owner: 3, end: 9, text: '' },
  { kind: 'head', key: 'A/h', table: 2, depth: 2, band: 4 },
  row('a1', 2, 4),
  row('a2', 2, 4),
  row('a3', 2, 4),
  { kind: 'foot', key: 'A/f', table: 2, depth: 2, band: 4, rows: ['a1', 'a2', 'a3'] },
  row('B', 1, 1),
  row('C', 1, 1),
  { kind: 'foot', key: 'F/f', table: 1, depth: 1, band: 1, rows: ['A', 'B', 'C'] },
  row('G', 0, -1),
  row('H', 0, -1),
  row('I', 0, -1),
]

describe('the sub-table named at the top', () => {
  const at = (title: number) => {
    const offsets = offsetsOf(items.map((it) => (it.kind === 'title' ? title : 10)))
    return (top: number) => {
      const s = stuckBand(items, offsets, top, title, 10)
      const it = s && items[s.band]
      return s && it ? `${it.key} ${s.shown}` : null
    }
  }

  it('is the first visible row’s, from the moment its own header would leave', () => {
    const on = at(0)
    // F, F's header at 10, A at 20, A's header at 30, its rows from 40
    expect(on(0)).toBeNull()
    expect(on(10)).toBeNull()
    expect(on(11)).toBe('F/t 10')
    expect(on(20)).toBe('F/t 10')
  })

  it('gives way to a deeper table’s header coming up over it', () => {
    const on = at(0)
    expect(on(22)).toBe('F/t 8')
    expect(on(29)).toBe('F/t 1')
    // its own header stands exactly where the one at the top was
    expect(on(30)).toBe('F/t 0')
    expect(on(31)).toBe('A/t 10')
  })

  it('goes back to the table above as soon as its first row shows below', () => {
    const on = at(0)
    // A's totals at 70 end at 80, where B starts
    expect(on(69)).toBe('A/t 10')
    expect(on(70)).toBe('F/t 10')
    // F's totals end at 110: the top table's rows need no other captions than the grid's own
    expect(on(99)).toBe('F/t 10')
    expect(on(100)).toBeNull()
  })

  it('counts the title where it has a line of its own', () => {
    const on = at(10)
    // F, F's title at 10 and header at 20, A at 30, A's title at 40
    expect(on(10)).toBeNull()
    expect(on(11)).toBe('F/t 20')
    expect(on(25)).toBe('F/t 15')
    expect(on(40)).toBe('F/t 0')
    expect(on(41)).toBe('A/t 20')
  })

  it('is none for an empty list', () => {
    expect(stuckBand([], offsetsOf([]), 0, 10, 10)).toBeNull()
  })
})
