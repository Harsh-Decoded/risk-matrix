// The book of all positions, put together from what the server sends: everything once, and then what changed.
import { fmtDate } from '@/lib/format'
import type { LiveAccount, LiveBook, LiveContract, LiveMargin, LiveMark, LivePeak, LivePosition, LiveState, LiveUnderlying } from '@/lib/server/types'
import type { AccountRow, ClientRow, Instrument, MarginFile, MarginRow, PeakRow, PositionRow, Underlying } from './rows'

/** How everything stands at one moment. */
export type Picture = {
  /** whether the server has sent anything yet */
  isKnown: boolean
  /** YYYY-MM-DD; empty while nobody has positions */
  day: string
  /** when the figures were true */
  at: number
  /** order systems whose trades cannot be read now */
  missingSources: readonly string[]
  positions: readonly PositionRow[]
  clients: readonly ClientRow[]
  underlyings: ReadonlyMap<number, Underlying>
  /** by code; empty for a user who sees only some clients */
  accounts: ReadonlyMap<string, AccountRow>
  /** empty while there are no margins */
  marginFiles: readonly MarginFile[]
}

export const EMPTY: Picture = { isKnown: false, day: '', at: 0, missingSources: [], positions: [], clients: [], underlyings: new Map(), accounts: new Map(), marginFiles: [] }

type Held = {
  state: LiveState
  positions: Map<number, LivePosition>
  /** null when something of the client changed since the last picture */
  row: ClientRow | null
  rows: Map<number, { from: LivePosition; row: PositionRow }>
  /** stands for the client while there are no positions */
  idle: PositionRow | null
}

const rupees = (paise: number) => paise / 100
const price = (parts: number | null) => (parts === null ? null : parts / 10_000)
/** segments whose quantities are lots already */
const IN_LOTS = new Set(['MCX', 'NSECD'])

const NO_STATE: LiveState = { name: '', broker_account: '', pending: false, complete: true, booked: 0, funds: null, margin: null, limits: [] }

export class Book {
  private head: Pick<Picture, 'day' | 'at' | 'missingSources'> | null = null
  private contracts = new Map<number, LiveContract>()
  private underlyings: ReadonlyMap<number, Underlying> = new Map()
  private marks = new Map<number, LiveMark>()
  private instruments = new Map<number, Instrument>()
  private accounts: ReadonlyMap<string, AccountRow> = new Map()
  private marginFiles: readonly MarginFile[] = []
  private clients = new Map<string, Held>()

  take(news: LiveBook): void {
    if (news.whole) this.clear()
    this.head = { day: news.day, at: news.at, missingSources: news.missing_sources }
    for (const c of news.contracts) this.contracts.set(c.id, c)
    if (news.underlyings.length > 0) this.underlyings = new Map([...this.underlyings, ...news.underlyings.map((u) => [u.id, underlyingOf(u)] as const)])
    for (const m of news.marks) this.marks.set(m.contract, m)
    this.renewInstruments(news)
    if (news.accounts) this.takeAccounts(news.accounts.all)
    if (news.margin_files) this.marginFiles = news.margin_files.all.map(({ segment, name, old }) => ({ segment, name: name || null, isOld: old }))
    for (const { code, positions, gone, state } of news.clients) {
      let held = this.clients.get(code)
      if (!held) this.clients.set(code, (held = { state: NO_STATE, positions: new Map(), row: null, rows: new Map(), idle: null }))
      if (state) held.state = state
      for (const id of gone) {
        held.positions.delete(id)
        held.rows.delete(id)
      }
      for (const p of positions) held.positions.set(p[0], p)
      held.row = null
    }
  }

  clear(): void {
    this.head = null
    for (const all of [this.contracts, this.marks, this.instruments, this.clients]) all.clear()
    this.underlyings = new Map()
    this.accounts = new Map()
    this.marginFiles = []
  }

