import { describe, expect, it, vi } from 'vitest'
import { dayTrades, orderSystems } from '@/lib/server/samples.gen'
import type { DayTrades } from '@/lib/server/types'
import { linesLeftOut, NO_TRADES, readOn, sourceState, sumsOf, withNews } from './rules'

const [trade] = dayTrades.trades
const whole: DayTrades = {
  ...dayTrades,
  gone: [],
  trades: [
    { ...trade!, id: 1, client: 'C1', quantity: 2, price: '100.5' },
    { ...trade!, id: 2, client: null, trade_id: 'X', side: 'Sell', quantity: 1, price: '100', source: 'Another', at: null },
  ],
}
const news = (more: Partial<DayTrades>): DayTrades => ({ ...whole, is_start: false, contracts: [], trades: [], gone: [], last: 12, ...more })
const start = withNews(NO_TRADES, whole)

describe('the list of trades', () => {
  it('has the value in rupees, or none when the price is in another currency', () => {
    expect(start.rows.map((r) => [r.time, r.value])).toEqual([['05:30:00', 201], [null, 100]])
    const contracts = whole.contracts.map((c) => ({ ...c, rupees_per_point: null }))
    expect(withNews(NO_TRADES, { ...whole, contracts }).rows[0]?.value).toBeNull()
  })
  it('takes what is new and drops what no longer counts', () => {
    const next = withNews(start, news({ trades: [{ ...trade!, id: 3 }], gone: [1] }))
    expect([next.last, next.rows.map((r) => r.id)]).toEqual([12, [2, 3]])
    expect(next.rows[0]).toBe(start.rows[1])
    const corrected = withNews(start, news({ trades: [{ ...whole.trades[0]!, client: 'C2' }] }))
    expect(corrected.rows.map((r) => r.client)).toEqual([null, 'C2'])
  })
  it('stays the same array when nothing changed', () => {
    expect(withNews(start, news({})).rows).toBe(start.rows)
  })
  it('begins again when the server says so', () => {
    expect(withNews(start, { ...whole, trades: [] }).rows).toEqual([])
  })
  it('asks until everything has come', async () => {
    const ask = vi.fn<(path: string) => Promise<DayTrades>>()
    ask.mockResolvedValueOnce({ ...whole, has_more: true, last: 2 }).mockResolvedValueOnce(news({ trades: [{ ...trade!, id: 3 }] }))
    const list = await readOn(NO_TRADES, ask)
    expect(ask.mock.calls).toEqual([['/api/trades?list=&after=0'], ['/api/trades?list=a1&after=2']])
    expect([list.rows.length, list.last]).toEqual([3, 12])
  })
  it('is added up for all, each order system and nobody', () => {
    const { all, sources, nobody } = sumsOf(start.rows)
    expect(all).toEqual({ trades: 2, bought: 201, sold: 100, clients: 2 })
    expect(sources.map(([name, sum]) => [name, sum.trades])).toEqual([['Another', 1], ['One', 1]])
    expect(nobody).toEqual({ trades: 1, bought: 0, sold: 100, clients: 1 })
  })
})

describe('an order system', () => {
  it('says the worst first', () => {
    const [source] = orderSystems.sources
    const fine = { ...source!, problem: null, waiting: 0, left_out: 0 }
    const states = [source!, { ...fine, file: null }, { ...fine, waiting: 1 }, fine].map((s) => sourceState(s).name)
    expect(states).toEqual(['Cannot be read', 'No file yet', 'Lines left out', 'All read'])
    expect(linesLeftOut([source!, fine])).toBe(2)
  })
})
