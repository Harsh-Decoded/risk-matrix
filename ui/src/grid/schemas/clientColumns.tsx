// The columns that belong to more than one position: to the client, to one segment of the client, to all positions of a
// client in one underlying, or to the whole broker account. The table counts each such figure once.
import type { Value } from '@/grid/core/expr'
import type { GridColumn } from '@/grid/core/gridColumn'
import { fmtClock } from '@/lib/format'
import type { AccountRow, ClientRow, MarginRow, PeakRow, PositionRow } from '@/lib/live/rows'
import { SEGMENTS } from '@/lib/server/words.gen'

type Column = GridColumn<PositionRow>
type Read<V> = (r: PositionRow) => V

const amount = (id: string, header: string, width: number, value: Read<number | null>, more?: Partial<Column>): Column => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  width,
  value,
  ...more,
})
/** A figure of the client that belongs to one part of it, on every row of that part. */
const ofPart = (id: string, header: string, width: number, value: Read<number | null>, more: Partial<Column>) => amount(id, header, width, value, { entity: true, ...more })

// ── figures of the client as a whole ──
/** The plain parts of a column, which are the same in a table of clients and in one of positions. */
type Figure = Pick<GridColumn<ClientRow>, 'id' | 'header' | 'kind' | 'decimals' | 'money' | 'width' | 'colour' | 'summary' | 'hint'> & { value: (c: ClientRow) => Value }

const ofClient = (id: string, header: string, width: number, value: (c: ClientRow) => number | null, more?: Partial<Figure>): Figure => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  width,
  value,
  ...more,
})
const ofMargin = (read: (m: MarginRow) => number | null) => (c: ClientRow) => (c.margin ? read(c.margin) : null)
const peakAt = (peak: PeakRow | null | undefined) => (peak ? fmtClock(peak.at) : null)

/** For a table with one row for each client. */
export const clientFigures: readonly Figure[] = [
  { id: 'account', header: 'Broker account', width: 120, value: (c) => c.brokerAccount, hint: 'The clients of one account count as one at the exchange.' },
  { id: 'used', header: 'Margin used', kind: 'number', decimals: 1, width: 100, summary: 'max', value: (c) => c.used, hint: 'In percent of the funds.' },
  ofClient('margin', 'Margin', 110, ofMargin((m) => m.total)),
  ofClient('span', 'SPAN margin', 110, ofMargin((m) => m.span)),
  ofClient('exposure_margin', 'Exposure margin', 125, ofMargin((m) => m.exposure)),
  ofClient('additional', 'Additional margin', 130, ofMargin((m) => m.additional)),
  ofClient('tender', 'Tender margin', 115, ofMargin((m) => m.tender)),
  ofClient('cash_margin', 'Cash margin', 110, ofMargin((m) => m.cash)),
  ofClient('delivery', 'Delivery margin', 120, ofMargin((m) => m.delivery), { hint: 'It is not part of the margin.' }),
  ofClient('tomorrow', 'Next day margin', 130, ofMargin((m) => m.tomorrow), { hint: 'When today’s expiries are gone.' }),
  ofClient('peak', 'Peak margin', 120, ofMargin((m) => m.peak?.margin ?? null)),
  { id: 'peak_at', header: 'Peak time', width: 120, value: (c) => peakAt(c.margin?.peak) },
  ofClient('ad_hoc', 'Ad hoc', 95, (c) => c.adHoc),
  ofClient('ledger', 'Ledger', 100, (c) => c.ledger),
  ofClient('funds', 'Funds', 110, (c) => c.funds, { hint: 'Ledger and ad hoc together.' }),
  ofClient('available', 'Available', 110, (c) => c.available, { colour: 'pnl', hint: 'Funds less margin.' }),
  ofClient('booked', 'Booked', 100, (c) => c.booked, { colour: 'pnl', hint: 'Gained this month in contracts that have expired.' }),
]

// ── margin of the client in one underlying ──
const underlyingOf = (r: PositionRow) => String(r.instrument?.underlying.id ?? '')
const clientAndUnderlying = (r: PositionRow) => `${r.client.code}|${underlyingOf(r)}`
const inUnderlying = (r: PositionRow) => (r.instrument && r.client.margin?.underlyings.get(r.instrument.underlying.id)) ?? null
const aloneOf = (r: PositionRow) => (r.instrument && r.client.margin?.alone.get(r.instrument.id)) ?? null

const NOT_A_SUM = 'The underlyings do not add up to the client: delivery and the margins that the exchange asks at least are the client’s own.'

/** Among positions, the margin of the client has a finer figure on every level below the client. */
const MARGIN_BELOW_A_CLIENT: Partial<Column> = {
  finer: { part: underlyingOf, value: (r) => inUnderlying(r)?.margin ?? null },
  ownValue: aloneOf,
  hint: `Below a client: its margin in that underlying. On a position: its margin if it were the only one. ${NOT_A_SUM}`,
}
const amongPositions = ({ value, ...figure }: Figure): Column => ({
  ...figure,
  entity: true,
  value: (r) => value(r.client),
  ...(figure.id === 'margin' ? MARGIN_BELOW_A_CLIENT : {}),
})

// ── figures of the broker account ──
const accountOf = (r: PositionRow) => r.client.brokerAccount ?? r.client.code
const ofAccount = (id: string, header: string, width: number, read: (a: AccountRow) => number, hint: string) =>
  amount(id, header, width, (r) => (r.client.account ? read(r.client.account) : null), { unitOf: accountOf, summary: 'none', hint })

// ── margins of one segment ──
function segmentColumns({ code, name }: (typeof SEGMENTS)[number]): Column[] {
  const read = (r: PositionRow) => (r.instrument?.segment === code ? r.client.margin?.segments.get(code) : undefined)
  const id = code.toLowerCase()
  const more = { entityPart: (r: PositionRow) => r.instrument?.segment ?? '' }
  return [
    ofPart(`${id}_margin`, `${name} margin`, 130, (r) => read(r)?.margin ?? null, more),
    ofPart(`${id}_peak`, `${name} peak margin`, 150, (r) => read(r)?.peak?.margin ?? null, more),
  ]
}

export const clientColumns: Column[] = [
  ...clientFigures.map(amongPositions),

  amount('underlying_margin', 'Underlying margin', 130, (r) => inUnderlying(r)?.margin ?? null, { unitOf: clientAndUnderlying, summary: 'none', hint: NOT_A_SUM }),
  amount('alone', 'Standalone margin', 135, aloneOf, { summary: 'none', hint: 'What the position would need if it were the only one.' }),
  amount('hedge', 'Hedge benefit', 120, (r) => inUnderlying(r)?.saved ?? null, {
    unitOf: clientAndUnderlying,
    summary: 'none',
    hint: 'What the client’s positions in the underlying save each other.',
  }),

  ofAccount('exchange_margin', 'Exchange margin', 125, (a) => a.margin, 'What the exchange asks of the whole broker account.'),
  ofAccount('netting', 'Netting benefit', 120, (a) => a.savedByNetting, 'What opposite positions of the account’s clients save.'),
  ofAccount('cross_margin', 'Cross margin benefit', 150, (a) => a.savedByCrossMargin, 'What futures and options of related underlyings save each other.'),

  ...SEGMENTS.flatMap(segmentColumns),
]
