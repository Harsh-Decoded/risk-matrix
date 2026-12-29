import { describe, expect, it } from 'vitest'
import type { Holiday } from '@/lib/server/types'
import { SEGMENTS } from '@/lib/server/words.gen'
import { fold, nextHoliday, segmentsInWords, weekday, withoutList, yearsOf } from './rules'

const holiday = (date: string, segment: string, closure: Holiday['closure'] = 'full'): Holiday => ({ date, segment, occasion: 'Christmas', closure })
const HOLIDAYS = [holiday('2026-12-25', 'NSECM'), holiday('2026-12-25', 'NSEFO'), holiday('2026-12-25', 'MCX', 'morning')]

describe('the list of holidays', () => {
  it('has one row for the segments that are closed in the same way', () => {
    const rows = fold(HOLIDAYS)
    expect(rows.map((r) => [r.closure, r.segments])).toEqual([
      ['full', ['NSECM', 'NSEFO']],
      ['morning', ['MCX']],
    ])
  })

  it('says it when all segments are closed', () => {
    expect(segmentsInWords(SEGMENTS.map((s) => s.code))).toBe('Every segment')
    expect(segmentsInWords(['NSECM', 'MCX'])).toBe('NSE cash, MCX')
  })

  it('names the next holiday, today included', () => {
    expect(nextHoliday(fold(HOLIDAYS), '2026-12-25')).toBe('The next holiday is Friday, 25-Dec-2026: Christmas (NSE cash, NSE F&O).')
    expect(nextHoliday(fold(HOLIDAYS), '2026-12-26')).toBeNull()
  })
})

it('tells for which segments a year has no list', () => {
  expect(withoutList(HOLIDAYS, '2026')).toEqual(['NSECD', 'BSECM', 'BSEFO'])
  expect(withoutList(HOLIDAYS, '2027')).toHaveLength(SEGMENTS.length)
})

it('offers the years of the lists, this year and the next', () => {
  expect(yearsOf([holiday('2025-12-25', 'MCX'), ...HOLIDAYS], '2026-12-29')).toEqual(['2027', '2026', '2025'])
})

it('knows the day of the week', () => {
  expect(weekday('2026-12-29')).toBe('Tuesday')
})
