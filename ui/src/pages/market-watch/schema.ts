// The columns of a list of contracts.
import type { GridColumn } from '@/grid/core/gridColumn'
import { fmtClock, fmtTime, priceDecimals } from '@/lib/format'
import type { UnitGreeks } from '@/lib/server/types'
import { segmentName } from '@/lib/words'
import { change, changePercent, last, previous, type WatchRow } from './rules'

type Column = GridColumn<WatchRow>
type Read = (r: WatchRow) => number | null

const amount = (text: string | null | undefined) => (text === null || text === undefined ? null : Number(text))
const price = (id: string, header: string, value: Read, more: Partial<Column> = {}): Column => ({
  id,
  header,
  kind: 'number',
  width: 100,
  summary: 'none',
  rowDecimals: (r) => priceDecimals(r.segment),
  value,
  ...more,
})
const greek = (id: Exclude<keyof UnitGreeks, 'volatility_from' | 'underlying_traded_today' | 'theoretical' | 'volatility'>, header: string, decimals: number, hint?: string): Column => ({
  id,
  header,
  kind: 'number',
  decimals,
  width: 80,
  summary: 'none',
  hint,
  value: (r) => r.quote?.greeks?.[id] ?? null,
})

const volatility: Read = ({ quote }) => (quote?.greeks ? quote.greeks.volatility * 100 : null)

export const watchSchema: Column[] = [
  { id: 'contract', header: 'Contract', width: 220, frozen: true, value: (r) => r.name },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.segment) },
  price('last', 'LTP', last, { live: true, hint: 'The last traded price.' }),
  price('change', 'Change', change, { colour: 'pnl', hint: 'Since the previous price.' }),
  price('change_percent', 'Change percent', changePercent, { colour: 'pnl', width: 116, rowDecimals: undefined }),
  price('previous', 'Previous price', previous, { width: 110, hint: 'What the trading day before ended at.' }),
  price('close', 'Closing', ({ quote }) => amount(quote?.official_close), { hint: 'The official close of today, once the exchange has announced it.' }),
  {
    id: 'traded_at',
    header: 'Last trade',
    width: 180,
    value: ({ quote }) => (quote?.traded_at ? (quote.traded_today ? fmtClock(quote.traded_at) : fmtTime(quote.traded_at)) : null),
  },
  price('underlying', 'Underlying price', ({ quote }) => amount(quote?.underlying), { live: true, width: 120 }),
  price('volatility', 'Volatility', volatility, { width: 84, rowDecimals: undefined, hint: 'In percent a year.' }),
  greek('delta', 'Delta', 2),
  greek('gamma', 'Gamma', 4),
  greek('theta', 'Theta', 2, 'For one day.'),
  greek('vega', 'Vega', 2, 'For one point of volatility.'),
  price('theoretical', 'Theoretical price', ({ quote }) => amount(quote?.greeks?.theoretical), { width: 120 }),
  { id: 'volatility_from', header: 'Volatility from', width: 130, defaultHidden: true, value: ({ quote }) => quote?.greeks?.volatility_from ?? null },
  { id: 'note', header: 'What is missing', width: 240, value: (r) => r.note },
]
