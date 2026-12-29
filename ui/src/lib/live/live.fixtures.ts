// A small made-up book for the tests.
import type { LiveBook, LiveContract, LiveMargin, LivePosition, LiveState } from '@/lib/server/types'

export const contract = (id: number, more: Partial<LiveContract> = {}): LiveContract => ({
  id,
  segment: 'NSEFO',
  underlying: 7,
  kind: 'option',
  series: '',
  expiry: '2026-12-29',
  strike: 1_000_000,
  side: 'CE',
  lot_size: 50,
  multiplier: 1,
  previous: 95_0000,
  ...more,
})

export const position = (id: number, carried: number, bought: number, sold: number, dayMtm: number | null): LivePosition => [
  id,
  carried,
  bought,
  sold,
  90_0000,
  dayMtm === null,
  dayMtm === null ? null : [dayMtm, 0, dayMtm * 2, 0, 0, 0, 0, 0],
  [1, 0, 0, 0],
]

export const margin = (more: Partial<LiveMargin> = {}): LiveMargin => ({
  complete: true,
  missing: [],
  total: { total: 90_000_00, span: 60_000_00, exposure: 30_000_00, additional: 0, tender: 0, cash: 0, delivery: 0 },
  tomorrow: 0,
  peak: null,
  segments: [],
  underlyings: [],
  alone: [],
  ...more,
})

export const state = (more: Partial<LiveState> = {}): LiveState => ({
  name: 'First',
  broker_account: '',
  pending: false,
  complete: true,
  booked: 0,
  funds: { ledger: 100_000_00, ad_hoc: 0 },
  margin: null,
  limits: [],
  ...more,
})

export const news = (more: Partial<LiveBook> = {}): LiveBook => ({
  type: 'book',
  whole: false,
  day: '2026-12-29',
  at: 1,
  missing_sources: [],
  contracts: [],
  underlyings: [],
  marks: [],
  clients: [],
  accounts: null,
  margin_files: null,
  ...more,
})

const mark = (id: number, price: number | null) => ({ contract: id, price, price_from: price === null ? '' : 'last trade', volatility: null, volatility_from: '' })

/** Two contracts of one underlying; C1 has both, C2 has the first, C3 has only funds. */
export const whole = (): LiveBook =>
  news({
    whole: true,
    contracts: [contract(1), contract(2, { kind: 'future', side: '', strike: 0 })],
    underlyings: [{ id: 7, symbol: 'ABC', price: 101_5000 }],
    marks: [mark(1, 100_0000), mark(2, 102_5000)],
    clients: [
      { code: 'C1', positions: [position(1, 100, 50, 0, 500_00), position(2, -50, 0, 0, -200_00)], gone: [], state: state({ broker_account: 'A1', booked: 10_00 }) },
      { code: 'C2', positions: [position(1, 0, 50, 50, 0)], gone: [], state: state({ name: 'Second', broker_account: 'A1' }) },
      { code: 'C3', positions: [], gone: [], state: state({ name: 'Third' }) },
    ],
    accounts: { all: [{ code: 'A1', margin: 5_00, complete: true, saved_by_netting: 1_00, saved_by_cross_margin: 0 }] },
  })

export { mark }
