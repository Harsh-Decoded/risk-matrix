// What the page Day history says about its days. Pure.
import { missingIn, SOMETHING } from '@/lib/dayResults'
import { fmtDate, fmtInt } from '@/lib/format'
import type { DayResult, HistoryLine } from '@/lib/server/types'

export type Totals = { closed: number; mtm: number }

export function totalsOf(days: readonly DayResult[]): Totals {
  const closed = days.filter((d) => d.mtm !== null)
  return { closed: closed.length, mtm: closed.reduce((sum, d) => sum + Number(d.mtm), 0) }
}

const NAMED = 3

/** The days whose result is not whole, the newest first: the first few by name, the others as a count. */
export function gapsInWords(days: readonly DayResult[]): string | null {
  const gaps = days.flatMap((d) => {
    const missing = missingIn(d)
    return missing === null ? [] : [`${fmtDate(d.day)}: ${missing}`]
  })
  if (gaps.length === 0) return null
  const others = gaps.length - NAMED
  return `${gaps.toReversed().slice(0, NAMED).join('. ')}.${others > 0 ? ` ${fmtInt(others)} earlier ${others === 1 ? 'day is' : 'days are'} not complete either.` : ''}`
}

export const isShort = ({ not_covered }: HistoryLine) => not_covered !== null && Number(not_covered) > 0

/** What is uncertain about a client's day, in words. `day` is what everybody's day is without. */
export function doubtsOf(line: HistoryLine, day: DayResult | undefined): string | null {
  const { results, peak, funds, funds_are_old, not_covered, nobody_looked } = line
  const isDayOpen = day !== undefined && (day.mtm === null || day.missing.length > 0)
  const doubts = [
    results?.is_complete ? null : isDayOpen ? missingIn(day) : SOMETHING,
    results?.is_complete && !results.month_is_complete ? 'An earlier day of the month is not complete' : null,
    results?.month_is_complete && !results.year_is_complete ? 'An earlier month is not complete' : null,
    peak?.is_complete === false ? 'The peak was higher, because something was missing' : null,
    funds_are_old ? 'The funds are those of an earlier day' : null,
    nobody_looked ? 'No segment with a position of the client traded, so the day does not count' : null,
    not_covered !== null || nobody_looked ? null : funds === null ? 'Nobody entered the funds' : 'A margin of the day is not known',
  ].filter((doubt) => doubt !== null)
  return doubts.length === 0 ? null : doubts.join('. ')
}
