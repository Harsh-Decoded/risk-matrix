import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import type { LevelRow } from './levels'
import { sameValueOf } from './sameValue'
import { sameUnitCounts, unitCountsOf } from './unitCounts'

type R = { client: string; symbol: string; seg: string; undMargin: number }
const unit = (r: R) => `${r.client}|${r.symbol}`
const undMargin: GridColumn<R> = { id: 'und_margin', header: 'Underlying margin', kind: 'number', unitOf: unit, value: (r) => r.undMargin }
const rows: R[] = [
  { client: 'A', symbol: 'BSE', seg: 'FO', undMargin: 238388 },
  { client: 'A', symbol: 'BSE', seg: 'FO', undMargin: 238388 },
  { client: 'A', symbol: 'SBIN', seg: 'FO', undMargin: 90000 },
  { client: 'A', symbol: 'SBIN', seg: 'CM', undMargin: 90000 },
]
const group = (of: R[]): LevelRow<R> => ({ key: 'k', value: 'v', path: [], count: of.length, marks: {}, sums: {}, rows: of })

describe('a unit’s figure on a level line', () => {
  const value = sameValueOf<R>(undefined, unitCountsOf(rows, [unit]))

  it('shows on a line that holds every row of one unit', () => {
    expect(value(group(rows.slice(0, 2)), undMargin)).toBe(238388)
  })

  it('stays blank on a line that holds part of a unit, even when its rows agree', () => {
    expect(value(group(rows.slice(2, 3)), undMargin)).toBeNull()
  })

  it('stays blank on a line that holds several units', () => {
    expect(value(group(rows), undMargin)).toBeNull()
  })
})

describe('rows per unit', () => {
  it('counts each unit’s rows, leaving out rows that only carry their client', () => {
    const counts = unitCountsOf([...rows, { client: 'B', symbol: '', seg: '', undMargin: 0 }], [unit], (r) => r.symbol === '')
    expect([...counts.get(unit)!]).toEqual([
      ['A|BSE', 2],
      ['A|SBIN', 2],
    ])
  })

  it('is the same after a tick that only moved figures, not after a row came or went', () => {
    const now = unitCountsOf(rows, [unit])
    expect(sameUnitCounts(now, unitCountsOf(rows.map((r) => ({ ...r, undMargin: 1 })), [unit]))).toBe(true)
    expect(sameUnitCounts(now, unitCountsOf(rows.slice(1), [unit]))).toBe(false)
  })
})
