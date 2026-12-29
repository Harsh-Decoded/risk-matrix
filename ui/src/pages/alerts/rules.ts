// Which alerts a view shows, and what is said about them. Pure.
import type { Tone } from '@/components/app/badges'
import { fmtInt } from '@/lib/format'
import type { DayAlert, Severity } from '@/lib/server/types'

/** What the server takes at once. */
const MOST_AT_ONCE = 5_000

export type View = 'review' | 'open' | 'all'
export const VIEWS: readonly { value: View; label: string }[] = [
  { value: 'review', label: 'To review' },
  { value: 'open', label: 'Still open' },
  { value: 'all', label: 'All' },
]

/** An alert that ended by itself still waits for somebody to look at it. */
export function isIn(view: View, alert: DayAlert): boolean {
  if (view === 'review') return alert.is_unseen
  return view === 'all' || alert.ended_at === null
}

export const SEVERITY: Record<Severity, { name: string; tone: Tone }> = {
  breach: { name: 'Breach', tone: 'destructive' },
  warning: { name: 'Warning', tone: 'warning' },
}

export const stateOf = (alert: DayAlert) => (alert.ended_at === null ? 'Open' : 'Ended')

/** What the alert is about, as closely as it is known. */
export const aboutOf = (alert: DayAlert) => alert.contract ?? alert.underlying ?? alert.segment

/** One tile for each kind of alert: how many, of how many clients, and whether one of them is a breach. */
export type Kind = { name: string; count: number; clients: number; severity: Severity }

/** The worst first, then the most frequent. */
export function kindsOf(alerts: readonly DayAlert[]): Kind[] {
  const kinds = new Map<string, DayAlert[]>()
  for (const alert of alerts) {
    const same = kinds.get(alert.kind)
    if (same) same.push(alert)
    else kinds.set(alert.kind, [alert])
  }
  return [...kinds]
    .map(([name, of]): Kind => ({
      name,
      count: of.length,
      clients: new Set(of.map((a) => a.who)).size,
      severity: of.some((a) => a.severity === 'breach') ? 'breach' : 'warning',
    }))
    .sort((a, b) => Number(b.severity === 'breach') - Number(a.severity === 'breach') || b.count - a.count || a.name.localeCompare(b.name))
}

const several = (n: number, one: string, many: string) => `${fmtInt(n)} ${n === 1 ? one : many}`
export const inClients = (n: number) => several(n, 'client', 'clients')
export const inAlerts = (n: number) => several(n, 'alert', 'alerts')

/** The alerts that an acknowledgement would change. */
export const unseenOf = (alerts: readonly DayAlert[]) => alerts.filter((a) => a.is_unseen).slice(0, MOST_AT_ONCE)

/** From one moment to another: `40 s`, `12 min`, `2 h 10 min`. */
export function duration(from: string, to: string): string {
  const seconds = Math.max(0, Math.round((Date.parse(to) - Date.parse(from)) / 1000))
  if (seconds < 60) return `${seconds} s`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} min`
  const rest = minutes % 60
  return `${Math.floor(minutes / 60)} h${rest ? ` ${rest} min` : ''}`
}