  picture(): Picture {
    if (!this.head) return EMPTY
    const positions: PositionRow[] = []
    const clients: ClientRow[] = []
    for (const [code, held] of this.clients) {
      const client = (held.row ??= this.clientRow(code, held))
      clients.push(client)
      if (held.positions.size === 0) {
        if (held.idle?.client !== client) held.idle = idleRow(client)
        positions.push(held.idle)
        continue
      }
      for (const [id, p] of held.positions) {
        const instrument = this.instruments.get(id)
        // the server tells a contract before anybody's position in it
        if (!instrument) continue
        let known = held.rows.get(id)
        if (!known || known.from !== p || known.row.client !== client || known.row.instrument !== instrument) {
          known = { from: p, row: positionRow(client, instrument, p) }
          held.rows.set(id, known)
        }
        positions.push(known.row)
      }
    }
    const { underlyings, accounts, marginFiles } = this
    return { isKnown: true, ...this.head, positions, clients, underlyings, accounts, marginFiles }
  }

  private renewInstruments(news: LiveBook): void {
    const ids = new Set(news.contracts.map((c) => c.id))
    for (const m of news.marks) ids.add(m.contract)
    if (news.underlyings.length > 0) {
      const moved = new Set(news.underlyings.map((u) => u.id))
      for (const c of this.contracts.values()) if (moved.has(c.underlying)) ids.add(c.id)
    }
    for (const id of ids) {
      const contract = this.contracts.get(id)
      if (contract) this.instruments.set(id, instrumentOf(contract, this.underlyings.get(contract.underlying), this.marks.get(id)))
    }
  }

  private takeAccounts(all: readonly LiveAccount[]): void {
    this.accounts = new Map(
      all.map((a) => [
        a.code,
        {
          code: a.code,
          margin: rupees(a.margin),
          isComplete: a.complete,
          savedByNetting: rupees(a.saved_by_netting),
          savedByCrossMargin: rupees(a.saved_by_cross_margin),
        },
      ]),
    )
    for (const held of this.clients.values()) if (held.state.broker_account) held.row = null
  }

  private clientRow(code: string, { state, positions }: Held): ClientRow {
    let [day, trades, month, inDoubt] = [0, 0, state.booked, 0]
    for (const [, , , , , isInDoubt, money] of positions.values()) {
      if (isInDoubt) inDoubt += 1
      if (!money) continue
      day += money[0]
      trades += money[1]
      month += money[2]
    }
    const margin = state.margin && marginRow(state.margin)
    const funds = state.funds && rupees(state.funds.ledger + state.funds.ad_hoc)
    return {
      code,
      name: state.name,
      brokerAccount: state.broker_account || null,
      account: this.accounts.get(state.broker_account) ?? null,
      isPending: state.pending,
      isComplete: state.complete,
      dayMtm: rupees(day),
      tradesMtm: rupees(trades),
      monthMtm: rupees(month),
      booked: rupees(state.booked),
      positions: positions.size,
      inDoubt,
      ledger: state.funds && rupees(state.funds.ledger),
      adHoc: state.funds && rupees(state.funds.ad_hoc),
      funds,
      margin,
      available: funds !== null && margin ? funds - margin.total : null,
      used: funds !== null && funds > 0 && margin ? (margin.total / funds) * 100 : null,
      limits: state.limits,
    }
  }
}

const peakRow = (peak: LivePeak | null): PeakRow | null => peak && { margin: rupees(peak.margin), at: peak.at, isComplete: peak.complete }

