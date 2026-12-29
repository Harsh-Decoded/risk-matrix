// Names for the codes that the server sends, and figures with their unit.
import { fmtInt, fmtShort } from './format'
import { LIMITS, SEGMENTS } from './server/words.gen'

export const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

const segments = new Map<string, string>(SEGMENTS.map((s) => [s.code, s.name]))
export const segmentName = (code: string) => segments.get(code) ?? code

const limits = new Map<string, (typeof LIMITS)[number]>(LIMITS.map((l) => [l.code, l]))
export const limitName = (code: string) => limits.get(code)?.name ?? code

const severities = new Map([
  ['breach', 'Breach'],
  ['warning', 'Warning'],
])
/** Without one, the figure is within its limit. */
export const severityName = (severity: string | null) => severities.get(severity ?? '') ?? 'Within'

/** A figure that has a limit, or the limit itself: "92.5 % of funds", "₹12,50,000", "1,200". */
export function limitedAmount(code: string, amount: number): string {
  const unit = limits.get(code)?.unit
  if (unit === 'percent') return `${fmtShort(amount)} % of funds`
  return `${unit === 'rupees' ? '₹' : ''}${fmtInt(Math.round(amount))}`
}
