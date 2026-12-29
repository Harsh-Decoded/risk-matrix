// The columns of the page Contracts. Prices are those of the trading day before.
import type { GridColumn } from '@/grid/core/gridColumn'
import { priceDecimals } from '@/lib/format'
import { segmentName } from '@/lib/words'
import type { ContractLine } from '@/lib/server/types'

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

export const contractsSchema: GridColumn<ContractLine>[] = [
  { id: 'contract', header: 'Contract', width: 230, frozen: true, value: (r) => r.contract },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => segmentName(r.segment) },
  { id: 'kind', header: 'Kind', width: 70, value: (r) => r.kind },
  { id: 'expiry', header: 'Expiry', kind: 'date', width: 104, value: (r) => r.expiry },
  price('strike', 'Strike', (r) => r.strike),
  { id: 'side', header: 'Call or put', width: 90, value: (r) => r.side },
  { id: 'lot_size', header: 'Lot size', kind: 'int', width: 80, summary: 'none', value: (r) => r.lot_size },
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
