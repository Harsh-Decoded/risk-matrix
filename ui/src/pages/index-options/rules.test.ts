import { describe, expect, it } from 'vitest'
import { indexOptions } from '@/lib/server/samples.gen'
import type { DeskLine, IndexUse } from '@/lib/server/types'
import { amountInWords, draftOf, limitsInWords, lineName, lineOf, NEW_LINE, rowsOf, shareOf } from './rules'

const use = (value: string, atTheEnd = '0', severity: IndexUse['severity'] = null): IndexUse => ({ value, limit: '200', value_at_the_end: atTheEnd, limit_at_the_end: '100', severity })
const position = indexOptions.positions[0]!

describe('index options', () => {
  it('use the limit that is closest, also when it is that for the end of the day', () => {
    expect([use('100'), use('100', '90'), null].map(shareOf)).toEqual([50, 90, null])
  })
  it('stand with the worst of their three sides', () => {
    const [row] = rowsOf([{ ...position, net_use: use('10'), long_use: use('170', '0', 'warning'), short_use: use('20', '120', 'breach') }])
    expect([row!.share, row!.severity]).toEqual([120, 'breach'])
  })
  it('have no share while nobody knows the value of the index', () => {
    const [row] = rowsOf([{ ...position, price: null, net_use: null, long_use: null, short_use: null }])
    expect([row!.share, row!.severity]).toEqual([null, null])
  })
})

describe('a line of limits on index options', () => {
  const lines: DeskLine[] = [{ client: 'C1', index: 'NIFTY', net_crore: '100', end_of_day_gross_crore: '50.5' }, { gross_crore: '2000' }]
  it('comes out of the form as it went in', () => {
    expect(lines.map((l) => lineOf(draftOf(l)))).toEqual(lines)
    expect(lineOf({ ...NEW_LINE, whom: { scope: 'broker_account', code: 'B1' }, amounts: { net_crore: '1,500' } })).toEqual({ broker_account: 'B1', net_crore: '1500' })
  })
  it('is said in words', () => {
    expect(lines.map(lineName)).toEqual(['the line for C1, NIFTY', 'the line for every client, every index'])
    expect(limitsInWords(lines[1]!)).toBe('Long and short side ₹2,000 crore.')
    expect(['', 'x', '1,500'].map((typed) => amountInWords('5000', typed))).toEqual([...Array(2).fill('In crore. The exchanges allow ₹5,000 crore'), '₹1,500 crore'])
  })
})
