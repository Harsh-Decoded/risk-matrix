import { expect, it } from 'vitest'
import { Book } from './book'
import { contract, news, position, state, whole } from './live.fixtures'
import { mtmBySegment } from './sums'

it('the MTM of each segment stands in the order of the exchanges, and says what it is without', () => {
  const book = new Book()
  book.take(whole())
  book.take(
    news({
      contracts: [contract(9, { segment: 'MCX', underlying: 8 })],
      underlyings: [{ id: 8, symbol: 'XYZ', price: null }],
      clients: [{ code: 'C2', positions: [position(9, 1, 0, 0, null), position(2, 1, 0, 0, null)], gone: [], state: state() }],
    }),
  )
  expect(mtmBySegment(book.picture().positions)).toEqual([
    { code: 'NSEFO', name: 'NSE F&O', mtm: 300, unknown: 1 },
    { code: 'MCX', name: 'MCX', mtm: null, unknown: 1 },
  ])
})
