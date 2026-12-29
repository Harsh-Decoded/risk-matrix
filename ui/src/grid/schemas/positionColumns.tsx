// The columns of a position: its contract, quantities, prices, money and Greeks.
import type { GridColumn } from '@/grid/core/gridColumn'
import type { Instrument, PositionRow } from '@/lib/live/rows'
import { segmentName } from '@/lib/words'

type Column = GridColumn<PositionRow>

const KINDS: Record<Instrument['kind'], string> = { option: 'Option', future: 'Future', share: 'Share' }

const of = <V,>(read: (i: Instrument) => V) => (r: PositionRow) => (r.instrument ? read(r.instrument) : null)
/** Currency contracts have prices with four decimals. */
const priceDecimals = (r: PositionRow) => (r.instrument?.segment === 'NSECD' ? 4 : undefined)

const text = (id: string, header: string, width: number, value: Column['value']): Column => ({ id, header, width, value })
const quantity = (id: string, header: string, width: number, value: Column['value']): Column => ({ id, header, kind: 'int', width, value })
const price = (id: string, header: string, width: number, value: Column['value']): Column => ({
  id,
  header,
  kind: 'number',
  rowDecimals: priceDecimals,
  width,
  summary: 'none',
  value,
})
const money = (id: string, header: string, width: number, value: Column['value']): Column => ({ id, header, kind: 'number', decimals: 0, money: true, width, value })
const result = (id: string, header: string, width: number, value: Column['value'], more?: Partial<Column>): Column => ({
  ...money(id, header, width, value),
  colour: 'pnl',
  ...more,
})
const greek = (id: string, header: string, decimals: number, value: Column['value'], hint?: string): Column => ({ id, header, kind: 'number', decimals, width: 80, value, hint })
/** An amount of today's trades: nothing when there were none. */
const ofTrades = (amount: number | null, quantity: number) => (quantity === 0 ? null : amount)

/** Where a price comes from, when it is not the last trade of the day: a word in the cell, the whole of it on hover. */
const PRICE_TAGS: Record<string, string> = {
  "today's close": 'close',
  'last trade of an earlier day': 'old',
  theoretical: 'theory',
  'previous settlement': 'previous',
  'previous close': 'previous',
}

export const positionColumns: Column[] = [
  { ...text('client', 'Client', 90, (r) => r.client.code), frozen: true },
  { ...text('name', 'Name', 160, (r) => r.client.name || null), entity: true },
  { ...text('scrip', 'Scrip', 200, of((i) => i.name)), frozen: true },
  text('underlying', 'Underlying', 112, of((i) => i.underlying.symbol)),
  text('segment', 'Segment', 100, of((i) => segmentName(i.segment))),
  text('kind', 'Kind', 80, of((i) => KINDS[i.kind])),
  text('side', 'Type', 70, of((i) => i.side)),
  price('strike', 'Strike', 100, of((i) => i.strike)),
  { id: 'expiry', header: 'Expiry', kind: 'date', width: 110, value: of((i) => i.expiry) },
  text('series', 'Series', 70, of((i) => i.series)),
  { ...quantity('lot_size', 'Lot size', 80, of((i) => i.lotSize)), summary: 'none' },

  quantity('net', 'Net qty', 90, (r) => r.instrument && r.net),
  { id: 'lots', header: 'Net lots', kind: 'number', width: 80, value: (r) => r.lots },
  quantity('carried', 'Carried qty', 100, (r) => r.instrument && r.carried),
  quantity('bought', 'Bought today', 110, (r) => r.instrument && r.bought),
  quantity('sold', 'Sold today', 100, (r) => r.instrument && r.sold),

  { ...price('average', 'Average', 90, (r) => r.average), hint: 'Where the open quantity breaks even.' },
  {
    ...price('price', 'Price', 110, of((i) => i.price)),
    live: true,
    hint: 'What the position is valued at.',
    render: (r, cell) => {
      const from = r.instrument?.priceFrom
      const tag = from && from !== 'last trade' ? (PRICE_TAGS[from] ?? 'own') : null
      return (
        <span title={from}>
          {cell.text}
          {tag && <span className="ml-1 font-sans text-[10px] text-warning">{tag}</span>}
        </span>
      )
    },
  },
  price('previous', 'Previous price', 110, of((i) => i.previous)),
  { ...price('underlying_price', 'Underlying price', 120, of((i) => i.underlying.price)), live: true },
  { id: 'volatility', header: 'Volatility', kind: 'number', width: 84, summary: 'none', value: of((i) => i.volatility), hint: 'In percent a year.' },

  result('mtm', 'MTM', 110, (r) => r.dayMtm, { entityValue: (r) => r.client.dayMtm, hint: 'Since the previous close.' }),
  result('trades_mtm', 'Intraday MTM', 110, (r) => r.tradesMtm, { entityValue: (r) => r.client.tradesMtm, hint: 'Of today’s trades alone.' }),
  result('month_mtm', 'Monthly MTM', 120, (r) => r.monthMtm, {
    entityValue: (r) => r.client.monthMtm,
    hint: 'Since the opening file. A client’s figure includes what is booked in expired contracts.',
  }),
  { ...money('value', 'Value', 110, (r) => r.value), hint: 'Below zero when sold.' },
  { ...money('cost', 'Cost', 110, (r) => r.cost), hint: 'Of the open quantity. Below zero when money came in.' },
  { ...money('exposure', 'Exposure', 120, (r) => r.exposure), hint: 'What the position is worth now, whether it is bought or sold.' },
  money('buy_value', 'Bought value', 110, (r) => ofTrades(r.buyValue, r.bought)),
  money('sell_value', 'Sold value', 110, (r) => ofTrades(r.sellValue, r.sold)),
  money('turnover', 'Turnover', 110, (r) => (r.buyValue === null || r.sellValue === null ? null : ofTrades(r.buyValue + r.sellValue, r.bought + r.sold))),

  greek('delta', 'Delta', 2, (r) => r.delta),
  greek('gamma', 'Gamma', 4, (r) => r.gamma),
  greek('theta', 'Theta', 1, (r) => r.theta, 'For one day.'),
  greek('vega', 'Vega', 1, (r) => r.vega, 'For one point of volatility.'),
]
