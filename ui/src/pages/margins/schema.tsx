// The columns of the tables of margins.
import { StatusBadge } from '@/components/app/badges'
import { ordered } from '@/grid/core/columnOrder'
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import { clientFigures } from '@/grid/schemas/clientColumns'
import { concernsOf } from '@/grid/schemas/clientMarks'
import { fmtClock, priceDecimals } from '@/lib/format'
import type { AccountRow, ClientRow } from '@/lib/live/rows'
import type { DeliveryLine, KeptLine, KeptMoment } from '@/lib/server/types'
import { segmentName } from '@/lib/words'
import { doubtOf, momentName, oneByOne, type Concentration } from './rules'

const largestFirst = (id: string): Partial<SheetBody> => ({ tables: { [ROWS_TABLE]: { sorting: [{ id, desc: true }] } } })
export const MOST_USED_FIRST = largestFirst('used')
export const LARGEST_SHARE_FIRST = largestFirst('share')
export const LARGEST_PEAK_FIRST = largestFirst('peak')
export const LARGEST_MARGIN_FIRST = largestFirst('margin')

const rupees = <T,>(id: string, header: string, width: number, value: (r: T) => number | null, more?: Partial<GridColumn<T>>): GridColumn<T> => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  width,
  value,
  ...more,
})
const number = (text: string | null | undefined) => (text === null || text === undefined ? null : Number(text))

// ── every client ──
const aboutTheClient: GridColumn<ClientRow>[] = [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (c) => c.code },
  { id: 'name', header: 'Name', width: 170, value: (c) => c.name || null },
  { id: 'gaps', header: 'What is missing', width: 260, value: (c) => concernsOf(c).gaps.join('. ') || null },
]
export const clientsSchema = ordered(
  [...aboutTheClient, ...clientFigures],
  [
    ['client'],
    ['name'],
    ['used'],
    ['margin'],
    ['funds'],
    ['available'],
    ['span'],
    ['exposure_margin'],
    ['additional'],
    ['cash_margin'],
    ['tender', undefined, false],
    ['delivery'],
    ['tomorrow'],
    ['peak'],
    ['peak_at'],
    ['account'],
    ['gaps'],
  ],
)

// ── a client's underlyings ──
export const underlyingsSchema: GridColumn<Concentration>[] = [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.client.code },
  { id: 'name', header: 'Name', width: 170, value: (r) => r.client.name || null },
  { id: 'underlying', header: 'Underlying', width: 130, value: (r) => r.symbol },
  { id: 'share', header: 'Percent of the margin', kind: 'number', decimals: 1, width: 150, summary: 'none', value: (r) => r.share },
  rupees('margin', 'Margin', 120, (r) => r.margin),
  rupees('hedge', 'Hedge benefit', 120, (r) => r.saved, { hint: 'What the client’s positions in the underlying save each other.' }),
  rupees('client_margin', 'Margin of the client', 150, (r) => r.client.margin?.total ?? null),
  rupees('funds', 'Funds', 120, (r) => r.client.funds),
]

// ── what was kept of a day ──
export const peaksSchema = (moments: readonly KeptMoment[], isTogether: boolean): GridColumn<KeptLine>[] => [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.who },
  { id: 'name', header: 'Name', width: 170, value: (r) => r.name },
  rupees('peak', 'Peak margin', 120, (r) => number(r.peak?.margin)),
  { id: 'peak_at', header: 'Peak time', width: 100, value: (r) => (r.peak ? fmtClock(r.peak.at) : null) },
  rupees('funds', 'Funds', 120, (r) => number(r.funds), { hint: 'Ledger and ad hoc together, on that day.' }),
  // the funds stand for all segments, so against one of them they say nothing
  ...(isTogether ? [rupees<KeptLine>('shortfall', 'Not covered', 120, (r) => number(r.shortfall), { hint: 'How much of the peak was more than the funds.' })] : []),
  ...moments.map((moment, i) => rupees<KeptLine>(`moment.${i + 1}`, momentName(moment), 120, (r) => number(r.samples[i]?.margin))),
  { id: 'doubt', header: 'About the figures', width: 280, value: (r) => doubtOf(r, moments) },
  // all segments together follow several files
  ...(isTogether ? [] : [{ id: 'file', header: 'Margin file', width: 220, value: (r: KeptLine) => r.peak?.file ?? null }]),
]

