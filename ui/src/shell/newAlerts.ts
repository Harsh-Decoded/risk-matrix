// What is said about alerts that have just been raised. Pure.
import { fmtInt } from '@/lib/format'
import type { Alert, WaitingAlerts } from '@/lib/server/types'
import type { Toast } from '@/lib/toast'

const NAMED = 3

const keyOf = (number: number, severity: Alert['severity']) => `${number} ${severity}`
export const keysOf = (open: readonly Alert[]): ReadonlySet<string> => new Set(open.map((a) => keyOf(a.number, a.severity)))

/** New ones and warnings that became a breach, but no breach that is only a warning again. */
export const newAmong = (open: readonly Alert[], before: ReadonlySet<string>) =>
  open.filter((a) => !before.has(keyOf(a.number, a.severity)) && !before.has(keyOf(a.number, 'breach')))

const alertsInWords = (n: number) => `${fmtInt(n)} ${n === 1 ? 'alert' : 'alerts'}`
const breachesInWords = (breaches: number, of: number) => (breaches === 0 ? '' : breaches === of ? (of === 1 ? ', a breach' : ', all breaches') : `, ${fmtInt(breaches)} of them ${breaches === 1 ? 'a breach' : 'breaches'}`)

/** One message for all of them. */
export function messageAbout(alerts: readonly Alert[]): Toast {
  const breaches = alerts.filter((a) => a.severity === 'breach').length
  const tone = breaches > 0 ? 'bad' : 'warn'
  const href = '/alerts'
  const [first] = alerts
  if (first && alerts.length === 1) {
    return { tone, href, title: `${breaches ? 'Breach' : 'Warning'}, ${first.who}`, body: first.about ? `${first.about}: ${first.message}` : first.message }
  }
  // those with a breach are named first
  const who = [...new Set([...alerts].sort((a, b) => Number(b.severity === 'breach') - Number(a.severity === 'breach')).map((a) => a.who))]
  const others = who.length - NAMED
  const named = who.slice(0, NAMED).join(', ')
  return { tone, href, title: `${alertsInWords(alerts.length)}${breachesInWords(breaches, alerts.length)}`, body: others > 0 ? `${named} and ${fmtInt(others)} more` : named }
}

/** The name of the bell. */
export function waitingInWords(waiting: WaitingAlerts | null): string {
  if (!waiting) return 'Alerts, nobody knows how many are to review'
  const { breaches, warnings } = waiting
  const all = breaches + warnings
  return all === 0 ? 'Alerts, none to review' : `Alerts, ${fmtInt(all)} to review${breachesInWords(breaches, all)}`
}
