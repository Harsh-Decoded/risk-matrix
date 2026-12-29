import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { resolveColumns } from './columns'
import { rowCellOf, shownValue } from './rowCell'

type P = { client: string; symbol: string; seg: string; name: string; margin: number; own: number | null; util: number; segMargin: number; undMargin: number; ownAt: string | null; stub?: boolean }
const schema: GridColumn<P>[] = [
  { id: 'name', header: 'Name', entity: true, value: (r) => r.name },
  { id: 'margin', header: 'Margin', kind: 'number', money: true, entity: true, ownValue: (r) => r.own, value: (r) => r.margin },
  { id: 'peak_at', header: 'Peak time', entity: true, ownValue: (r) => r.ownAt, value: () => '17:28:35 IST' },
  { id: 'util', header: 'Utilisation', kind: 'number', entity: true, value: (r) => r.util },
  { id: 'seg_at', header: 'NSE F&O peak time', entity: true, entityPart: (r) => r.seg, value: () => '15:30:00 IST' },
  { id: 'und', header: 'Underlying margin', kind: 'number', money: true, unitOf: (r) => `${r.client}|${r.symbol}`, value: (r) => r.undMargin },
  { id: 'mtm', header: 'MTM', kind: 'number', value: () => 350 },
]
const cols = resolveColumns(schema, {})
const col = (id: string) => cols.find((c) => c.id === id)!
const leg: P = { client: 'C608', symbol: 'BSE', seg: 'NSEFO', name: 'BHAVIN BIPIN DOSHI', margin: 3427970, own: 170277, util: 80, segMargin: 3427970, undMargin: 238388, ownAt: '17:28:35 IST' }
const stub: P = { ...leg, symbol: '', stub: true }
const under = rowCellOf<P>(true, (r) => !!r.stub)
const shown = (id: string, r: P = leg) => shownValue(col(id), r, under)

describe('a position row’s cells under levels', () => {
  it('shows the position’s own margin and peak time in the client’s columns', () => {
    expect(shown('margin')).toBe(170277)
    expect(shown('peak_at')).toBe('17:28:35 IST')
  })

  it('leaves blank the client’s other figures, a part’s figures and a unit’s figures', () => {
    expect([shown('util'), shown('seg_at'), shown('und')]).toEqual([null, null, null])
  })

  it('keeps the words that name the client and the row’s own figures', () => {
    expect([shown('name'), shown('mtm')]).toEqual(['BHAVIN BIPIN DOSHI', 350])
  })

  it('shows the client’s own on a row that only carries its client', () => {
    expect([shown('margin', stub), shown('util', stub)]).toEqual([3427970, 80])
  })

  it('shows every row’s own values without levels', () => {
    expect(rowCellOf<P>(false)).toBeUndefined()
    expect([shownValue(col('margin'), leg, undefined), shownValue(col('und'), leg, undefined)]).toEqual([3427970, 238388])
  })
})
