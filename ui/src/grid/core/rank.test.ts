import { describe, expect, it } from 'vitest'
import { keepRanked, readCount } from './rank'

const rows = [
  { id: 'a', v: 5 },
  { id: 'b', v: -3 },
  { id: 'c', v: null },
  { id: 'd', v: 9 },
  { id: 'e', v: 5 },
  { id: 'f', v: 0 },
]
const value = (r: (typeof rows)[number]) => r.v

describe('top and bottom N', () => {
  it('keeps the N largest or smallest figures in the lines’ own order', () => {
    expect(keepRanked(rows, value, 'top', 1).map((r) => r.id)).toEqual(['d'])
    expect(keepRanked(rows, value, 'bottom', 2).map((r) => r.id)).toEqual(['b', 'f'])
  })

  it('keeps ties at the edge and never counts a line without a figure', () => {
    expect(keepRanked(rows, value, 'top', 2).map((r) => r.id)).toEqual(['a', 'd', 'e'])
    expect(keepRanked(rows, value, 'top', 50).map((r) => r.id)).toEqual(['a', 'b', 'd', 'e', 'f'])
  })

  it('keeps nothing for no count or no figures', () => {
    expect(keepRanked(rows, value, 'top', 0)).toEqual([])
    expect(keepRanked([{ id: 'x', v: null }], value, 'top', 3)).toEqual([])
  })

  it('reads the Top / Bottom N box: an emptied box is no count, never 1', () => {
    expect(['', '  ', 'abc'].map(readCount)).toEqual([undefined, undefined, undefined])
    expect(['25', '2.6', '0', '-4', '1,0'].map(readCount)).toEqual([25, 3, 1, 1, undefined])
  })
})
