// One client's positions put together: by underlying, and as long and short sides of options.
import type { PositionRow } from '@/lib/live/rows'

export type UnderlyingLine = {
  id: number
  symbol: string
  price: number | null
  calls: number
  puts: number
  futures: number
  shares: number
  mtm: number
  delta: number
  gamma: number
  theta: number
  vega: number
  /** how many positions have no Greeks, so that the sums are not the whole truth */
  withoutGreeks: number
  margin: number | null
  saved: number | null
}

const newLine = ({ client }: PositionRow, { id, symbol, price }: { id: number; symbol: string; price: number | null }): UnderlyingLine => {
  const margin = client.margin?.underlyings.get(id)
  const zero = { calls: 0, puts: 0, futures: 0, shares: 0, mtm: 0, delta: 0, gamma: 0, theta: 0, vega: 0, withoutGreeks: 0 }
  return { id, symbol, price, ...zero, margin: margin?.margin ?? null, saved: margin?.saved ?? null }
}

export function byUnderlying(positions: readonly PositionRow[]): UnderlyingLine[] {
  const lines = new Map<number, UnderlyingLine>()
  for (const p of positions) {
    if (!p.instrument) continue
    const { underlying, kind, side } = p.instrument
    let line = lines.get(underlying.id)
    if (!line) lines.set(underlying.id, (line = newLine(p, underlying)))
    line[kind === 'option' ? (side === 'CE' ? 'calls' : 'puts') : kind === 'future' ? 'futures' : 'shares'] += p.net
    line.mtm += p.dayMtm ?? 0
    line.delta += p.delta ?? 0
    line.gamma += p.gamma ?? 0
    line.theta += p.theta ?? 0
    line.vega += p.vega ?? 0
    if (p.delta === null && p.net !== 0) line.withoutGreeks += 1
  }
  return [...lines.values()].sort((a, b) => a.symbol.localeCompare(b.symbol))
}

/** Everything bought, with what was carried over. */
export const longSide = (p: PositionRow) => Math.max(p.carried, 0) + p.bought
export const shortSide = (p: PositionRow) => Math.max(-p.carried, 0) + p.sold

/** What the positions can be narrowed to: the underlyings by name, the expiries by date. */
export function choices(positions: readonly PositionRow[]): { underlyings: { id: number; symbol: string }[]; expiries: string[] } {
  const underlyings = new Map<number, string>()
  const expiries = new Set<string>()
  for (const { instrument } of positions) {
    if (!instrument) continue
    underlyings.set(instrument.underlying.id, instrument.underlying.symbol)
    if (instrument.expiry) expiries.add(instrument.expiry)
  }
  return {
    underlyings: [...underlyings].map(([id, symbol]) => ({ id, symbol })).sort((a, b) => a.symbol.localeCompare(b.symbol)),
    expiries: [...expiries].sort(),
  }
}
