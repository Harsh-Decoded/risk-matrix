// Live figures as the pages read them: money in rupees, prices in the currency of the contract. Every row is the same
// object for as long as nothing in it changes, so a table draws only what is new.
import type { LiveUsage } from '@/lib/server/types'

export type Underlying = { id: number; symbol: string; price: number | null }

/** The SPAN file that the margins of a segment are calculated with. */
export type MarginFile = {
  segment: string
  /** null while there is none */
  name: string | null
  /** of the trading day before, because the day has none yet */
  isOld: boolean
}

/** A contract with what it costs now. */
export type Instrument = {
  id: number
  /** such as NSEFO */
  segment: string
  underlying: Underlying
  kind: 'option' | 'future' | 'share'
  name: string
  series: string | null
  /** YYYY-MM-DD */
  expiry: string | null
  strike: number | null
  side: string | null
  lotSize: number
  /** of the trading day before */
  previous: number | null
  /** what every position in it is valued at */
  price: number | null
  /** in words */
  priceFrom: string
  /** in % a year */
  volatility: number | null
}

/** What the exchange asks of a broker account, whose clients it knows as one. */
export type AccountRow = {
  code: string
  margin: number
  isComplete: boolean
  savedByNetting: number
  savedByCrossMargin: number
}

export type PeakRow = { margin: number; at: number; isComplete: boolean }

export type MarginRow = {
  isComplete: boolean
  /** why it is not, in words */
  missing: readonly string[]
  total: number
  span: number
  exposure: number
  additional: number
  tender: number
  cash: number
  /** in no total */
  delivery: number
  tomorrow: number
  peak: PeakRow | null
  /** by segment */
  segments: ReadonlyMap<string, { margin: number; peak: PeakRow | null }>
  /** by underlying, all segments together; `saved` is what its positions save each other */
  underlyings: ReadonlyMap<number, { margin: number; saved: number | null }>
  /** by contract: what the position would need if it were the only one */
  alone: ReadonlyMap<number, number | null>
}

export type ClientRow = {
  code: string
  name: string
  brokerAccount: string | null
  account: AccountRow | null
  /** no client in the list has this code */
  isPending: boolean
  /** false when some positions are known to be missing */
  isComplete: boolean
  dayMtm: number
  tradesMtm: number
  /** with what is booked */
  monthMtm: number
  /** gained this month in contracts that have expired */
  booked: number
  /** how many there are */
  positions: number
  /** positions without a price or a rate */
  inDoubt: number
  ledger: number | null
  adHoc: number | null
  /** both together */
  funds: number | null
  /** null while margins are not known */
  margin: MarginRow | null
  /** funds less margin */
  available: number | null
  /** margin in % of the funds */
  used: number | null
  limits: readonly LiveUsage[]
}

/** With the name, when the client list has one. */
export const clientLabel = (c: ClientRow) => (c.name ? `${c.code} · ${c.name}` : c.code)

export type PositionRow = {
  key: string
  client: ClientRow
  /** null in a row that only stands for a client without positions */
  instrument: Instrument | null
  carried: number
  bought: number
  sold: number
  net: number
  lots: number | null
  /** where the open quantity breaks even */
  average: number | null
  isInDoubt: boolean
  dayMtm: number | null
  tradesMtm: number | null
  monthMtm: number | null
  buyValue: number | null
  sellValue: number | null
  cost: number | null
  value: number | null
  exposure: number | null
  delta: number | null
  gamma: number | null
  theta: number | null
  vega: number | null
}
