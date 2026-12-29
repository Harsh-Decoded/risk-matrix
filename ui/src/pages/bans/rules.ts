// The banned stocks with everybody who holds futures and options in them, one row for each. Pure.
import type { BanHolder, BannedStock, Underlying } from '@/lib/server/types'

export type BanRow = {
  key: string
  symbol: string
  isOwn: boolean
  /** empty in the only row of a stock that nobody holds */
  holder: BanHolder | null
}

export const rowsOf = (stocks: readonly BannedStock[]): BanRow[] =>
  stocks.flatMap(({ symbol, is_own: isOwn, holders }) => {
    const row = (holder: BanHolder | null): BanRow => ({ key: `${symbol} ${holder?.who ?? ''}`, symbol, isOwn, holder })
    return holders.length === 0 ? [row(null)] : holders.map(row)
  })

export type BanState = 'over' | 'held' | 'free'
export const STATES: Record<BanState, string> = { over: 'Holds too much', held: 'May only reduce', free: 'Nobody holds it' }
export const stateOf = ({ holder }: BanRow): BanState => (holder === null ? 'free' : holder.over === 0 ? 'held' : 'over')

const contracts = (n: number) => `${n} ${n === 1 ? 'contract' : 'contracts'}`

/** What is uncertain about the figures of a row. */
export function doubtOf(holder: BanHolder | null): string | null {
  if (holder === null) return null
  const doubts = [
    holder.changed_side && 'Changed sides, so all of it is too much',
    holder.unknown > 0 && `${contracts(holder.unknown)} without a delta left out`,
    holder.estimated > 0 && `${contracts(holder.estimated)} with our own delta`,
  ].filter((doubt) => doubt !== false)
  return doubts.length === 0 ? null : doubts.join('. ')
}

/** A stock that the desk has banned, and how many hold it. The count is empty until the ban counts. */
export type OwnBan = { symbol: string; holders: number | null }

export function ownBans(own: readonly string[], stocks: readonly BannedStock[]): OwnBan[] {
  const counting = new Map(stocks.map((s) => [s.symbol, s.holders.length]))
  return own.map((symbol) => ({ symbol, holders: counting.get(symbol) ?? null }))
}

/** The stocks that the desk can ban: those with futures and options at NSE that it has not banned already. */
export const canBeBanned = (underlyings: readonly Underlying[], own: readonly string[]) =>
  underlyings.filter((u) => u.kind === 'share' && u.segments.includes('NSEFO') && !own.includes(u.symbol)).map((u) => u.symbol)
