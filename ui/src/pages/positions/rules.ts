// Which rows the pages of positions show.
import { isInBreach } from '@/grid/schemas/clientMarks'
import type { PositionRow } from '@/lib/live/rows'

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
