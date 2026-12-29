// The lines of a list: its contracts with their prices. Pure.
import type { QuoteLine } from '@/lib/server/types'
import type { Watched } from '@/lib/watchLists'

/** Without a quote nobody knows the prices yet, or the present day does not have the contract. */
export type WatchRow = Watched & { quote: QuoteLine | null; note: string | null }

const noteOn = (quote: QuoteLine): string | null => {
  if (quote.last === null) return 'Not traded yet'
  if (!quote.traded_today) return 'Not traded today'
  return quote.no_greeks
}

/** `isAnswer` is false until the server has been asked for just these contracts. */
export function rowsOf(contracts: readonly Watched[], quotes: readonly QuoteLine[], isAnswer: boolean): WatchRow[] {
  const byId = new Map(quotes.map((q) => [q.contract, q]))
  return contracts.map((contract) => {
    const quote = byId.get(contract.id) ?? null
    return { ...contract, quote, note: quote ? noteOn(quote) : isAnswer ? 'Not among the contracts of the day' : null }
  })
}

const number = (text: string | null | undefined) => (text === null || text === undefined ? null : Number(text))

export const last = ({ quote }: WatchRow) => number(quote?.last)
export const previous = ({ quote }: WatchRow) => number(quote?.previous)

/** A price of an earlier day has not changed today. */
export function change(row: WatchRow): number | null {
  const [now, before] = [last(row), previous(row)]
  return !row.quote?.traded_today || now === null || before === null ? null : now - before
}
export function changePercent(row: WatchRow): number | null {
  const [by, before] = [change(row), previous(row)]
  return by === null || !before ? null : (by / before) * 100
}
