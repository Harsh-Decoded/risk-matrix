// The columns that belong to more than one position: to the client, to one segment of the client, to all positions of a
// client in one underlying, or to the whole broker account. The table counts each such figure once.
import type { GridColumn } from '@/grid/core/gridColumn'
import { fmtClock } from '@/lib/format'
import type { AccountRow, MarginRow, PeakRow, PositionRow } from '@/lib/live/rows'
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
/** A figure of the client, on every row of the client. */
const ofClient = (id: string, header: string, width: number, value: Read<number | null>, more?: Partial<Column>) =>
  amount(id, header, width, value, { entity: true, ...more })
const ofMargin = (read: (m: MarginRow) => number | null) => (r: PositionRow) => (r.client.margin ? read(r.client.margin) : null)

const peakAt = (peak: PeakRow | null | undefined) => (peak ? fmtClock(peak.at) : null)

// ── margin of the client in one underlying ──
const underlyingOf = (r: PositionRow) => String(r.instrument?.underlying.id ?? '')
const clientAndUnderlying = (r: PositionRow) => `${r.client.code}|${underlyingOf(r)}`
const inUnderlying = (r: PositionRow) => (r.instrument && r.client.margin?.underlyings.get(r.instrument.underlying.id)) ?? null
const aloneOf = (r: PositionRow) => (r.instrument && r.client.margin?.alone.get(r.instrument.id)) ?? null

const NOT_A_SUM = 'The underlyings do not add up to the client: delivery and the margins that the exchange asks at least are the client’s own.'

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
    ofClient(`${id}_margin`, `${name} margin`, 130, (r) => read(r)?.margin ?? null, more),
    ofClient(`${id}_peak`, `${name} peak margin`, 150, (r) => read(r)?.peak?.margin ?? null, more),
  ]
}

export const clientColumns: Column[] = [
  { id: 'account', header: 'Broker account', width: 120, entity: true, value: (r) => r.client.brokerAccount, hint: 'The clients of one account count as one at the exchange.' },
  { id: 'used', header: 'Margin used', kind: 'number', decimals: 1, width: 100, entity: true, summary: 'max', value: (r) => r.client.used, hint: 'In percent of the funds.' },
  ofClient('margin', 'Margin', 110, ofMargin((m) => m.total), {
    finer: { part: underlyingOf, value: (r) => inUnderlying(r)?.margin ?? null },
    ownValue: aloneOf,
    hint: `Below a client: its margin in that underlying. On a position: its margin if it were the only one. ${NOT_A_SUM}`,
  }),
  ofClient('span', 'SPAN margin', 110, ofMargin((m) => m.span)),
  ofClient('exposure_margin', 'Exposure margin', 125, ofMargin((m) => m.exposure)),
  ofClient('additional', 'Additional margin', 130, ofMargin((m) => m.additional)),
  ofClient('tender', 'Tender margin', 115, ofMargin((m) => m.tender)),
  ofClient('cash_margin', 'Cash margin', 110, ofMargin((m) => m.cash)),
  ofClient('delivery', 'Delivery margin', 120, ofMargin((m) => m.delivery), { hint: 'It is not part of the margin.' }),
  ofClient('tomorrow', 'Next day margin', 130, ofMargin((m) => m.tomorrow), { hint: 'When today’s expiries are gone.' }),
  ofClient('peak', 'Peak margin', 120, ofMargin((m) => m.peak?.margin ?? null)),
  { id: 'peak_at', header: 'Peak time', width: 120, entity: true, value: (r) => peakAt(r.client.margin?.peak) },
  ofClient('ad_hoc', 'Ad hoc', 95, (r) => r.client.adHoc),
  ofClient('ledger', 'Ledger', 100, (r) => r.client.ledger),
  ofClient('funds', 'Funds', 110, (r) => r.client.funds, { hint: 'Ledger and ad hoc together.' }),
  ofClient('available', 'Available', 110, (r) => r.client.available, { colour: 'pnl', hint: 'Funds less margin.' }),
  ofClient('booked', 'Booked', 100, (r) => r.client.booked, { colour: 'pnl', hint: 'Gained this month in contracts that have expired.' }),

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
