// The same columns on both pages, in two orders: the client's figures first, or the position's.
import { ordered, type OrderEntry } from '@/grid/core/columnOrder'
import type { GridColumn } from '@/grid/core/gridColumn'
import { levelTable, ROWS_TABLE, type ColumnLayout, type SheetBody } from '@/grid/core/sheet'
import { clientColumns } from '@/grid/schemas/clientColumns'
import { CLIENT_MARKS } from '@/grid/schemas/clientMarks'
import { positionColumns } from '@/grid/schemas/positionColumns'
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

const columns: GridColumn<PositionRow>[] = [...positionColumns, ...clientColumns]
export const portfolioSchema = ordered(columns, PORTFOLIO)
/** The name stands in the cell of the code. */
export const allSchema = ordered(columns, ALL).map((c) => (c.id === 'name' ? { ...c, joinWith: 'client' } : c))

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
