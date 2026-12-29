import { describe, expect, it } from 'vitest'
import { firstCursor, moveCursor, type Move, type NavLine } from './navigate'

// a row, a sub-table (title, header, 2 rows, totals), another row, then a band to the end (its totals last)
const lines: NavLine[] = [
  { key: 'C1', table: 0, kind: 'row' },
  { key: 't', table: 1, kind: 'title' },
  { key: 'h', table: 1, kind: 'head' },
  { key: 'a', table: 1, kind: 'row' },
  { key: 'b', table: 1, kind: 'row' },
  { key: 'f', table: 1, kind: 'foot' },
  { key: 'C2', table: 0, kind: 'row' },
  { key: 't2', table: 1, kind: 'title' },
  { key: 'h2', table: 1, kind: 'head' },
  { key: 'c', table: 1, kind: 'row' },
  { key: 'f2', table: 1, kind: 'foot' },
]
const index = (k: string) => lines.findIndex((l) => l.key === k)
const cols = (t: number) => (t === 0 ? ['key', 'mtm', 'margin'] : ['key', 'lots', 'mtm', 'delta'])
const go = (cur: { key: string; col: string }, m: Move) => moveCursor(lines, index, cols, cur, m, 3)

describe('Home, End, Ctrl Home, Ctrl End', () => {
  it('go to the line’s first and last column', () => {
    expect(go({ key: 'a', col: 'mtm' }, 'home')).toEqual({ key: 'a', col: 'key' })
    expect(go({ key: 'a', col: 'lots' }, 'end')).toEqual({ key: 'a', col: 'delta' })
  })

  it('Ctrl Home goes to the first cell, from any column of any table', () => {
    expect(go({ key: 'C2', col: 'margin' }, 'top')).toEqual({ key: 'C1', col: 'key' })
    expect(go({ key: 'b', col: 'delta' }, 'top')).toEqual({ key: 'C1', col: 'key' })
  })

  it('Ctrl End goes to the last cell: the last line that takes the cursor, its table’s last column', () => {
    expect(go({ key: 'C1', col: 'key' }, 'bottom')).toEqual({ key: 'c', col: 'delta' })
    expect(go({ key: 'c', col: 'lots' }, 'bottom')).toEqual({ key: 'c', col: 'delta' })
  })
})

describe('arrows over a sub-table', () => {
  // a row, a sub-table (title, header, 2 rows, totals), another row
  const short: NavLine[] = [
    { key: 'C1', table: 0, kind: 'row' },
    { key: 't', table: 1, kind: 'title' },
    { key: 'h', table: 1, kind: 'head' },
    { key: 'a', table: 1, kind: 'row' },
    { key: 'b', table: 1, kind: 'row' },
    { key: 'f', table: 1, kind: 'foot' },
    { key: 'C2', table: 0, kind: 'row' },
  ]
  const at = (k: string) => short.findIndex((l) => l.key === k)
  const cols3 = (t: number) => (t === 0 ? ['key', 'mtm', 'margin'] : ['key', 'lots', 'mtm'])
  const step = (cur: { key: string; col: string } | null, m: Move) => moveCursor(short, at, cols3, cur, m, 3)

  it('starts on the first line and column', () => {
    expect(firstCursor(short, cols3)).toEqual({ key: 'C1', col: 'key' })
    expect(step(null, 'down')).toEqual({ key: 'C1', col: 'key' })
  })

  it('steps over a sub-table’s title, header and totals, keeping the column where the table has it', () => {
    expect(step({ key: 'C1', col: 'mtm' }, 'down')).toEqual({ key: 'a', col: 'mtm' })
    expect(step({ key: 'b', col: 'mtm' }, 'down')).toEqual({ key: 'C2', col: 'mtm' })
    // a column the other table lacks: the same place
    expect(step({ key: 'C1', col: 'margin' }, 'down')).toEqual({ key: 'a', col: 'mtm' })
    expect(step({ key: 'a', col: 'lots' }, 'up')).toEqual({ key: 'C1', col: 'mtm' })
  })

  it('stays at the ends and moves across columns', () => {
    expect(step({ key: 'C1', col: 'key' }, 'up')).toEqual({ key: 'C1', col: 'key' })
    expect(step({ key: 'C2', col: 'key' }, 'down')).toEqual({ key: 'C2', col: 'key' })
    expect(step({ key: 'C1', col: 'key' }, 'right')).toEqual({ key: 'C1', col: 'mtm' })
    expect(step({ key: 'C1', col: 'key' }, 'end')).toEqual({ key: 'C1', col: 'margin' })
    expect(step({ key: 'C1', col: 'mtm' }, 'bottom')).toEqual({ key: 'C2', col: 'margin' })
    expect(step({ key: 'C2', col: 'mtm' }, 'pageUp')).toEqual({ key: 'a', col: 'mtm' })
  })
})
