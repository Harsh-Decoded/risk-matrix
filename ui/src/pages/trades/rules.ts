// The trades of the day as the server tells them: the whole list first, then what changed. And how the state of an order
// system is said.
import type { Tone } from '@/components/app/badges'
import { istTime } from '@/lib/format'
import type { DayTrades, OrderSource, TradedContract } from '@/lib/server/types'

/** A trade that counts. The object stays the same for as long as it does. */
export type TradeRow = {
  id: number
  /** in India; nothing when the file has none */
  time: string | null
  source: string
  /** nothing when nobody in the client list has the trade ID */
  client: string | null
  tradeId: string
  contract: TradedContract
  side: string
  quantity: number
  price: number
  /** in rupees; nothing when the price is in another currency */
  value: number | null
  number: string | null
}

export type TradeList = {
  day: string | null
  list: string
  last: number
  contracts: ReadonlyMap<number, TradedContract>
  /** in the order in which they became known */
  rows: TradeRow[]
}

export const NO_TRADES: TradeList = { day: null, list: '', last: 0, contracts: new Map(), rows: [] }

/** The list with the news in it. The rows are the same array when none of them changed. */
export function withNews(had: TradeList, news: DayTrades): TradeList {
  const before = news.is_start ? NO_TRADES : had
  const head = { day: news.day, list: news.list, last: news.last }
  if (!news.is_start && news.trades.length === 0 && news.gone.length === 0) return { ...before, ...head }
  const contracts = new Map(before.contracts)
  for (const c of news.contracts) contracts.set(c.id, c)
  const again = new Set([...news.gone, ...news.trades.map((t) => t.id)])
  const rows = before.rows.filter((r) => !again.has(r.id))
  for (const t of news.trades) {
    const contract = contracts.get(t.contract)
    if (!contract) throw new Error('The server sent a trade without its contract.')
    const price = Number(t.price)
    const worth = contract.rupees_per_point === null ? null : Number(contract.rupees_per_point)
    rows.push({
      id: t.id,
      time: t.at && istTime(t.at),
      source: t.source,
      client: t.client,
      tradeId: t.trade_id,
      contract,
      side: t.side,
      quantity: t.quantity,
      price,
      value: worth === null ? null : t.quantity * price * worth,
      number: t.number,
    })
  }
  return { ...head, contracts, rows }
}

/** Asks until there is nothing more to tell. */
export async function readOn(had: TradeList, ask: (path: string) => Promise<DayTrades>): Promise<TradeList> {
  for (let list = had; ; ) {
    const news = await ask(`/api/trades?list=${list.list}&after=${list.last}`)
    list = withNews(list, news)
    if (!news.has_more) return list
  }
}

export type TradeSum = {
  trades: number
  /** in rupees */
  bought: number
  sold: number
  /** how many different ones; trade IDs where the client is not known */
  clients: number
}

/** Of all trades, of each order system by name, and of the trades that belong to no client. */
export function sumsOf(rows: readonly TradeRow[]): { all: TradeSum; sources: [string, TradeSum][]; nobody: TradeSum } {
  const empty = () => ({ sum: { trades: 0, bought: 0, sold: 0, clients: 0 }, clients: new Set<string>() })
  const [all, nobody, sources] = [empty(), empty(), new Map<string, ReturnType<typeof empty>>()]
  for (const row of rows) {
    let source = sources.get(row.source)
    if (!source) sources.set(row.source, (source = empty()))
    for (const { sum, clients } of row.client === null ? [all, source, nobody] : [all, source]) {
      sum.trades++
      sum[row.side === 'Buy' ? 'bought' : 'sold'] += row.value ?? 0
      clients.add(row.client ?? row.tradeId)
      sum.clients = clients.size
    }
  }
  const byName = [...sources].map(([name, { sum }]): [string, TradeSum] => [name, sum]).sort(([a], [b]) => a.localeCompare(b))
  return { all: all.sum, sources: byName, nobody: nobody.sum }
}

/** What stands in front, from bad to good. */
export function sourceState(s: OrderSource): { name: string; tone: Tone } {
  if (s.problem !== null) return { name: 'Cannot be read', tone: 'destructive' }
  if (s.file === null) return { name: 'No file yet', tone: 'neutral' }
  if (s.left_out + s.waiting > 0) return { name: 'Lines left out', tone: 'warning' }
  return { name: 'All read', tone: 'success' }
}

/** How many lines of all files are no trade: the list has only the first of very many. */
export const linesLeftOut = (sources: readonly OrderSource[]) => sources.reduce((n, s) => n + s.waiting + s.left_out, 0)
