import { expect, it } from 'vitest'
import type { DayResult, HistoryLine } from '@/lib/server/types'
import { doubtsOf, gapsInWords, isShort, totalsOf } from './rules'

const day = (n: number, more: Partial<DayResult> = {}): DayResult => ({ day: `2026-12-0${n}`, mtm: '100.5', missing: [], is_complete: true, ...more })

it('adds up the days that are closed', () => {
  expect(totalsOf([day(1), day(2, { mtm: '-40' }), day(3, { mtm: null })])).toEqual({ closed: 2, mtm: 60.5 })
})

it('names what the results are without, the newest day first, and counts the others', () => {
  expect(gapsInWords([day(1), day(2)])).toBeNull()
  const gaps = [day(1, { mtm: null }), day(2, { missing: ['MCX'] }), day(3, { missing: ['NSEFO', 'MCX'] }), day(4), day(5, { is_complete: false })]
  expect(gapsInWords(gaps)).toBe(
    '05-Dec-2026: A price, a trade or an opening position is missing. 03-Dec-2026: NSE F&O, MCX were not closed. 02-Dec-2026: MCX was not closed. 1 earlier day is not complete either.',
  )
})

const results = { mtm: '5', trades_mtm: '0', month_mtm: '5', year_mtm: '5', is_complete: true, month_is_complete: true, year_is_complete: true }
const line = (more: Partial<HistoryLine> = {}): HistoryLine => ({
  day: '2026-12-01',
  client: 'C1',
  results,
  peak: { margin: '100', is_complete: true },
  funds: '100',
  funds_are_old: false,
  not_covered: '0',
  nobody_looked: false,
  short_in_a_row: 0,
  short_in_month: 0,
  unknown_in_month: 0,
  ...more,
})

it('counts a day as short only when that is known', () => {
  expect([line(), line({ not_covered: null }), line({ not_covered: '0.5' })].map(isShort)).toEqual([false, false, true])
})

it('says what a day of a client is without', () => {
  const partly = (more: Partial<typeof results>) => line({ results: { ...results, ...more } })
  expect(doubtsOf(line(), day(1))).toBeNull()
  expect(doubtsOf(line({ results: null }), day(1, { mtm: null }))).toBe('This day was not closed')
  expect(doubtsOf(partly({ is_complete: false, month_is_complete: false, year_is_complete: false }), day(1, { missing: ['MCX'] }))).toBe('MCX was not closed')
  expect(doubtsOf(partly({ is_complete: false, month_is_complete: false, year_is_complete: false }), day(1, { is_complete: false }))).toBe('A price, a trade or an opening position is missing')
  expect(doubtsOf(partly({ month_is_complete: false, year_is_complete: false }), day(1))).toBe('An earlier day of the month is not complete')
  expect(doubtsOf(partly({ year_is_complete: false }), day(1))).toBe('An earlier month is not complete')
  expect(doubtsOf(line({ peak: { margin: '100', is_complete: false }, funds: null, not_covered: null }), day(1))).toBe('The peak was higher, because something was missing. Nobody entered the funds')
  expect(doubtsOf(line({ not_covered: null }), day(1))).toBe('A margin of the day is not known')
  expect(doubtsOf(line({ funds_are_old: true }), day(1))).toBe('The funds are those of an earlier day')
  expect(doubtsOf(line({ not_covered: null, nobody_looked: true }), day(1))).toBe('No segment with a position of the client traded, so the day does not count')
})
