import { expect, it } from 'vitest'
import type { DayResult } from '@/lib/server/types'
import { gapsInWords, totalsOf } from './rules'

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
