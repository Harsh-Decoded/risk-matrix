import { describe, expect, it } from 'vitest'
import { compareValues, sortRows, WarmSorter, type SortSpec } from './sortRows'

type R = { id: string; v: number | null; s: string }
const byV = (desc = false): SortSpec<R> => ({ value: (r) => r.v, kind: 'number', desc })
const byS: SortSpec<R> = { value: (r) => r.s, kind: 'text', desc: false }

describe('sorting', () => {
  it('compares words in natural order and ignores case', () => {
    expect(compareValues('A2', 'A10', 'text')).toBeLessThan(0)
    expect(compareValues('nifty', 'NIFTY', 'text')).toBe(0)
    expect(compareValues(2, 10, 'number')).toBeLessThan(0)
  })

  it('keeps blanks last in both directions', () => {
    const rows: R[] = [
      { id: 'a', v: null, s: '' },
      { id: 'b', v: 5, s: '' },
      { id: 'c', v: -3, s: '' },
    ]
    expect(sortRows(rows, [byV()]).map((r) => r.id)).toEqual(['c', 'b', 'a'])
    expect(sortRows(rows, [byV(true)]).map((r) => r.id)).toEqual(['b', 'c', 'a'])
  })

  it('sorts by several keys, stably', () => {
    const rows: R[] = [
      { id: '1', v: 1, s: 'b' },
      { id: '2', v: 1, s: 'a' },
      { id: '3', v: 0, s: 'z' },
      { id: '4', v: 1, s: 'a' },
    ]
    expect(sortRows(rows, [byV(), byS]).map((r) => r.id)).toEqual(['3', '2', '4', '1'])
  })

  it('gives the same order from the previous order as from scratch', () => {
    let seed = 11
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647)
    const rows: R[] = Array.from({ length: 400 }, (_, i) => ({ id: `r${i}`, v: Math.round(rnd() * 50), s: `s${Math.round(rnd() * 9)}` }))
    const first = sortRows(rows, [byV(true), byS])
    // a tick: a few rows change, one goes, one arrives
    const next = first.slice(1).map((r) => (rnd() < 0.05 ? { ...r, v: Math.round(rnd() * 50) } : r))
    next.push({ id: 'new', v: 25, s: 's1' })
    const warm = sortRows(next, [byV(true), byS], { order: first.map((r) => r.id), keyOf: (r) => r.id })
    const cold = sortRows(next, [byV(true), byS])
    expect(warm.map((r) => `${r.v}|${r.s}`)).toEqual(cold.map((r) => `${r.v}|${r.s}`))
    expect(warm).toHaveLength(400)
  })

  it('keeps every row of a key two rows share, from the previous order too', () => {
    const rows: R[] = [
      { id: 'x', v: 2, s: 'a' },
      { id: 'x', v: 1, s: 'b' },
      { id: 'y', v: 3, s: 'c' },
    ]
    const sorter = new WarmSorter<R>()
    expect(sorter.sort(rows, [byV()], (r) => r.id).map((r) => r.s)).toEqual(['b', 'a', 'c'])
    // the next tick starts from that order
    expect(sorter.sort([...rows], [byV()], (r) => r.id).map((r) => r.s)).toEqual(['b', 'a', 'c'])
  })

  it('leaves the rows as they are with no sort', () => {
    const rows: R[] = [
      { id: 'b', v: 2, s: '' },
      { id: 'a', v: 1, s: '' },
    ]
    expect(sortRows(rows, []).map((r) => r.id)).toEqual(['b', 'a'])
  })
})
