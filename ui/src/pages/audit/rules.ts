// Days and words of the audit log. Pure.
import { istParts } from '@/lib/format'
import type { JsonValue } from '@/lib/server/types'
import { diffFields } from '@/lib/values'

const DAY_MS = 86_400_000
const p2 = (n: number) => String(n).padStart(2, '0')

/** The day of a moment in India, YYYY-MM-DD. */
export function istDate(iso: string): string {
  const x = istParts(new Date(iso))
  return `${x.y}-${p2(x.mo + 1)}-${p2(x.d)}`
}

/** The time of day of a moment in India, HH:MM:SS. */
export function istTime(iso: string): string {
  const x = istParts(new Date(iso))
  return `${p2(x.h)}:${p2(x.mi)}:${p2(x.s)}`
}

/** Days in India as the server's filter: from the start of `from` until the start of the day after `to`. */
export function dayRange(from: string, to: string): Record<string, string> {
  const start = (day: string) => Date.parse(`${day}T00:00:00+05:30`)
  return {
    ...(from && { from: new Date(start(from)).toISOString() }),
    ...(to && { until: new Date(start(to) + DAY_MS).toISOString() }),
  }
}

/** What an entry changed, in a few words. */
export function changeSummary(before: JsonValue, after: JsonValue): string {
  if (before === null && after === null) return ''
  const changed = diffFields(before, after).filter((f) => f.changed)
  const value = (f: (typeof changed)[number]) => (before !== null && after !== null ? `${f.before ?? 'nothing'} to ${f.after ?? 'nothing'}` : (f.after ?? f.before))
  const words = changed.slice(0, 3).map((f) => `${f.field}: ${value(f)}`)
  return `${words.join(', ')}${changed.length > 3 ? ` and ${changed.length - 3} more` : ''}`
}
