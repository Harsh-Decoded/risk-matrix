import { describe, expect, it } from 'vitest'
import { Book } from '@/lib/live/book'
import { contract, news, position, state, whole } from '@/lib/live/live.fixtures'
import { positionMark } from '@/grid/schemas/clientMarks'
import { EVERYTHING, mtmBySegment, rowsWanted, type Wanted } from './rules'

function rows() {
  const book = new Book()
  book.take(whole())
  book.take(
    news({
      contracts: [contract(9, { segment: 'MCX', underlying: 8 })],
      underlyings: [{ id: 8, symbol: 'XYZ', price: null }],
      clients: [{ code: 'C2', positions: [position(9, 1, 0, 0, null)], gone: [], state: state({ funds: { ledger: 0, ad_hoc: -100 }, margin: null }) }],
    }),
  )
  return book.picture().positions
}
const keys = (wanted: Partial<Wanted>, withIdle = true) => rowsWanted(rows(), { ...EVERYTHING, ...wanted }, withIdle).map((r) => r.key)

describe('the rows of the pages of positions', () => {
  it('are all positions, and clients without any where their funds count', () => {
    expect(keys({})).toEqual(['C1|1', 'C1|2', 'C2|1', 'C2|9', 'C3|'])
    expect(keys({}, false)).not.toContain('C3|')
  })
  it('can be narrowed', () => {
    expect(keys({ client: 'C3' })).toEqual(['C3|'])
    expect(keys({ client: 'C2', underlying: 7 })).toEqual(['C2|1'])
    expect(keys({ segment: 'MCX' })).toEqual(['C2|9'])
    // bought and sold again today
    expect(keys({ openOnly: true })).toEqual(['C1|1', 'C1|2', 'C2|9'])
    expect(keys({ inBreachOnly: true })).toEqual([])
  })
  it('have an MTM for each segment, in the order of the exchanges', () => {
    expect(mtmBySegment(rows())).toEqual([
      { code: 'NSEFO', name: 'NSE F&O', mtm: 300 },
      { code: 'MCX', name: 'MCX', mtm: 0 },
    ])
  })
  it('have the mark of their client', () => {
    const marks = rows().map((r) => [r.key, positionMark(r)?.kind])
    expect(marks).toEqual([['C1|1', undefined], ['C1|2', undefined], ['C2|1', 'gap'], ['C2|9', 'gap'], ['C3|', undefined]])
  })
})
