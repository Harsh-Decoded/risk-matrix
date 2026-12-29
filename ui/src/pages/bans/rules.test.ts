import { describe, expect, it } from 'vitest'
import { bans } from '@/lib/server/samples.gen'
import type { Underlying } from '@/lib/server/types'
import { canBeBanned, doubtOf, ownBans, rowsOf, stateOf } from './rules'

const [one, two] = bans.stocks[0]!.holders
const holder = { ...one!, over: 0, changed_side: false, estimated: 0, unknown: 0 }

describe('banned stocks', () => {
  it('have a row for each holder, and one when nobody holds them', () => {
    const rows = rowsOf([{ symbol: 'ONE', is_own: false, holders: [one!, holder, two!] }, { symbol: 'TWO', is_own: true, holders: [] }])
    expect(rows.map((r) => [r.symbol, r.holder?.who ?? null, stateOf(r)])).toEqual([
      ['ONE', 'C001', 'over'],
      ['ONE', 'C001', 'held'],
      ['ONE', 'B01', 'over'],
      ['TWO', null, 'free'],
    ])
  })
  it('say what is uncertain about a figure', () => {
    expect([doubtOf(null), doubtOf(holder)]).toEqual([null, null])
    expect(doubtOf({ ...holder, unknown: 2, estimated: 1 })).toBe('2 contracts without a delta left out. 1 contract with our own delta')
    expect(doubtOf({ ...holder, changed_side: true })).toBe('Changed sides, so all of it is too much')
  })
})

describe('the bans of the desk', () => {
  it('know their holders once they count', () => {
    expect(ownBans(['ONE', 'NEW'], bans.stocks)).toEqual([
      { symbol: 'ONE', holders: 2 },
      { symbol: 'NEW', holders: null },
    ])
  })
  it('are for stocks with futures and options at NSE, once each', () => {
    const under = (symbol: string, kind: Underlying['kind'], segments: string[]): Underlying => ({ symbol, kind, segments })
    const all = [under('A', 'share', ['NSEFO', 'BSEFO']), under('B', 'share', ['BSEFO']), under('NIFTY', 'index', ['NSEFO']), under('C', 'share', ['NSEFO'])]
    expect(canBeBanned(all, ['C'])).toEqual(['A'])
  })
})
