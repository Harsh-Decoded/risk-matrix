// What the page Margins makes of the figures. Pure.
import { istTime } from '@/lib/format'
import type { AccountRow, ClientRow, MarginFile, Underlying } from '@/lib/live/rows'
import type { KeptLine, KeptMoment } from '@/lib/server/types'
import { segmentName } from '@/lib/words'

/** Clients with nothing but funds are left out. */
export const needsMargin = (c: ClientRow) => c.positions > 0 || c.margin !== null

/** The margin is more than the funds. */
export const isShort = (c: ClientRow) => c.available !== null && c.available < 0

const listed = new Intl.ListFormat('en-GB', { type: 'conjunction' })

/** What is wrong with the margin files, in sentences. */
export function fileProblems(files: readonly MarginFile[]): string[] {
  const names = (of: (f: MarginFile) => boolean) => listed.format(files.filter(of).map((f) => segmentName(f.segment)))
  const [missing, old] = [names((f) => f.name === null), names((f) => f.isOld)]
  return [
    ...(missing ? [`There is no margin file for ${missing}, so the margins there are missing.`] : []),
    ...(old ? [`The margins of ${old} are old: they follow the file of the trading day before.`] : []),
  ]
}

/** A client's margin in one underlying. */
export type Concentration = {
  key: string
  client: ClientRow
  symbol: string
  margin: number
  /** of the margins of all underlyings that are above zero, in % */
  share: number
  /** what the positions in it save each other; null when that is not known */
  saved: number | null
}

const known = new WeakMap<ClientRow, Concentration[]>()

/** One line for each underlying. They stay the same for as long as the client does, so a table draws only what is new. */
export function concentrationOf(client: ClientRow, underlyings: ReadonlyMap<number, Underlying>): Concentration[] {
  const before = known.get(client)
  if (before) return before
  const all = [...(client.margin?.underlyings ?? [])]
  const whole = all.reduce((sum, [, { margin }]) => sum + Math.max(margin, 0), 0)
  const lines = all.map(([id, { margin, saved }]) => ({
    key: `${client.code}|${id}`,
    client,
    symbol: underlyings.get(id)?.symbol ?? '',
    margin,
    share: whole > 0 ? (Math.max(margin, 0) / whole) * 100 : 0,
    saved,
  }))
  known.set(client, lines)
  return lines
}

/** What the clients of the account need one by one. */
export const oneByOne = (a: AccountRow) => a.margin + a.savedByNetting + a.savedByCrossMargin

const minute = (at: string) => istTime(at).slice(0, 5)

/** "At 10:42", "Close 15:30". */
export function momentName({ at, is_close, is_missed }: KeptMoment): string {
  return `${is_close ? 'Close' : 'At'} ${minute(at)}${is_missed ? ', missed' : ''}`
}

/** What is uncertain about the kept margins of a client. */
export function doubtOf({ peak, samples }: KeptLine, moments: readonly KeptMoment[]): string | null {
  const at = moments.filter((_, i) => samples[i]?.is_complete === false).map((m) => minute(m.at))
  const doubts = [
    ...(peak?.is_complete === false ? ['The peak was higher, because something was missing'] : []),
    ...(at.length > 0 ? [`Not complete at ${listed.format(at)}`] : []),
  ]
  return doubts.length === 0 ? null : doubts.join('. ')
}
