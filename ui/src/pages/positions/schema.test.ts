import { describe, expect, it } from 'vitest'
import { Book } from '@/lib/live/book'
import { margin, news, state, whole } from '@/lib/live/live.fixtures'
import { allSchema, portfolioSchema } from './schema'

const peak = { margin: 95_000_00, at: 0, complete: true }
const book = new Book()
book.take(whole())
book.take(
  news({
    clients: [
      {
        code: 'C1',
        positions: [],
        gone: [],
        state: state({
          broker_account: 'A1',
          margin: margin({
            peak,
            segments: [{ segment: 'NSEFO', parts: null, peak }],
            underlyings: [{ segment: 'NSEFO', underlying: 7, margin: 70_000_00, saved: 5_000_00 }],
            alone: [{ contract: 1, margin: 40_000_00 }, { contract: 2, margin: null }],
          }),
        }),
      },
    ],
  }),
)
const row = (key: string) => book.picture().positions.find((r) => r.key === key)!
const value = (id: string, key: string) => portfolioSchema.find((c) => c.id === id)?.value?.(row(key))

describe('the columns of the pages of positions', () => {
  it('are the same on both pages, each with a name of its own', () => {
    const ids = (schema: typeof allSchema) => schema.map((c) => c.id).sort()
    expect(ids(allSchema)).toEqual(ids(portfolioSchema))
    expect(new Set(allSchema.map((c) => c.id)).size).toBe(allSchema.length)
    expect(new Set(allSchema.map((c) => c.header)).size).toBe(allSchema.length)
  })
  it('read every row, also one that only stands for a client', () => {
    for (const column of allSchema) for (const r of book.picture().positions) expect(column.value?.(r)).not.toBeUndefined()
    expect([value('net', 'C3|'), value('mtm', 'C3|'), value('funds', 'C3|')]).toEqual([null, null, 100_000])
  })
  it('have the margin of the client, of the underlying and of the position alone', () => {
    expect(['margin', 'underlying_margin', 'hedge', 'alone', 'peak', 'nsefo_peak'].map((id) => value(id, 'C1|1'))).toEqual([90_000, 70_000, 5_000, 40_000, 95_000, 95_000])
    expect(value('alone', 'C1|2')).toBeNull()
    expect(value('mcx_peak', 'C1|1')).toBeNull()
  })
  it('show an amount of trades only when there were any', () => {
    expect([value('buy_value', 'C1|1'), value('buy_value', 'C1|2')]).toEqual([0, null])
  })
})
