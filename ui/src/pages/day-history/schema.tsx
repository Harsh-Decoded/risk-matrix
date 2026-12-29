// The columns of the page Day history.
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { SOMETHING } from '@/lib/dayResults'
import { priceDecimals } from '@/lib/format'
import type { ClientResult, DayResult, HeldPosition, HistoryLine } from '@/lib/server/types'
import { segmentName } from '@/lib/words'
import { doubtsOf } from './rules'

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

const count = (id: string, header: string, value: (r: HistoryLine) => number, hint: string): GridColumn<HistoryLine> => ({ id, header, kind: 'int', width: 160, largest: true, value, hint })
/** `days` are what everybody's days are without. */
export function historySchema(names: Names, days: readonly DayResult[]): GridColumn<HistoryLine>[] {
  const byDay = new Map(days.map((d) => [d.day, d]))
  return [
    ...aboutTheClient<HistoryLine>(names),
    { id: 'day', header: 'Trading day', kind: 'date', width: 120, value: (r) => r.day },
    mtm('mtm', 'MTM of the day', (r) => r.results?.mtm ?? null, { hint: 'In all segments together.' }),
    mtm('trades_mtm', 'MTM of trades', (r) => r.results?.trades_mtm ?? null, { hint: 'What the trades of the day alone brought until its end.' }),
    mtm('month_sum', 'Sum of the month', (r) => r.results?.month_mtm ?? null, { summary: 'none', width: 140, hint: 'MTM of every closed day of the month until this one.' }),
    mtm('year_sum', 'Sum of the financial year', (r) => r.results?.year_mtm ?? null, { summary: 'none', width: 180, hint: 'MTM of every closed day from the 1st of April until this one.' }),
    mtm('peak', 'Peak margin', (r) => r.peak?.margin ?? null, { colour: null, largest: true, hint: 'The highest margin of the day, whenever it was.' }),
    mtm('funds', 'Funds', (r) => r.funds, { colour: null, summary: 'none', hint: 'Ledger and ad hoc together, on that day.' }),
    mtm('not_covered', 'Not covered', (r) => r.not_covered, {
      colour: null,
      largest: true,
      hint: 'By how much the margin was above the funds at one of the random moments of the day or at the close. Empty when nobody knows, and when no segment with a position of the client traded.',
    }),
    count('in_a_row', 'Short days in a row', (r) => r.short_in_a_row, 'Trading days in a row that were not covered, up to this one.'),
    count('in_month', 'Short days in the month', (r) => r.short_in_month, 'Trading days of the month that were not covered, up to this one.'),
    count('unknown', 'Unknown days in the month', (r) => r.unknown_in_month, 'Trading days of the month of which nobody knows whether they were covered. They are in neither count.'),
    { id: 'doubt', header: 'About the figures', width: 360, value: (r) => doubtsOf(r, byDay.get(r.day)) },
  ]
}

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
