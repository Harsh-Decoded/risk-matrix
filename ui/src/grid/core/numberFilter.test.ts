import { describe, expect, it } from 'vitest'
import { compileFilter, type Group } from '@/lib/filters'
import { hasParts, numberParts, setNumberParts, NO_PARTS } from './numberFilter'

const EMPTY: Group = { join: 'and', items: [] }
const keepOf = (g: Group) => {
  const pred = compileFilter(g, () => 'number', '2026-12-11')
  return (mtm: number) => pred((f) => (f === 'mtm' ? mtm : undefined))
}

describe('number filter parts', () => {
  it('writes a quick pick, a range and more conditions as conditions on the column, and reads them back', () => {
    const g = setNumberParts(EMPTY, 'mtm', {
      pick: 'gains',
      from: 100,
      to: 5000,
      extras: [
        { field: 'mtm', op: 'ne', value: 250 },
        { field: 'mtm', op: 'lt', value: 4000 },
      ],
      join: 'or',
    })
    expect(g.items).toHaveLength(1)
    expect(numberParts(g, 'mtm')).toEqual({
      pick: 'gains',
      from: 100,
      to: 5000,
      extras: [
        { field: 'mtm', op: 'ne', value: 250 },
        { field: 'mtm', op: 'lt', value: 4000 },
      ],
      join: 'or',
      read: true,
    })
    const keep = keepOf(g)
    expect([50, 150, 250, 4500, 6000, -10].map(keep)).toEqual([false, true, true, true, false, false])
  })

  it('keeps one condition bare, an open-ended range as at least / at most, and other columns as they were', () => {
    const other: Group = { join: 'and', items: [{ field: 'client', op: 'in', values: ['C1'] }] }
    const g = setNumberParts(other, 'mtm', { ...NO_PARTS, from: -500 })
    expect(g.items).toEqual([
      { field: 'client', op: 'in', values: ['C1'] },
      { field: 'mtm', op: 'ge', value: -500 },
    ])
    expect(numberParts(g, 'mtm')).toEqual({ from: -500, extras: [], join: 'and', read: true })
    // a pick on its own is a plain condition: losses = less than 0
    expect(setNumberParts(EMPTY, 'mtm', { ...NO_PARTS, pick: 'losses' }).items).toEqual([{ field: 'mtm', op: 'lt', value: 0 }])
  })

  it('removes the column’s conditions when nothing is set, and leaves its value list alone', () => {
    const g: Group = {
      join: 'and',
      items: [
        { field: 'mtm', op: 'gt', value: 0 },
        { field: 'mtm', op: 'in', values: [5] },
      ],
    }
    const cleared = setNumberParts(g, 'mtm', NO_PARTS)
    expect(cleared.items).toEqual([{ field: 'mtm', op: 'in', values: [5] }])
    expect(hasParts(numberParts(cleared, 'mtm'))).toBe(false)
  })

  it('reads conditions typed elsewhere into the same parts', () => {
    const g: Group = { join: 'and', items: [{ field: 'mtm', op: 'between', value: '10', value2: 20 }, { field: 'mtm', op: 'gt', value: 7 }] }
    expect(numberParts(g, 'mtm')).toEqual({ from: 10, to: 20, extras: [{ field: 'mtm', op: 'gt', value: 7 }], join: 'and', read: true })
  })

  describe('a filter written in the filter editor', () => {
    it('reads "any of" at the root as two more conditions: the column shows as filtered, and a pick keeps them', () => {
      const g: Group = {
        join: 'or',
        items: [
          { field: 'mtm', op: 'gt', value: 100000 },
          { field: 'mtm', op: 'lt', value: -100000 },
        ],
      }
      const parts = numberParts(g, 'mtm')
      expect(parts).toMatchObject({ extras: g.items, join: 'or' })
      expect(hasParts(parts)).toBe(true)
      const losses = keepOf(setNumberParts(g, 'mtm', { ...parts, pick: 'losses' }))
      expect([-200000, -50, 200000].map(losses)).toEqual([true, false, false])
    })

    it('leaves what the parts cannot show in the filter: a second "any of", a third condition, a root of three', () => {
      const anyOf = (n: number): Group => ({
        join: 'or',
        items: [
          { field: 'mtm', op: 'gt', value: n },
          { field: 'mtm', op: 'lt', value: -n },
        ],
      })
      const two: Group = { join: 'and', items: [anyOf(100), anyOf(5000)] }
      const parts = numberParts(two, 'mtm')
      expect(parts).toMatchObject({ extras: anyOf(100).items, join: 'or', unshown: 2 })
      const after = setNumberParts(two, 'mtm', { ...parts, from: -1_000_000 })
      expect([200, 6000, -6000].map(keepOf(after))).toEqual([false, true, true])

      const three: Group = {
        join: 'and',
        items: [
          { field: 'mtm', op: 'ne', value: 50 },
          { field: 'mtm', op: 'gt', value: 7 },
          { field: 'mtm', op: 'lt', value: 1000 },
        ],
      }
      const p3 = numberParts(three, 'mtm')
      expect(p3).toMatchObject({ extras: three.items.slice(0, 2), unshown: 1 })
      expect([2000, 500, 50].map(keepOf(setNumberParts(three, 'mtm', { ...p3, pick: 'gains' })))).toEqual([false, true, false])

      const wide: Group = { join: 'or', items: [...anyOf(100).items, { field: 'mtm', op: 'eq', value: 7 }] }
      const pw = numberParts(wide, 'mtm')
      expect(pw).toMatchObject({ extras: [], unshown: 3 })
      // shown as filtered, so Clear filter can take it away
      expect(hasParts(pw)).toBe(true)
      expect([7, 50, 5000].map(keepOf(setNumberParts(wide, 'mtm', { ...pw, pick: 'nonzero' })))).toEqual([true, false, true])
      expect(setNumberParts(wide, 'mtm', NO_PARTS).items).toEqual([])
    })

    it('never turns "at least" and "at most" that keep nothing into a range', () => {
      const g: Group = {
        join: 'and',
        items: [
          { field: 'mtm', op: 'ge', value: 10 },
          { field: 'mtm', op: 'le', value: 5 },
        ],
      }
      const parts = numberParts(g, 'mtm')
      expect(parts).toMatchObject({ from: 10, extras: [{ field: 'mtm', op: 'le', value: 5 }] })
      expect(parts.to).toBeUndefined()
      expect([7, 3, 12].map(keepOf(setNumberParts(g, 'mtm', parts)))).toEqual([false, false, false])
    })

    it('writes the parts where the items they replace stood, and Clear filter takes every condition of the column', () => {
      const g: Group = {
        join: 'and',
        items: [
          { field: 'mtm', op: 'ge', value: 10 },
          { field: 'client', op: 'in', values: ['C1'] },
          { join: 'or', items: [{ field: 'mtm', op: 'gt', value: 1 }, { field: 'mtm', op: 'lt', value: -1 }, { field: 'mtm', op: 'eq', value: 9 }] },
        ],
      }
      const after = setNumberParts(g, 'mtm', { ...numberParts(g, 'mtm'), pick: 'gains' })
      expect(after.items[0]).toEqual({
        join: 'and',
        items: [
          { field: 'mtm', op: 'gt', value: 0 },
          { field: 'mtm', op: 'ge', value: 10 },
        ],
      })
      expect(after.items.slice(1)).toEqual(g.items.slice(1))
      expect(setNumberParts(after, 'mtm', NO_PARTS).items).toEqual([{ field: 'client', op: 'in', values: ['C1'] }])
    })
  })
})
