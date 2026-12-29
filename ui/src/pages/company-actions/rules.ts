// What the page Company actions works out by itself. Pure.
import type { Tone } from '@/components/app/badges'
import { fmtDate, fmtInt } from '@/lib/format'
import type { PositionRow } from '@/lib/live/rows'
import type { ActionLine, CompanyActions, ContractChange } from '@/lib/server/types'

export type View = 'coming' | 'past'
export const isIn = (view: View, a: ActionLine, today: string) => (view === 'coming' ? a.ex_date >= today : a.ex_date < today)

/** What it does to the share. */
export function effectOf({ changes_share, is_unclear }: ActionLine): { name: string; tone: Tone } {
  if (is_unclear) return { name: 'Look at it', tone: 'destructive' }
  return changes_share ? { name: 'Changes the share', tone: 'warning' } : { name: 'Dividend', tone: 'neutral' }
}

export type Holders = { ofUnderlying: ReadonlyMap<number, number>; ofContract: ReadonlyMap<number, number> }

/** How many clients hold anything now, by underlying and by contract. */
export function holdersOf(positions: readonly PositionRow[]): Holders {
  const byUnderlying = new Map<number, Set<string>>()
  const ofContract = new Map<number, number>()
  for (const { instrument, client, net } of positions) {
    if (instrument === null || net === 0) continue
    ofContract.set(instrument.id, (ofContract.get(instrument.id) ?? 0) + 1)
    const { id } = instrument.underlying
    const clients = byUnderlying.get(id) ?? new Set()
    byUnderlying.set(id, clients.add(client.code))
  }
  return { ofUnderlying: new Map([...byUnderlying].map(([id, clients]) => [id, clients.size])), ofContract }
}

/** What a person has to do, or null. Without a list that reaches the day nobody knows whether a share was split. */
export function reachInWords({ reach }: CompanyActions, today: string): string | null {
  const get = 'Put the list of the NSE into the folder of the day load.'
  if (reach === null) return `No list of company actions was loaded yet, so bonus shares and splits would not be noticed. ${get}`
  return reach < today ? `The list ends on ${fmtDate(reach)}. What companies do after that is not known here. ${get}` : null
}

/** `100 for 50`, or null when the quantity stays. */
export const quantityInWords = ({ lot_before, lot_after }: ContractChange) => (lot_before === lot_after ? null : `${fmtInt(lot_after)} for ${fmtInt(lot_before)}`)
