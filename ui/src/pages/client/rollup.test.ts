import { describe, expect, it } from 'vitest'
import { Book } from '@/lib/live/book'
import { news, whole } from '@/lib/live/live.fixtures'
import { byUnderlying, choices, longSide, shortSide } from './rollup'

const book = new Book()
book.take(whole())
book.take(news({ clients: [{ code: 'C1', positions: [[2, -50, 0, 10, null, true, null, null]], gone: [], state: null }] }))
const own = book.picture().positions.filter((r) => r.client.code === 'C1')

describe('one client’s positions put together', () => {
  it('has one line for each underlying, and says how many positions have no Greeks', () => {
    expect(byUnderlying(own)).toMatchObject([{ symbol: 'ABC', price: 101.5, calls: 150, puts: 0, futures: -60, shares: 0, mtm: 500, delta: 1, withoutGreeks: 1, margin: null }])
  })
  it('splits a position into its long and its short side', () => {
    expect(own.map((r) => [longSide(r), shortSide(r)])).toEqual([
      [150, 0],
      [0, 60],
    ])
  })
  it('offers the underlyings and expiries that there are', () => {
    expect(choices(own)).toEqual({ underlyings: [{ id: 7, symbol: 'ABC' }], expiries: ['2026-12-29'] })
  })
})
