// The columns of the two tables of index options.
import { SeverityBadge, StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import type { DeskLine, IndexUse } from '@/lib/server/types'
import { INDEX_LIMITS } from '@/lib/server/words.gen'
import { severityName } from '@/lib/words'
import { whomColumns, type NameOf } from '@/workspace/whomColumns'
import { shareOf, SIDES, type PositionRow, type Side } from './rules'

export const MOST_USED_FIRST: Partial<SheetBody> = { tables: { [ROWS_TABLE]: { sorting: [{ id: 'share', desc: true }] } } }

const futures = (id: string, header: string, value: (r: PositionRow) => number): GridColumn<PositionRow> => ({ id, header, kind: 'number', decimals: 1, width: 110, value })

type Amount = Exclude<keyof IndexUse, 'severity'>
const AMOUNTS: readonly { amount: Amount; header: (side: string) => string; isHidden: boolean }[] = [
  { amount: 'value', header: (side) => `${side} value`, isHidden: false },
  { amount: 'limit', header: (side) => `${side} limit`, isHidden: true },
  { amount: 'value_at_the_end', header: (side) => `${side} value at the end`, isHidden: true },
  { amount: 'limit_at_the_end', header: (side) => `${side} limit at the end`, isHidden: true },
]

const ofSide = ({ side, name }: { side: Side; name: string }): GridColumn<PositionRow>[] => [
  ...AMOUNTS.map(
    ({ amount, header, isHidden }): GridColumn<PositionRow> => ({
      id: `${side}.${amount}`,
      header: header(name),
      kind: 'number',
      decimals: 0,
      money: true,
      width: 150,
      defaultHidden: isHidden,
      value: (r) => (r[side] === null ? null : Number(r[side][amount])),
    }),
  ),
  { id: `${side}.share`, header: `${name} percent used`, kind: 'number', decimals: 1, width: 130, value: (r) => shareOf(r[side]) },
]

const NO_PRICE = 'No index value'

export const positionsSchema: GridColumn<PositionRow>[] = [
  { id: 'client', header: 'Client', width: 100, value: (r) => r.who },
  { id: 'name', header: 'Name', width: 170, value: (r) => r.name },
  { id: 'index', header: 'Index', width: 110, value: (r) => r.index },
  { id: 'price', header: 'Index value', kind: 'number', width: 110, live: true, value: (r) => (r.price === null ? null : Number(r.price)) },
  {
    id: 'state',
    header: 'State',
    width: 110,
    value: (r) => (r.price === null ? NO_PRICE : severityName(r.severity)),
    render: (r) => (r.price === null ? <StatusBadge tone="neutral">{NO_PRICE}</StatusBadge> : <SeverityBadge severity={r.severity} />),
  },
  { id: 'share', header: 'Percent used', kind: 'number', decimals: 1, width: 110, value: (r) => r.share },
  futures('long', 'Long futures', (r) => r.long),
  futures('short', 'Short futures', (r) => r.short),
  futures('net', 'Net futures', (r) => r.long - r.short),
  ...SIDES.flatMap(ofSide),
  { id: 'delta', header: 'Delta from', width: 110, value: (r) => (r.is_estimate ? 'Our own model' : 'The exchange') },
  { id: 'kind', header: 'Kind', width: 120, defaultHidden: true, value: (r) => (r.is_account ? 'Broker account' : 'Client') },
]

export function limitsSchema(nameOf: NameOf): GridColumn<DeskLine>[] {
  return [
    ...whomColumns(nameOf),
    { id: 'index', header: 'Index', width: 120, value: (l) => l.index ?? 'Every index' },
    ...INDEX_LIMITS.map(
      ({ field, name }): GridColumn<DeskLine> => ({ id: field, header: `${name} in crore`, kind: 'number', decimals: 0, width: 230, value: (l) => (l[field] === undefined ? null : Number(l[field])) }),
    ),
  ]
}
