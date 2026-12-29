// The columns of the page Trades: the trades, the files of the order systems, and what did not become a trade.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { istTime, priceDecimals } from '@/lib/format'
import { segmentName } from '@/lib/words'
import type { DifferentTrade, LineLeftOut, OpeningLeftOut, OrderSource } from '@/lib/server/types'
import { sourceState, type TradeRow } from './rules'

const time = (at: string | null) => at && istTime(at)
const count = <T,>(id: string, header: string, width: number, value: (row: T) => number): GridColumn<T> => ({ id, header, kind: 'int', width, value })
const quantity = <T,>(id: string, header: string, value: (row: T) => number): GridColumn<T> => ({ ...count(id, header, 90, value), summary: 'none' })
const price = <T,>(id: string, header: string, value: (row: T) => number): GridColumn<T> => ({ id, header, kind: 'number', width: 100, summary: 'none', value })

/** The newest first. */
export const tradesLook: Partial<SheetBody> = { tables: { [ROWS_TABLE]: { sorting: [{ id: 'time', desc: true }] } } }

/** `names` has the clients by code. */
export const tradesSchema = (names: ReadonlyMap<string, string>): GridColumn<TradeRow>[] => [
  { id: 'time', header: 'Time', width: 120, value: (r) => r.time },
  {
    id: 'client',
    header: 'Client',
    width: 100,
    value: (r) => r.client,
    render: (r) => r.client ?? <StatusBadge tone="warning">No client</StatusBadge>,
  },
  { id: 'name', header: 'Name', width: 150, value: (r) => (r.client === null ? null : (names.get(r.client) ?? null)) },
  { id: 'contract', header: 'Contract', width: 210, value: (r) => r.contract.contract },
  {
    id: 'side',
    header: 'Side',
    width: 60,
    value: (r) => r.side,
    render: (r) => <StatusBadge tone={r.side === 'Buy' ? 'success' : 'destructive'}>{r.side}</StatusBadge>,
  },
  quantity('quantity', 'Quantity', (r) => r.quantity),
  { ...price('price', 'Price', (r) => r.price), rowDecimals: (r) => priceDecimals(r.contract.segment) },
  { id: 'value', header: 'Value', kind: 'number', decimals: 0, money: true, width: 120, value: (r) => r.value },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.contract.segment) },
  { id: 'source', header: 'Order system', width: 120, value: (r) => r.source },
  { id: 'trade_id', header: 'Trade ID', width: 100, value: (r) => r.tradeId },
  { id: 'number', header: 'Trade number', width: 120, value: (r) => r.number },
  { id: 'underlying', header: 'Underlying', width: 110, defaultHidden: true, value: (r) => r.contract.underlying },
  { id: 'kind', header: 'Kind', width: 70, defaultHidden: true, value: (r) => r.contract.kind },
  { id: 'expiry', header: 'Expiry', kind: 'date', width: 110, defaultHidden: true, value: (r) => r.contract.expiry },
]

export const filesSchema: GridColumn<OrderSource>[] = [
  { id: 'name', header: 'Order system', width: 140, value: (r) => r.name },
  {
    id: 'state',
    header: 'State',
    width: 120,
    value: (r) => sourceState(r).name,
    render: (r) => <StatusBadge tone={sourceState(r).tone}>{sourceState(r).name}</StatusBadge>,
  },
  { id: 'problem', header: 'Problem', width: 260, value: (r) => r.problem },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => r.segment && segmentName(r.segment) },
  count('trades', 'Trades', 80, (r) => r.trades),
  { id: 'last_trade', header: 'Last trade', width: 90, value: (r) => time(r.last_trade_at) },
  count('lines', 'Lines read', 90, (r) => r.lines),
  { ...count('repeats', 'Repeats', 80, (r) => r.repeats), hint: 'Trades that count from another line already.' },
  { ...count('waiting', 'Waiting', 80, (r) => r.waiting), hint: 'Lines whose contract is not known yet. They are tried again with the next loaded day.' },
  { ...count('left_out', 'Left out', 80, (r) => r.left_out), hint: 'Lines that are no trade for another reason.' },
  { ...count('without_time', 'Without time', 100, (r) => r.without_time), hint: 'Trades whose line has no time that can be read. They count.' },
  { id: 'read_at', header: 'Last new line', width: 100, value: (r) => time(r.read_at) },
  { id: 'file', header: 'File', width: 260, value: (r) => r.file },
]

export const linesSchema: GridColumn<LineLeftOut>[] = [
  { id: 'source', header: 'Order system', width: 140, value: (r) => r.source },
  { id: 'line', header: 'Line', kind: 'id', width: 70, value: (r) => r.line },
  { id: 'reason', header: 'Reason', width: 300, value: (r) => r.reason },
  {
    id: 'then',
    header: 'State',
    width: 100,
    value: (r) => (r.is_waiting ? 'Waiting' : 'Left out'),
    render: (r) => <StatusBadge tone={r.is_waiting ? 'info' : 'warning'}>{r.is_waiting ? 'Waiting' : 'Left out'}</StatusBadge>,
  },
  { id: 'text', header: 'Text of the line', width: 560, value: (r) => r.text },
  { id: 'file', header: 'File', width: 240, defaultHidden: true, value: (r) => r.file },
]

export const differentSchema: GridColumn<DifferentTrade>[] = [
  { id: 'number', header: 'Trade number', width: 120, value: (r) => r.number },
  { id: 'contract', header: 'Contract', width: 210, value: (r) => r.contract },
  { id: 'source', header: 'Counts from', width: 120, value: (r) => r.source },
  { id: 'trade_id', header: 'Trade ID', width: 100, value: (r) => r.trade_id },
  quantity('quantity', 'Quantity', (r) => r.quantity),
  price('price', 'Price', (r) => Number(r.price)),
  { id: 'other_source', header: 'Also in', width: 120, value: (r) => r.other_source },
  { id: 'other_line', header: 'Line there', kind: 'id', width: 90, value: (r) => r.other_line },
  { id: 'other_trade_id', header: 'Trade ID there', width: 120, value: (r) => r.other_trade_id },
  quantity('other_quantity', 'Quantity there', (r) => r.other_quantity),
  price('other_price', 'Price there', (r) => Number(r.other_price)),
]

export const openingSchema: GridColumn<OpeningLeftOut>[] = [
  { id: 'line', header: 'Line', kind: 'id', width: 70, value: (r) => r.line },
  { id: 'client', header: 'Client', width: 110, value: (r) => r.client },
  { id: 'contract', header: 'Contract', width: 300, value: (r) => r.contract },
  { id: 'reason', header: 'Reason', width: 420, value: (r) => r.reason },
]
