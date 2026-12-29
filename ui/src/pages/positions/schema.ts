// The same columns on the three pages, in three orders: the client's figures first, the position's, or the underlying's.
import { ordered, type OrderEntry } from '@/grid/core/columnOrder'
import type { GridColumn } from '@/grid/core/gridColumn'
import { levelTable, ROWS_TABLE, type ColumnLayout, type SheetBody } from '@/grid/core/sheet'
import { clientColumns } from '@/grid/schemas/clientColumns'
import { CLIENT_MARKS } from '@/grid/schemas/clientMarks'
import { positionColumns } from '@/grid/schemas/positionColumns'
import { splitColumns } from '@/grid/schemas/splitColumns'
import type { PositionRow } from '@/lib/live/rows'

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

const UNDERLYING: OrderEntry[] = [
  ['underlying'],
  ['client'],
  ['name'],
  ['scrip'],
  ['underlying_price'],
  ['clients'],
  ['net'],
  ['average'],
  ['price'],
  ['mtm'],
  ['month_mtm'],
  ['options_mtm'],
  ['futures_mtm'],
  ['shares_mtm'],
  ['delta'],
  ['delta_value'],
  ['no_greeks'],
  ['gamma'],
  ['theta'],
  ['vega'],
  ['net_futures'],
  ['net_calls'],
  ['net_puts'],
  ['net_shares'],
  ['margin'],
  ['exposure'],
]

const columns: GridColumn<PositionRow>[] = [...positionColumns, ...splitColumns, ...clientColumns]
export const portfolioSchema = ordered(columns, PORTFOLIO)
/** The name stands in the cell of the code. */
const nameWithCode = (c: GridColumn<PositionRow>) => (c.id === 'name' ? { ...c, joinWith: 'client' } : c)
export const allSchema = ordered(columns, ALL).map(nameWithCode)
/** The price of an underlying stands beside its name, and on no line that is only a part of it. */
const priceOfWhole = (c: GridColumn<PositionRow>) => (c.id === 'underlying_price' ? { ...c, unitOf: (r: PositionRow) => String(r.instrument?.underlying.id ?? '') } : c)
export const underlyingSchema = ordered(columns, UNDERLYING).map(nameWithCode).map(priceOfWhole)

const shown = (isShown: boolean, ids: readonly string[]): ColumnLayout[] => ids.map((id) => ({ id, visible: isShown }))
/** A line of a client has its mark itself, so nobody has to count marked positions. */
const markCounts = CLIENT_MARKS.map((mark) => `mark_${mark.id}`)

const OF_CLIENT = ['name', 'account', 'used', 'peak', 'ad_hoc', 'ledger', 'funds', 'available']

/** Clients, the underlyings of each and their positions: there, what only a whole client has would be blank. */
export const byClient: Partial<SheetBody> = {
  levels: ['client', 'underlying'],
  tables: {
    [levelTable('client')]: { columns: shown(false, markCounts) },
    [levelTable('underlying')]: { columns: [...shown(false, [...markCounts, ...OF_CLIENT]), ...shown(true, ['hedge'])] },
    [ROWS_TABLE]: { columns: [...shown(false, [...OF_CLIENT, 'underlying_margin', 'hedge']), ...shown(true, ['price', 'average'])] },
  },
}

const SPLIT = ['net_futures', 'net_calls', 'net_puts', 'net_shares', 'options_mtm', 'futures_mtm', 'shares_mtm']
const OF_POSITION = ['net', 'average', 'price']
const worstFirst = [{ id: 'mtm', desc: false }]

/** The underlyings, the clients of each and their positions, the largest loss first. */
export const byUnderlying: Partial<SheetBody> = {
  levels: ['underlying', 'client'],
  tables: {
    [levelTable('underlying')]: { columns: [...shown(false, [...markCounts, ...OF_POSITION, 'name']), ...shown(true, ['underlying_price'])], sorting: worstFirst },
    [levelTable('client')]: { columns: shown(false, [...markCounts, ...OF_POSITION, 'clients', 'underlying_price']), sorting: worstFirst },
    [ROWS_TABLE]: { columns: shown(false, [...SPLIT, 'clients', 'underlying_price', 'no_greeks']) },
  },
}