// ── deliveries ──
const WHY_NOT: Record<'price' | 'rate', string> = { price: 'The share has no price', rate: 'The share has no cash margin' }
const missingIn = (r: DeliveryLine) => (r.price === null ? WHY_NOT.price : r.margin === null ? WHY_NOT.rate : null)
const direction = (r: DeliveryLine) => (r.shares === null ? null : Number(r.shares) < 0 ? 'Delivers' : 'Gets')
const percent = (id: string, header: string, width: number, value: (r: DeliveryLine) => string | null, hint: string): GridColumn<DeliveryLine> => ({
  id,
  header,
  kind: 'number',
  decimals: 2,
  width,
  summary: 'none',
  value: (r) => number(value(r)),
  hint,
})

export const deliverySchema: GridColumn<DeliveryLine>[] = [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.client },
  { id: 'name', header: 'Name', width: 170, value: (r) => r.name },
  { id: 'underlying', header: 'Share', width: 130, value: (r) => r.underlying },
  { id: 'expiry', header: 'Expiry', kind: 'date', width: 104, value: (r) => r.expiry },
  { id: 'days', header: 'Trading days left', kind: 'int', width: 130, summary: 'none', value: (r) => r.trading_days_left },
  { id: 'direction', header: 'Delivery', width: 90, value: direction },
  { id: 'shares', header: 'Shares', kind: 'int', width: 90, summary: 'none', value: (r) => (r.shares === null ? null : Math.abs(Number(r.shares))) },
  { id: 'price', header: 'Price', kind: 'number', width: 100, live: true, summary: 'none', rowDecimals: (r) => priceDecimals(r.segment), value: (r) => number(r.price) },
  percent('rate', 'Cash margin percent', 150, (r) => r.rate, 'What the exchange asks for the share itself.'),
  percent('step', 'Percent due now', 130, (r) => r.step, 'How much of the cash margin is due this many trading days before the expiry.'),
  rupees('margin', 'Delivery margin', 130, (r) => number(r.margin)),
  { id: 'missing', header: 'What is missing', width: 210, value: missingIn, render: (r) => missingIn(r) && <StatusBadge tone="warning">{missingIn(r)}</StatusBadge> },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.segment) },
  { id: 'charged', header: 'Shares with margin', kind: 'int', width: 140, defaultHidden: true, summary: 'none', value: (r) => number(r.charged) },
]

// ── broker accounts ──
export const accountsSchema = (names: ReadonlyMap<string, string>): GridColumn<AccountRow>[] => [
  { id: 'account', header: 'Broker account', width: 130, frozen: true, value: (a) => a.code },
  { id: 'name', header: 'Name', width: 200, value: (a) => names.get(a.code) ?? null },
  rupees('margin', 'Exchange margin', 140, (a) => a.margin, { hint: 'What the exchange asks of the whole account.' }),
  rupees('one_by_one', 'Clients one by one', 150, oneByOne, { hint: 'What its clients need when nobody’s positions help another one’s.' }),
  rupees('netting', 'Netting benefit', 140, (a) => a.savedByNetting, { hint: 'What opposite positions of the account’s clients save.' }),
  rupees('cross_margin', 'Cross margin benefit', 160, (a) => a.savedByCrossMargin, { hint: 'What futures and options of related underlyings save each other.' }),
  {
    id: 'state',
    header: 'State',
    width: 130,
    value: (a) => (a.isComplete ? 'Complete' : 'Not complete'),
    render: (a) => <StatusBadge tone={a.isComplete ? 'success' : 'warning'}>{a.isComplete ? 'Complete' : 'Not complete'}</StatusBadge>,
  },
]
