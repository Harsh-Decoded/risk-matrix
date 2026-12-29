// Names for the codes that the server sends, and figures with their unit.
import { fmtInt } from './format'
import { LIMITS, SEGMENTS } from './server/words.gen'

const segments = new Map<string, string>(SEGMENTS.map((s) => [s.code, s.name]))
export const segmentName = (code: string) => segments.get(code) ?? code

const limits = new Map<string, (typeof LIMITS)[number]>(LIMITS.map((l) => [l.code, l]))
export const limitName = (code: string) => limits.get(code)?.name ?? code

/** A figure that has a limit, or the limit itself: "92.5 % of funds", "₹12,50,000", "1,200". */
export function limitedAmount(code: string, amount: number): string {
  const unit = limits.get(code)?.unit
  if (unit === 'percent') return `${Math.round(amount * 10) / 10} % of funds`
  return `${unit === 'rupees' ? '₹' : ''}${fmtInt(Math.round(amount))}`
}
