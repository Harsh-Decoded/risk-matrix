// Which rows the pages of positions show.
import type { RowMark } from '@/grid/core/rowMark'
import { clientMark, isInBreach } from '@/lib/live/marks'
import type { ClientRow, PositionRow } from '@/lib/live/rows'
import { SEGMENTS } from '@/lib/server/words.gen'

export type Wanted = {
  client: string | null
  /** by its permanent number */
  underlying: number | null
  /** its code; empty for all */
  segment: string
  inBreachOnly: boolean
  openOnly: boolean
}

export const EVERYTHING: Wanted = { client: null, underlying: null, segment: '', inBreachOnly: false, openOnly: false }

/** A row that only stands for a client without positions. */
export const isIdle = (r: PositionRow) => r.instrument === null

export function rowsWanted(all: readonly PositionRow[], { client, underlying, segment, inBreachOnly, openOnly }: Wanted, withIdle: boolean): PositionRow[] {
  const asksForPositions = underlying !== null || segment !== '' || openOnly
  return all.filter((r) => {
    if (client !== null && r.client.code !== client) return false
    if (inBreachOnly && !isInBreach(r.client)) return false
    if (!r.instrument) return withIdle && !asksForPositions
    if (underlying !== null && r.instrument.underlying.id !== underlying) return false
    return (segment === '' || r.instrument.segment === segment) && (!openOnly || r.net !== 0)
  })
}

/** The MTM of the day in each segment that has positions, in the exchanges' order. */
export function mtmBySegment(all: readonly PositionRow[]): { code: string; name: string; mtm: number }[] {
  const sums = new Map<string, number>()
  for (const { instrument, dayMtm } of all) if (instrument) sums.set(instrument.segment, (sums.get(instrument.segment) ?? 0) + (dayMtm ?? 0))
  return SEGMENTS.filter((s) => sums.has(s.code)).map((s) => ({ ...s, mtm: sums.get(s.code) ?? 0 }))
}

const NO_PRICE: RowMark = { kind: 'gap', tone: 'warn', reason: 'This position has no price or currency rate' }

/** Every row of a client has the client's mark. */
export const rowMark = (r: PositionRow): RowMark | undefined => clientMark(r.client) ?? (r.isInDoubt ? NO_PRICE : undefined)

/** What a client without a name in the list is called. */
export const clientLabel = (c: ClientRow) => (c.name ? `${c.code} · ${c.name}` : c.code)
