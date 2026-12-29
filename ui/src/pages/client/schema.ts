// The tables of the client window.
import { ordered } from '@/grid/core/columnOrder'
import type { GridColumn } from '@/grid/core/gridColumn'
import { clientColumns } from '@/grid/schemas/clientColumns'
import { positionColumns } from '@/grid/schemas/positionColumns'
import type { PositionRow } from '@/lib/live/rows'
import { longSide, shortSide, type UnderlyingLine } from './rollup'

const ONE_CLIENT = new Set(['client', 'name'])
/** Of the figures that belong to more than one position, the margin of the position alone is the only one of use here. */
const columns = [...positionColumns.filter((c) => !ONE_CLIENT.has(c.id)), ...clientColumns.filter((c) => c.id === 'alone')]

export const positionsOfClient = ordered(columns, [
  ['scrip'],
  ['net'],
  ['lots'],
  ['carried'],
  ['bought'],
  ['sold'],
  ['average'],
  ['price'],
  ['previous'],
  ['mtm'],
  ['trades_mtm'],
  ['month_mtm'],
  ['alone'],
  ['delta'],
  ['gamma'],
  ['theta'],
  ['vega'],
  ['volatility'],
])

const sides: GridColumn<PositionRow>[] = [
  { id: 'long', header: 'Long', kind: 'int', width: 80, value: longSide, hint: 'Carried and bought today.' },
  { id: 'short', header: 'Short', kind: 'int', width: 80, value: shortSide, hint: 'Carried and sold today.' },
]
export const optionsOfClient = ordered([...columns, ...sides], [['scrip'], ['delta'], ['theta'], ['vega'], ['gamma'], ['long'], ['short'], ['net'], ['mtm', 100, false]])
export const futuresOfClient = ordered(columns, [['scrip'], ['carried'], ['net'], ['average'], ['price', 100, false], ['mtm', 100, false]])

const quantity = (id: string, header: string, value: (l: UnderlyingLine) => number): GridColumn<UnderlyingLine> => ({ id, header, kind: 'int', width: 90, defaultHidden: true, value })
const greek = (id: string, header: string, decimals: number, value: (l: UnderlyingLine) => number): GridColumn<UnderlyingLine> => ({ id, header, kind: 'number', decimals, width: 90, value })
const money = (id: string, header: string, width: number, value: (l: UnderlyingLine) => number | null): GridColumn<UnderlyingLine> => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  width,
  value,
})

export const underlyingsOfClient: GridColumn<UnderlyingLine>[] = [
  { id: 'underlying', header: 'Underlying', width: 130, frozen: true, value: (l) => l.symbol },
  { id: 'price', header: 'Price', kind: 'number', width: 100, live: true, summary: 'none', value: (l) => l.price },
  greek('delta', 'Delta', 2, (l) => l.delta),
  greek('gamma', 'Gamma', 4, (l) => l.gamma),
  greek('theta', 'Theta', 1, (l) => l.theta),
  greek('vega', 'Vega', 1, (l) => l.vega),
  { ...money('mtm', 'MTM', 110, (l) => l.mtm), colour: 'pnl' },
  money('margin', 'Margin', 110, (l) => l.margin),
  money('hedge', 'Hedge benefit', 120, (l) => l.saved),
  { id: 'without_greeks', header: 'Without Greeks', kind: 'int', width: 110, defaultHidden: true, value: (l) => l.withoutGreeks },
  quantity('calls', 'Net calls', (l) => l.calls),
  quantity('puts', 'Net puts', (l) => l.puts),
  quantity('futures', 'Net futures', (l) => l.futures),
  quantity('shares', 'Net shares', (l) => l.shares),
]
