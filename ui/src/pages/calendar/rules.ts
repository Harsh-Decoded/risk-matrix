// The rules of the market calendar on the page, as pure functions. Days are YYYY-MM-DD, without a time zone.
import { fmtDate } from '@/lib/format'
import type { Closure, Holiday } from '@/lib/server/types'
import { SEGMENTS } from '@/lib/server/words.gen'
import { segmentName } from '@/lib/words'

/** One holiday with every segment that is closed in the same way. */
export type HolidayRow = { key: string; date: string; occasion: string; closure: Closure; segments: string[] }

export const yearOf = (day: string) => day.slice(0, 4)

const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']
export const weekday = (day: string) => WEEKDAYS[new Date(`${day}T00:00:00Z`).getUTCDay()] ?? ''

export const CLOSED: Record<Closure, string> = { full: 'All day', morning: 'Morning only', evening: 'Evening only' }

/** The segments of a day under one name and one closure become one row. */
export function fold(holidays: readonly Holiday[]): HolidayRow[] {
  const rows = new Map<string, HolidayRow>()
  for (const { date, occasion, closure, segment } of holidays) {
    const key = `${date}|${closure}|${occasion}`
    const row = rows.get(key)
    if (row) row.segments.push(segment)
    else rows.set(key, { key, date, occasion, closure, segments: [segment] })
  }
  return [...rows.values()]
}

export const segmentsInWords = (codes: readonly string[]) => (codes.length === SEGMENTS.length ? 'Every segment' : codes.map(segmentName).join(', '))

/** The years that can be picked, the newest first: those of the lists, this one, and the next as soon as it matters. */
export function yearsOf(holidays: readonly Holiday[], today: string): string[] {
  const year = Number(yearOf(today))
  return [...new Set([...holidays.map((h) => yearOf(h.date)), String(year), String(year + 1)])].toSorted().toReversed()
}

/** The segments whose holidays of the year nobody has loaded. The server then takes every weekday for a trading day. */
export function withoutList(holidays: readonly Holiday[], year: string): string[] {
  const known = new Set(holidays.filter((h) => yearOf(h.date) === year).map((h) => h.segment))
  return SEGMENTS.map((s) => s.code).filter((code) => !known.has(code))
}

/** `The next holiday is Friday, 01-Jan-2027: New Year (NSE cash, NSE F&O).` */
export function nextHoliday(rows: readonly HolidayRow[], today: string): string | null {
  const next = rows.find((r) => r.date >= today)
  return next ? `The next holiday is ${weekday(next.date)}, ${fmtDate(next.date)}: ${next.occasion} (${segmentsInWords(next.segments)}).` : null
}
