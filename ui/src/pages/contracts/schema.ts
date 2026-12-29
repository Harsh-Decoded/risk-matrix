// The columns of the two tables of contracts.
import type { GridColumn } from '@/grid/core/gridColumn'
import { priceDecimals } from '@/lib/format'
import { capital, segmentName } from '@/lib/words'
import type { ContractLine, LotLine, LotParts } from '@/lib/server/types'

const amount = (text: string | null) => (text === null ? null : Number(text))
const price = (id: string, header: string, value: (r: ContractLine) => string | null): GridColumn<ContractLine> => ({
  id,
  header,
  kind: 'number',
  width: 100,
  summary: 'none',
  rowDecimals: (r) => priceDecimals(r.segment),
  value: (r) => amount(value(r)),
})

const whatItIs: GridColumn<ContractLine>[] = [
  { id: 'contract', header: 'Contract', width: 230, frozen: true, value: (r) => r.contract },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.segment) },
  { id: 'kind', header: 'Kind', width: 70, value: (r) => r.kind },
  { id: 'expiry', header: 'Expiry', kind: 'date', width: 104, value: (r) => r.expiry },
  price('strike', 'Strike', (r) => r.strike),
  { id: 'side', header: 'Call or put', width: 90, value: (r) => r.side },
  { id: 'lot_size', header: 'Lot size', kind: 'int', width: 80, summary: 'none', value: (r) => r.lot_size },
]

/** Prices are those of the trading day before. */
export const contractsSchema: GridColumn<ContractLine>[] = [
  ...whatItIs,
  price('close', 'Close', (r) => r.close),
  price('settlement', 'Settlement', (r) => r.settlement),
  { id: 'open_interest', header: 'Open interest', kind: 'int', width: 110, summary: 'none', value: (r) => r.open_interest },
  { id: 'token', header: 'Token', kind: 'id', width: 90, value: (r) => r.token },
  { id: 'name', header: 'Name', width: 240, value: (r) => r.name },
  { id: 'isin', header: 'ISIN', width: 120, value: (r) => r.isin },
  { id: 'symbol', header: 'Symbol', width: 120, defaultHidden: true, value: (r) => r.symbol },
  { id: 'series', header: 'Series', width: 70, defaultHidden: true, value: (r) => r.series },
  { id: 'underlying', header: 'Underlying', width: 120, defaultHidden: true, value: (r) => r.underlying },
  { ...price('tick_size', 'Tick size', (r) => r.tick_size), defaultHidden: true },
  { ...price('multiplier', 'Multiplier', (r) => r.multiplier), defaultHidden: true, hint: 'What a quantity of 1 gains when the price rises by 1.' },
]

type Side = 'bought' | 'sold'
const rupees = (id: string, header: string, width: number, value: (r: LotLine) => string | null, isHidden = false): GridColumn<LotLine> => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  width,
  summary: 'none',
  defaultHidden: isHidden,
  // a lot of a share is one share
  rowDecimals: (r) => (r.kind === 'Share' ? 2 : undefined),
  value: (r) => amount(value(r)),
})
const PARTS: readonly { part: Exclude<keyof LotParts, 'missing' | 'total'>; header: string }[] = [
  { part: 'span', header: 'SPAN margin' },
  { part: 'exposure', header: 'exposure margin' },
  { part: 'additional', header: 'additional margin' },
  { part: 'cash', header: 'cash margin' },
]
const partsOf = (side: Side, name: string) => PARTS.map(({ part, header }) => rupees(`${side}.${part}`, `${name}, ${header}`, 170, (r) => r[side][part], part === 'additional' || part === 'cash'))
const percentOf = (side: Side, header: string): GridColumn<LotLine> => ({
  id: `${side}.percent`,
  header,
  kind: 'number',
  decimals: 1,
  width: 140,
  summary: 'none',
  hint: 'The margin in percent of what the lot stands for.',
  value: (r) => (r[side].total === null || !Number(r.value) ? null : (Number(r[side].total) / Number(r.value)) * 100),
})

/** Without a margin, the reason stands in a column of its own. */
const missingIn = ({ bought, sold }: LotLine) => {
  const reasons = new Set([bought.missing, sold.missing].filter((reason) => reason !== null))
  return reasons.size === 0 ? null : capital([...reasons].join(', '))
}

export const lotMarginsSchema: GridColumn<LotLine>[] = [
  ...whatItIs,
  rupees('value', 'Value of a lot', 120, (r) => r.value),
  rupees('bought', 'Margin bought', 120, (r) => r.bought.total),
  rupees('sold', 'Margin sold', 120, (r) => r.sold.total),
  percentOf('bought', 'Bought percent'),
  percentOf('sold', 'Sold percent'),
  ...partsOf('bought', 'Bought'),
  ...partsOf('sold', 'Sold'),
  { id: 'missing', header: 'What is missing', width: 260, value: missingIn },
]
