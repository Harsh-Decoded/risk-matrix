// The same columns on both pages, in two orders: the client's figures first, or the position's.
import { ordered, type OrderEntry } from '@/grid/core/columnOrder'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { PositionRow } from '@/lib/live/rows'
import { clientColumns } from './clientColumns'
import { positionColumns } from './positionColumns'

const PORTFOLIO: OrderEntry[] = [
  ['client'],
  ['name'],
  ['account'],
  ['scrip'],
  ['mtm'],
  ['month_mtm'],
  ['used'],
  ['margin'],
  ['underlying_margin'],
  ['alone'],
  ['hedge'],
  ['peak'],
  ['ad_hoc'],
  ['ledger'],
  ['funds'],
  ['available'],
  ['exchange_margin'],
  ['netting'],
  ['cross_margin'],
  ['net'],
  ['delta'],
  ['theta'],
  ['vega'],
]

const ALL: OrderEntry[] = [
  ['client'],
  ['name'],
  ['margin'],
  ['account'],
  ['scrip'],
  ['underlying', undefined, false],
  ['segment', undefined, false],
  ['kind', undefined, false],
  ['side', undefined, false],
  ['strike', undefined, false],
  ['expiry', undefined, false],
  ['net'],
  ['lots'],
  ['carried'],
  ['bought', undefined, false],
  ['sold', undefined, false],
  ['average'],
  ['price'],
  ['previous'],
  ['underlying_price', undefined, false],
  ['mtm'],
  ['trades_mtm'],
  ['month_mtm'],
  ['turnover'],
  ['delta'],
  ['gamma'],
  ['theta'],
  ['vega'],
]

const columns: GridColumn<PositionRow>[] = [...positionColumns, ...clientColumns]
export const portfolioSchema = ordered(columns, PORTFOLIO)
/** The name stands in the cell of the code. */
export const allSchema = ordered(columns, ALL).map((c) => (c.id === 'name' ? { ...c, joinWith: 'client' } : c))
