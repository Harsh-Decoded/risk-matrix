import { describe, expect, it } from 'vitest'
import type { QuoteLine } from '@/lib/server/types'
import { change, changePercent, rowsOf } from './rules'

const watched = (id: number) => ({ id, name: `Contract ${id}`, segment: 'NSEFO' })
const quote = (contract: number, more: Partial<QuoteLine> = {}): QuoteLine => ({
  contract,
  last: '102.5',
  traded_today: true,
  traded_at: '2026-12-29T05:00:00Z',
  previous: '100',
  official_close: null,
  underlying: null,
  greeks: null,
  no_greeks: null,
  ...more,
})
const only = (more: Partial<QuoteLine>) => rowsOf([watched(1)], [quote(1, more)], true)[0]!

describe('the lines of a list', () => {
  it('stand as in the list, also without a price', () => {
    const rows = rowsOf([watched(3), watched(1)], [quote(1)], true)
    expect(rows.map((r) => [r.id, r.quote?.last ?? null, r.note])).toEqual([
      [3, null, 'Not among the contracts of the day'],
      [1, '102.5', null],
    ])
  })
  it('do not say that a contract is gone before the first answer', () => {
    expect(rowsOf([watched(3)], [], false)[0]?.note).toBeNull()
  })
  it('say why a figure is missing', () => {
    expect([only({ last: null }).note, only({ traded_today: false }).note, only({ no_greeks: 'No price' }).note]).toEqual(['Not traded yet', 'Not traded today', 'No price'])
  })
})

describe('the change', () => {
  it('counts from the price of the day before', () => {
    expect([change(only({})), changePercent(only({}))]).toEqual([2.5, 2.5])
  })
  it('is unknown without a trade of today or a price before', () => {
    expect([change(only({ traded_today: false })), change(only({ previous: null })), changePercent(only({ previous: '0' }))]).toEqual([null, null, null])
  })
})