function marginRow(m: LiveMargin): MarginRow {
  const parts = m.total
  const underlyings = new Map<number, { margin: number; saved: number | null }>()
  for (const u of m.underlyings) {
    const before = underlyings.get(u.underlying)
    const saved = u.saved === null || before?.saved === null ? null : (before?.saved ?? 0) + rupees(u.saved)
    underlyings.set(u.underlying, { margin: (before?.margin ?? 0) + rupees(u.margin), saved })
  }
  return {
    isComplete: m.complete,
    missing: m.missing,
    total: rupees(parts?.total ?? 0),
    span: rupees(parts?.span ?? 0),
    exposure: rupees(parts?.exposure ?? 0),
    additional: rupees(parts?.additional ?? 0),
    tender: rupees(parts?.tender ?? 0),
    cash: rupees(parts?.cash ?? 0),
    delivery: rupees(parts?.delivery ?? 0),
    tomorrow: rupees(m.tomorrow),
    peak: peakRow(m.peak),
    segments: new Map(m.segments.map((s) => [s.segment, { margin: rupees(s.parts?.total ?? 0), peak: peakRow(s.peak) }])),
    underlyings,
    alone: new Map(m.alone.map((a) => [a.contract, a.margin === null ? null : rupees(a.margin)])),
  }
}

/** Such as "NIFTY 29-Dec-2026 24000 CE", "GOLD 05-Feb-2027 future" or "RELIANCE EQ". */
function nameOf(c: LiveContract, symbol: string): string {
  if (c.kind === 'share') return [symbol, c.series].filter(Boolean).join(' ')
  const what = c.kind === 'option' ? `${price(c.strike)} ${c.side}` : 'future'
  return `${symbol} ${fmtDate(c.expiry)} ${what}`
}

const underlyingOf = (u: LiveUnderlying): Underlying => ({ id: u.id, symbol: u.symbol, price: price(u.price) })

function instrumentOf(c: LiveContract, u: Underlying | undefined, mark: LiveMark | undefined): Instrument {
  const symbol = u?.symbol ?? ''
  return {
    id: c.id,
    segment: c.segment,
    underlying: u ?? { id: c.underlying, symbol, price: null },
    kind: c.kind,
    name: nameOf(c, symbol),
    series: c.series || null,
    expiry: c.expiry || null,
    strike: c.kind === 'option' ? price(c.strike) : null,
    side: c.side || null,
    lotSize: c.lot_size,
    previous: price(c.previous),
    price: price(mark?.price ?? null),
    priceFrom: mark?.price_from ?? '',
    volatility: mark?.volatility ?? null,
  }
}

function lotsOf(net: number, { kind, segment, lotSize }: Instrument): number | null {
  if (IN_LOTS.has(segment)) return net
  return kind === 'share' || lotSize <= 0 ? null : net / lotSize
}

function positionRow(client: ClientRow, instrument: Instrument, [id, carried, bought, sold, average, isInDoubt, money, greeks]: LivePosition): PositionRow {
  const net = carried + bought - sold
  const of = (at: number) => (money ? rupees(money[at] as number) : null)
  return {
    key: `${client.code}|${id}`,
    client,
    instrument,
    carried,
    bought,
    sold,
    net,
    lots: lotsOf(net, instrument),
    average: price(average),
    isInDoubt,
    dayMtm: of(0),
    tradesMtm: of(1),
    monthMtm: of(2),
    buyValue: of(3),
    sellValue: of(4),
    cost: of(5),
    value: of(6),
    exposure: of(7),
    delta: greeks?.[0] ?? null,
    gamma: greeks?.[1] ?? null,
    theta: greeks?.[2] ?? null,
    vega: greeks?.[3] ?? null,
  }
}

const NOTHING = {
  instrument: null,
  carried: 0,
  bought: 0,
  sold: 0,
  net: 0,
  lots: null,
  average: null,
  isInDoubt: false,
  dayMtm: null,
  tradesMtm: null,
  monthMtm: null,
  buyValue: null,
  sellValue: null,
  cost: null,
  value: null,
  exposure: null,
  delta: null,
  gamma: null,
  theta: null,
  vega: null,
}

const idleRow = (client: ClientRow): PositionRow => ({ ...NOTHING, key: `${client.code}|`, client })
