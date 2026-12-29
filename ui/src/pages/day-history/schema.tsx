// The columns of the page Day history.
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { SOMETHING } from '@/lib/dayResults'
import { priceDecimals } from '@/lib/format'
import type { ClientResult, HeldPosition } from '@/lib/server/types'
import { segmentName } from '@/lib/words'

const mtm = <T,>(id: string, header: string, value: (r: T) => string | null, more?: Partial<GridColumn<T>>): GridColumn<T> => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  colour: 'pnl',
  money: true,
  width: 130,
  value: (r) => {
    const amount = value(r)
    return amount === null ? null : Number(amount)
  },
  ...more,
})

type Names = ReadonlyMap<string, string>
const aboutTheClient = <T extends { client: string }>(names: Names): GridColumn<T>[] => [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.client },
  { id: 'name', header: 'Name', width: 170, entity: true, value: (r) => names.get(r.client) ?? null },
]

export const resultsSchema = (names: Names): GridColumn<ClientResult>[] => [
  ...aboutTheClient<ClientResult>(names),
  { id: 'day', header: 'Trading day', kind: 'date', width: 120, value: (r) => r.day },
  { id: 'segment', header: 'Segment', width: 110, value: (r) => segmentName(r.segment) },
  mtm('mtm', 'MTM of the day', (r) => r.mtm),
  mtm('trades_mtm', 'MTM of trades', (r) => r.trades_mtm, { hint: 'What the trades of the day alone brought until its end.' }),
  mtm('month_mtm', 'MTM of the month', (r) => r.month_mtm, {
    summary: 'none',
    width: 140,
    hint: 'From the start of the month to this day, for what is held or was traded. Contracts that expired in the month are not in it.',
  }),
  { id: 'doubt', header: 'About the figures', width: 320, value: (r) => (r.is_complete ? null : SOMETHING) },
]
/** By client; within one, the newest day first. */
export const BY_CLIENT: Partial<SheetBody> = { levels: ['client'], tables: { [ROWS_TABLE]: { sorting: [{ id: 'day', desc: true }] } } }

const quantity = (id: string, header: string, value: (r: HeldPosition) => number, hint?: string): GridColumn<HeldPosition> => ({ id, header, kind: 'int', width: 100, value, hint })
export const heldSchema = (names: Names): GridColumn<HeldPosition>[] => [
  ...aboutTheClient<HeldPosition>(names),
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.segment) },
  { id: 'underlying', header: 'Underlying', width: 120, value: (r) => r.underlying },
  { id: 'contract', header: 'Contract', width: 230, value: (r) => r.contract },
  quantity('carried', 'Carried', (r) => r.carried, 'From the day before.'),
  quantity('bought', 'Bought', (r) => r.bought),
  quantity('sold', 'Sold', (r) => r.sold),
  quantity('net', 'Net', (r) => r.quantity, 'At the end of the day. Below zero when sold.'),
  {
    id: 'price',
    header: 'End price',
    kind: 'number',
    width: 110,
    summary: 'none',
    value: (r) => (r.price === null ? null : Number(r.price)),
    rowDecimals: (r) => priceDecimals(r.segment),
    hint: 'What the position was valued at, in the currency of the contract.',
  },
  mtm('mtm', 'MTM of the day', (r) => r.mtm),
  mtm('trades_mtm', 'MTM of trades', (r) => r.trades_mtm),
  mtm('month_mtm', 'MTM of the month', (r) => r.month_mtm, { width: 140 }),
]
