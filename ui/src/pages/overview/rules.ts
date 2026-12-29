// What the overview says about the book. Pure.
import { fmtInt } from '@/lib/format'
import type { Picture } from '@/lib/live/book'
import type { ClientRow } from '@/lib/live/rows'
import type { DayResult, Health } from '@/lib/server/types'
import { segmentName } from '@/lib/words'

const several = (n: number, one: string, many: string) => (n === 1 ? one : `${fmtInt(n)} ${many}`)

export type Totals = {
  mtm: number
  month: number
  /** null while no margin is known */
  margin: number | null
  /** whose margin is more than their funds */
  short: number
  /** of whom nobody can say that, because the margin or the funds are not known */
  unsure: number
  clients: number
}

export function totalsOf(clients: readonly ClientRow[]): Totals {
  const out: Totals = { mtm: 0, month: 0, margin: null, short: 0, unsure: 0, clients: 0 }
  for (const c of clients) {
    out.mtm += c.dayMtm
    out.month += c.monthMtm
    if (c.margin) out.margin = (out.margin ?? 0) + c.margin.total
    if (c.available !== null && c.available < 0) out.short += 1
    if (c.positions === 0) continue
    out.clients += 1
    if (c.available === null) out.unsure += 1
  }
  return out
}

export function fundsInWords({ margin, short, unsure }: Totals): string {
  if (margin === null) return 'No margin has been calculated yet'
  const unknown = unsure > 0 ? `, not known for ${fmtInt(unsure)}` : ''
  return `${short === 0 ? 'Nobody has' : several(short, 'One client has', 'clients have')} less funds than margin${unknown}`
}

/** A trading day of the month. Without an MTM the day was never closed. */
export type Bar = { day: string; mtm: number | null; running: number; isToday: boolean; missing: string | null }

const SOMETHING = 'A price, a trade or an opening position is missing'
const missingIn = ({ mtm, missing, is_complete }: DayResult): string | null => {
  if (mtm === null) return 'This day was not closed'
  if (missing.length > 0) return `${missing.map(segmentName).join(', ')} ${missing.length === 1 ? 'was' : 'were'} not closed`
  return is_complete ? null : SOMETHING
}

/** What the present figures are without. */
export const missingNow = ({ missingSources, positions, clients }: Pick<Picture, 'missingSources' | 'positions' | 'clients'>): string | null =>
  missingSources.length > 0 || positions.some((p) => p.isInDoubt) || clients.some((c) => !c.isComplete) ? SOMETHING : null

/** The days that are over, and then the present one as it stands now. */
export function barsOf(days: readonly DayResult[], today: string, mtmNow: number, missing: string | null): Bar[] {
  let running = 0
  const bars = days
    .filter((d) => d.day < today)
    .map((d): Bar => {
      const mtm = d.mtm === null ? null : Number(d.mtm)
      running += mtm ?? 0
      return { day: d.day, mtm, running, isToday: false, missing: missingIn(d) }
    })
  return [...bars, { day: today, mtm: mtmNow, running: running + mtmNow, isToday: true, missing }]
}

/** Two to five round numbers from `low` to `high`. */
export function ticks(low: number, high: number): number[] {
  const raw = (high - low || 1) / 4
  const power = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 2, 2.5, 5].map((m) => m * power).find((s) => s >= raw) ?? 10 * power
  const out: number[] = []
  // a zero below nothing would be written with a sign
  for (let v = Math.ceil(low / step); v * step <= high; v += 1) out.push(v * step || 0)
  return out
}

const LISTED = 5

export const largestLosses = (clients: readonly ClientRow[]) =>
  clients
    .filter((c) => c.dayMtm < 0)
    .sort((a, b) => a.dayMtm - b.dayMtm)
    .slice(0, LISTED)

/** Whoever has a margin and no funds comes first: no percentage can say how bad that is. */
export const mostUsed = (clients: readonly ClientRow[]) => {
  const rank = (c: ClientRow) => c.used ?? (c.funds !== null && c.funds <= 0 && (c.margin?.total ?? 0) > 0 ? Infinity : 0)
  return clients
    .filter((c) => rank(c) > 0)
    .sort((a, b) => (rank(b) === rank(a) ? a.code.localeCompare(b.code) : rank(b) - rank(a)))
    .slice(0, LISTED)
}

export type Notice = { text: string; isBad: boolean; page: string; pageName: string }

/** Why the figures may not be the whole truth. */
export function noticesOf({ missingSources, marginFiles, clients, positions }: Picture, health: Health | undefined): Notice[] {
  const out: Notice[] = []
  const add = (isBad: boolean, text: string, page: string, pageName: string) => out.push({ text, isBad, page, pageName })
  if (missingSources.length > 0) add(true, `Trades cannot be read: ${missingSources.join(', ')}`, '/trades', 'Trades')
  const without = marginFiles.filter((f) => f.name === null).map((f) => segmentName(f.segment))
  if (without.length > 0) add(true, `There is no margin file: ${without.join(', ')}`, '/margins', 'Margins')
  const old = marginFiles.filter((f) => f.name !== null && f.isOld).map((f) => segmentName(f.segment))
  if (old.length > 0) add(false, `The margin file is of the day before: ${old.join(', ')}`, '/margins', 'Margins')
  const inDoubt = positions.filter((p) => p.isInDoubt).length
  if (inDoubt > 0) add(false, `${several(inDoubt, 'One position has', 'positions have')} no price or currency rate`, '/positions', 'All positions')
  const incomplete = clients.filter((c) => !c.isComplete || c.isPending || c.margin?.isComplete === false).length
  if (incomplete > 0) add(false, `${several(incomplete, 'The figures of one client are', 'clients have figures that are')} not complete`, '/portfolio', 'Client portfolio')
  const withoutFunds = clients.filter((c) => c.funds === null && (c.margin?.total ?? 0) > 0).length
  if (withoutFunds > 0) add(true, `${several(withoutFunds, 'One client has', 'clients have')} a margin, and nobody knows the funds`, '/portfolio', 'Client portfolio')
  for (const program of health?.programs ?? []) {
    if (program.state === 'failed') add(true, `The program ${program.name} has failed or reports a failure`, '/health', 'Health')
  }
  return out
}
