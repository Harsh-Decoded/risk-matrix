// Days and words of the audit log. Pure.
import type { JsonValue } from '@/lib/server/types'
import { diffFields } from '@/lib/values'

const DAY_MS = 86_400_000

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
