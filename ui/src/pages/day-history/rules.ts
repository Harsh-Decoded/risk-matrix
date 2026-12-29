// What the page Day history says about its days. Pure.
import { missingIn } from '@/lib/dayResults'
import { fmtDate, fmtInt } from '@/lib/format'
import type { DayResult } from '@/lib/server/types'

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
