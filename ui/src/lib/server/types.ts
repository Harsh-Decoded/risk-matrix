// What the server answers and what it is sent. `samples.gen.ts` holds one sample of every answer, made by the server's own
// tests, so the type check fails when the two differ.

/** Any value that arrives without a form of its own: preferences, bodies of layouts, the two sides of a change. */
export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue }

/** How a request is refused. */
export type ProblemBody = {
  /** for this program; it never changes */
  code: string
  /** for the person */
  message: string
  /** the field that was filled in wrongly, if it was one */
  field: string | null
  /** finds the lines of the server's logs that belong to the request */
  trace: string
}

// ───────────────────────────── who is signed in ─────────────────────────────
export type Right =
  | 'positions.read.own'
  | 'positions.read.all'
  | 'limits.write'
  | 'alerts.acknowledge'
  | 'clients.manage'
  | 'days.load'
  | 'health.read'
  | 'audit.read'
  | 'users.manage'
  | 'layouts.publish'

export type SignedInUser = {
  id: number
  username: string
  display_name: string
  role: string
  role_name: string
  rights: Right[]
}

// ───────────────────────────── users ─────────────────────────────
export type UserLine = {
  id: number
  username: string
  display_name: string
  role: string
  role_name: string
  is_disabled: boolean
  locked_until: string | null
  signed_in_at: string | null
  created_at: string
  /** how many clients the user was given */
  clients: number
  /** how many sessions are open now */
  sessions: number
  version: number
}
export type Users = { users: UserLine[] }

export type RoleLine = {
  code: string
  name: string
  description: string
  /** what the role may do, in words */
  rights: string[]
  sees_all_clients: boolean
}
export type RoleLines = RoleLine[]

export type Added = { id: number }
export type Changed = { version: number }

/** One client of a user; a code that no client has (any more) comes without a name. */
export type ClientOfUser = { code: string; name: string | null }
export type ClientsOfUser = { clients: ClientOfUser[] }

/** Every client of the client list, or every broker account. */
export type ClientName = { code: string; name: string }
export type ClientNames = { clients: ClientName[] }

export type BrokerAccountNames = { accounts: ClientName[] }

// ───────────────────────────── the client list ─────────────────────────────
/** `pending`: known only from a trade or a position, so nobody has said yet who it is. */
export type ClientStatus = 'open' | 'pending' | 'closed'

/** One line of the client list. It goes back to the server as it came, apart from what the person changed. */
export type ClientFields = {
  code: string
  name: string
  status: ClientStatus
  /** only the end of it, or a new one on its way to the server */
  pan: string | null
  /** in place of a PAN of its own */
  broker_account: string | null
  /** with a space between them: `T1` everywhere, `MCX:T1` in one segment */
  trade_ids: string
}
export type AccountFields = { code: string; name: string; pan: string; cross_margin: boolean }
export type ClientList = { clients: ClientFields[]; accounts: AccountFields[] }

/** What a list would change, or has changed. */
export type ListResult = {
  /** codes */
  new: string[]
  changed: string[]
  unchanged: number
  /** they are not in the file and stay as they are */
  not_listed: number
  /** the lines that are left out, by reason */
  refused: { reason: string; lines: number; first_line: number }[]
  /** why the list cannot be loaded at all */
  problems: string[]
}

/** A trade ID that no client has. */
export type UnknownTrader = {
  id: string
  /** where it traded or has an opening position */
  segments: string[]
  trades: number
  last_trade_at: string | null
  /** the order systems that it came from */
  sources: string[]
  /** opening positions */
  positions: number
}
export type UnknownTraders = { unknown: UnknownTrader[] }

/** One change of a user, as the server takes it. */
export type UserChange =
  | { display_name: string }
  | { role: string }
  | { password: string }
  | { clients: string[] }
  | 'disable'
  | 'enable'
  | 'unlock'
  | 'sign_out'

// ───────────────────────────── results and prices ─────────────────────────────
/** The trading days of the present month before the present day, in order. */
export type MonthResults = { days: DayResult[] }
export type DayResult = {
  day: string
  /** in rupees, of all clients that the user sees; nothing when no segment is closed */
  mtm: string | null
  /** codes of the segments that traded and are not closed */
  missing: string[]
  /** otherwise a price, a trade or an opening position is missing */
  is_complete: boolean
}

/** What a client gained on a day in one segment, in rupees. */
export type ClientResult = {
  day: string
  client: string
  segment: string
  mtm: string
  /** of the day's own trades alone */
  trades_mtm: string
  /** since the start of the month */
  month_mtm: string
  /** otherwise a price, a trade or an opening position is missing */
  is_complete: boolean
}
/** `first` and `last` are nothing while no day is closed. The results are by day, client and segment. */
export type DayHistory = { first: string | null; last: string | null; days: DayResult[]; results: ClientResult[] }
/** `since` is the first day that was ever closed, when the sums would reach further back: they have nothing from before it. The lines are by day and client. */
export type ClientHistory = { first: string | null; last: string | null; since: string | null; days: DayResult[]; lines: HistoryLine[] }
/** A day of a client over all segments, in rupees. */
export type HistoryLine = {
  day: string
  client: string
  /** nothing when the day was not closed */
  results: HistoryResults | null
  /** the highest margin of the day; when it is not complete, something was missing and it was higher */
  peak: { margin: string; is_complete: boolean } | null
  /** nothing when nobody has entered them */
  funds: string | null
  /** they are those of an earlier day, because the day has no list of its own */
  funds_are_old: boolean
  /** what the funds did not cover at a moment at which the clearing corporations look; nothing when it is not known, and when nobody looked */
  not_covered: string | null
  /** no segment in which the client held something traded, so the day is in none of the counts */
  nobody_looked: boolean
  /** trading days short of funds, up to this one */
  short_in_a_row: number
  short_in_month: number
  /** days of the month of which nobody knows, in neither count */
  unknown_in_month: number
}
export type HistoryResults = {
  mtm: string
  /** of the day's own trades alone */
  trades_mtm: string
  /** since the first of the month */
  month_mtm: string
  /** since the 1st of April */
  year_mtm: string
  /** otherwise a segment is not closed, or a price, a trade or an opening position is missing */
  is_complete: boolean
  month_is_complete: boolean
  year_is_complete: boolean
}
/** One contract of a client at the end of a day: the price in the currency of the contract, amounts in rupees. */
export type HeldPosition = {
  client: string
  segment: string
  contract_id: number
  contract: string | null
  underlying: string | null
  /** from the day before */
  carried: number
  bought: number
  sold: number
  /** below zero when sold */
  quantity: number
  price: string | null
  mtm: string | null
  trades_mtm: string | null
  month_mtm: string | null
}
/** `result` is nothing when no segment traded on the day. */
export type HeldAtClose = { day: string | null; result: DayResult | null; positions: HeldPosition[] }

export type ActionLine = {
  ex_date: string
  symbol: string
  underlying_id: number
  /** the text of the exchange */
  purpose: string
  /** what was understood of it, in words */
  taken_as: string
  changes_share: boolean
  /** only a person can say what it does */
  is_unclear: boolean
}
/** A future or an option that became another over the night before `day`, or got another lot. */
export type ContractChange = {
  day: string
  segment: string | null
  contract_id: number
  contract: string | null
  became_id: number
  became: string | null
  lot_before: number
  lot_after: number
  /** taken off the strike of an option, or off the price of a future */
  lowered: string | null
}
/** `reach` is the last ex-date that any list names. */
export type CompanyActions = { first: string; last: string; reach: string | null; actions: ActionLine[]; changes: ContractChange[] }

/** Without the contracts that the present day does not have. */
export type Quotes = { quotes: QuoteLine[] }
export type QuoteLine = {
  contract: number
  last: string | null
  /** otherwise the last price is of an earlier day */
  traded_today: boolean
  traded_at: string | null
  /** what the trading day before ended at */
  previous: string | null
  /** today's, once the exchange has announced it */
  official_close: string | null
  underlying: string | null
  /** of one unit, and only of options */
  greeks: UnitGreeks | null
  /** why an option has none */
  no_greeks: string | null
}
export type UnitGreeks = {
  /** 0.12 is 12% a year */
  volatility: number
  volatility_from: string
  /** otherwise measured against its price at yesterday's close */
  underlying_traded_today: boolean
  delta: number
  gamma: number
  theta: number
  vega: number
  theoretical: string
}

// ───────────────────────────── contracts and holidays ─────────────────────────────
export type ContractDay = {
  /** every day that can be asked for, the newest first */
  days: string[]
  /** the one that was asked for, or else the present one; nothing when no day is loaded */
  day: string | null
  /** only those that are loaded for the day */
  segments: { segment: string; contracts: number }[]
}
export type ContractLine = {
  id: number
  segment: string
  contract: string
  kind: string
  symbol: string
  series: string | null
  underlying: string
  isin: string | null
  name: string | null
  /** the exchange's number of the contract */
  token: number
  expiry: string | null
  strike: string | null
  side: string | null
  lot_size: number
  /** what quantity 1 gains when the price rises by 1 */
  multiplier: string
  tick_size: string | null
  /** of the trading day before, as are the two below */
  close: string | null
  settlement: string | null
  open_interest: number | null
}
/** `found` counts all of them, and the list has only the first ones. */
export type Contracts = { found: number; contracts: ContractLine[] }

// ───────────────────────────── margins ─────────────────────────────
/** Lines for a person to read. */
export type MarginSteps = { text: string }

/** What a client's futures and options on one share come to at an expiry that is near. Numbers are decimals as text. */
export type DeliveryLine = {
  client: string
  name: string | null
  segment: string
  underlying: string
  expiry: string
  trading_days_left: number
  /** those that the client gets, below zero when the client has to deliver them; nothing while the share has no price */
  shares: string | null
  /** those that need a margin */
  charged: string | null
  price: string | null
  /** the cash margin of the share, in % */
  rate: string | null
  /** the part of it that is due by now, in % */
  step: string
  /** in rupees; nothing without the price or the rate */
  margin: string | null
}
export type Deliveries = { deliveries: DeliveryLine[] }

/** The margin of one lot, in rupees as text. */
export type LotParts = {
  /** why there is no margin; then the rest is empty */
  missing: string | null
  total: string | null
  span: string | null
  exposure: string | null
  additional: string | null
  cash: string | null
}
/** `value` is what one lot stands for, in rupees. */
export type LotLine = ContractLine & { value: string | null; bought: LotParts; sold: LotParts }
/** Of the present day, the only one that has margins. `found` counts all of them. */
export type LotMargins = { day: string | null; found: number; contracts: LotLine[] }

/** A moment at which the margins of a day were kept. */
export type KeptMoment = {
  at: string
  /** the end of trading, and not a moment at random */
  is_close: boolean
  /** the margins were not calculated then */
  is_missed: boolean
}
/** Amounts are in rupees. A margin is empty when nothing of it could be calculated. */
export type KeptLine = {
  who: string
  is_account: boolean
  name: string | null
  peak: {
    margin: string | null
    at: string
    is_complete: boolean
    /** the margin file that it was calculated with */
    file: string | null
  } | null
  /** nothing when nobody has entered any funds */
  funds: string | null
  /** how much of the peak the funds did not cover; only of all segments together */
  shortfall: string | null
  /** one for each of the moments; nothing where the client had no margin */
  samples: ({ margin: string | null; is_complete: boolean } | null)[]
}
export type KeptMargins = {
  /** every day that can be asked for, the newest first */
  days: string[]
  day: string | null
  moments: KeptMoment[]
  clients: KeptLine[]
}

/** `morning` and `evening`: only this session of the day is left out. */
export type Closure = 'full' | 'morning' | 'evening'
export type Holiday = { date: string; segment: string; occasion: string; closure: Closure }
/** A year in which a segment has no holiday has no list yet. */
export type Calendar = { holidays: Holiday[] }

// ───────────────────────────── loading a day ─────────────────────────────
/** `ready_with_gaps`: it can be calculated, and something is missing. */
export type SegmentState = 'closed' | 'not_ready' | 'ready_with_gaps' | 'ready'
/** `unchanged`: it was loaded before. `refused`: what was loaded before it stays. `waiting`: something else comes first. */
export type FileOutcome = 'loaded' | 'unchanged' | 'refused' | 'missing' | 'waiting'
export type DayFile = {
  /** in words */
  what: string
  file_name: string | null
  outcome: FileOutcome
  /** of a file that was loaded: all its lines, and those that count */
  lines: number | null
  loaded: number | null
  notes: string[]
}
export type DayStanding = {
  /** when the last load changed something */
  since: string
  missing: string[]
  warnings: string[]
  /** files in the folder that nothing was done with */
  unused: string[]
  segments: { segment: string; state: SegmentState; notes: string[] }[]
  files: DayFile[]
}
/** `load_doubtful`: files that look wrong are taken as well. `open_from_own`: the day opens with our own count. */
export type DayWish = 'load' | 'load_doubtful' | 'open_from_own'
export type LoadRequest = { asked_at: string; wish: DayWish; started_at: string | null; ended_at: string | null; answer: string | null }
export type DayLoad = {
  /** the newest first */
  days: string[]
  day: string
  can_load: boolean
  /** nothing until something was loaded */
  standing: DayStanding | null
  request: LoadRequest | null
}
export type SegmentDay = { segment: string; day: string }
/** `cost`: the quantity is the same. */
export type OpeningDifferenceKind = 'only_ours' | 'only_brokers' | 'quantity' | 'cost'
/** One position that is not the same in the broker's file and in our own count. Costs are in the currency of the contract. */
export type OpeningDifference = {
  client: string
  contract_id: number
  contract: string | null
  segment: string | null
  kind: OpeningDifferenceKind
  ours: number
  brokers: number
  our_cost: string
  brokers_cost: string
}
export type OpeningCheck = {
  day: string
  /** nothing while the day is not opened */
  opened_by: 'broker' | 'own' | null
  can_open_from_own: boolean
  /** the trading day before, of the segments that are closed and of the others, which are not compared */
  closed: SegmentDay[]
  not_closed: SegmentDay[]
  /** lines of the broker's file without a client or a contract, which are not compared */
  left_out: number
  /** nothing when one side is not there */
  compared: number | null
  differences: OpeningDifference[]
}
/** `nothing`: it was not in the money. */
export type EndingKind = 'money' | 'nothing' | 'delivery' | 'unknown'
/** A position whose contract ended. */
export type EndingLine = {
  client: string
  segment: string
  contract_id: number
  contract: string | null
  quantity: number
  becomes: EndingKind
  delivered: string | null
  /** below zero when the client gives it */
  delivered_quantity: number | null
  /** the final price, or that of the delivery */
  price: string | null
  why: string | null
}
/** `not_closed`: segments that traded on the day, of which nobody knows yet what ended. */
export type Endings = { days: string[]; day: string | null; not_closed: string[]; lines: EndingLine[] }
/** `look`: done, and something is missing or was refused. */
export type RunResult = 'fine' | 'look' | 'failed'
export type RunLine = { job: string; day: string | null; started_at: string; ended_at: string; result: RunResult; summary: string }
export type Runs = { runs: RunLine[] }

// ───────────────────────────── limits, funds and alerts ─────────────────────────────
/** What stands in the fields of a line that the desk enters, by name. Nothing empty is in it. */
export type DeskLine = Partial<Record<string, string>>
/** Limits, limits on index options, rules, scenarios, or special sessions. */
export type DeskLines = { lines: DeskLine[] }

/** What positions would gain if each scenario came true now. */
export type ScenarioGains = {
  /** YYYY-MM-DD */
  day: string
  scenarios: DeskLine[]
  /** in rupees for quantity 1, in the order of the scenarios; nothing when a price, a volatility or a rate is missing */
  contracts: { contract: number; gains: number[] | null }[]
}

/** Amounts are in rupees. */
export type ClientFunds = {
  code: string
  name: string
  /** nothing when nobody has entered any funds */
  ledger: string | null
  ad_hoc: string | null
  /** the ad hoc amount that somebody set on the page, in place of the one in the list */
  by_hand: string | null
}
export type ClientFundsList = {
  /** the day that the amounts are for; nothing when no day is loaded */
  day: string | null
  /** the day of the list that is in use */
  list_of: string | null
  clients: ClientFunds[]
}

export type Severity = 'breach' | 'warning'
/** How many alerts of the present day nobody has seen as bad as they are. */
export type WaitingAlerts = { breaches: number; warnings: number }
export type DayAlert = {
  number: number
  /** the code of a client, or of a broker account whose clients count as one */
  who: string
  is_account: boolean
  name: string | null
  /** what was checked, as a heading */
  kind: string
  severity: Severity
  segment: string | null
  underlying: string | null
  contract: string | null
  message: string
  raised_at: string
  /** when a warning became a breach */
  breached_at: string | null
  ended_at: string | null
  acknowledged_at: string | null
  acknowledged_by: string | null
  comment: string | null
  /** nobody has seen it as bad as it is */
  is_unseen: boolean
}
export type DayAlerts = { day: string | null; alerts: DayAlert[] }
export type Acknowledged = {
  acknowledged: number
  /** somebody else was faster */
  already: number
}

// ───────────────────────────── ban period and index options ─────────────────────────────
/** Whose a figure is. */
export type Holder = {
  /** the code of a client, or of a broker account whose clients count as one */
  who: string
  is_account: boolean
  name: string | null
}
/** What somebody has in a banned stock, counted in futures, below zero when sold. */
export type BanHolder = Holder & {
  allowed: number
  now: number
  /** zero is no violation */
  over: number
  /** from bought to sold or back, so all of it is too much */
  changed_side: boolean
  /** of what is too much, in rupees; empty while nobody knows a price */
  value: string | null
  /** what the clearing corporation is likely to charge */
  penalty: string | null
  /** contracts that count with our own delta */
  estimated: number
  /** contracts that are left out, because nobody has a delta for them */
  unknown: number
}
/** `is_own`: the desk has banned it, otherwise the exchange */
export type BannedStock = { symbol: string; is_own: boolean; holders: BanHolder[] }
/** `share` in % of the market-wide limit */
export type NearBan = { symbol: string; share: number }
export type Bans = {
  /** nobody has looked at the lists of the day before */
  is_known: boolean
  stocks: BannedStock[]
  near: NearBan[]
  /** those that the desk has banned, as they were entered */
  own: string[]
}

/** How much of a limit somebody uses, in rupees, now and without the options that end today. */
export type IndexUse = {
  value: string
  limit: string
  value_at_the_end: string
  limit_at_the_end: string
  severity: Severity | null
}
/** What somebody has in the options of one index. */
export type IndexPosition = Holder & {
  index: string
  /** empty until the index has a value today, and then nothing is known of the limits either */
  price: string | null
  /** in futures: calls bought and puts sold */
  long: number
  /** in futures: calls sold and puts bought, not below zero */
  short: number
  /** our own deltas count */
  is_estimate: boolean
  net_use: IndexUse | null
  long_use: IndexUse | null
  short_use: IndexUse | null
}
export type IndexOptions = { is_known: boolean; positions: IndexPosition[] }

/** Something that has futures or options now. */
export type Underlying = { symbol: string; kind: 'index' | 'share' | 'commodity' | 'currency'; segments: string[] }
export type Underlyings = { underlyings: Underlying[] }

// ───────────────────────────── trades and order systems ─────────────────────────────
export type TradedContract = {
  id: number
  segment: string
  underlying: string
  contract: string
  kind: string
  expiry: string | null
  /** what quantity 1 is worth in rupees at a price of 1; empty when the price is in another currency */
  rupees_per_point: string | null
}
export type DayTrade = {
  id: number
  at: string | null
  /** the order system that reported it */
  source: string
  /** empty when the client list has nobody with this trade ID */
  client: string | null
  trade_id: string
  contract: number
  side: string
  quantity: number
  price: string
  /** the exchange's number of the trade */
  number: string | null
}
export type DayTrades = {
  day: string | null
  /** sent back with the next question */
  list: string
  /** what came before is not true any more */
  is_start: boolean
  last: number
  has_more: boolean
  contracts: TradedContract[]
  trades: DayTrade[]
  /** trades that no longer count */
  gone: number[]
}

/** The file of an order system and how far it is read. */
export type OrderSource = {
  name: string
  segment: string | null
  /** why trades of the day are missing */
  problem: string | null
  file: string | null
  lines: number
  read_at: string | null
  trades: number
  /** they count from another line already */
  repeats: number
  without_time: number
  last_trade_at: string | null
  /** lines whose contract is not known yet */
  waiting: number
  left_out: number
}
export type LineLeftOut = { source: string; file: string; line: number; reason: string; is_waiting: boolean; text: string }
/** One trade that two lines report in different ways. */
export type DifferentTrade = {
  contract: string | null
  number: string
  source: string
  trade_id: string
  quantity: number
  price: string
  other_source: string
  other_line: number
  other_trade_id: string
  other_quantity: number
  other_price: string
}
export type OpeningLeftOut = { line: number; client: string; contract: string; reason: string }
export type OrderSystems = {
  day: string | null
  sources: OrderSource[]
  left_out: LineLeftOut[]
  different: DifferentTrade[]
  opening: OpeningLeftOut[]
}

// ───────────────────────────── the audit log ─────────────────────────────
export type AuditEntry = {
  id: number
  at: string
  /** nobody was signed in: an attempt to sign in, or a change by the system */
  user: string | null
  address: string | null
  action: string
  action_name: string
  subject: string
  before: JsonValue
  after: JsonValue
  trace: string | null
}
export type AuditEntries = { entries: AuditEntry[]; has_more: boolean }
export type AuditChoices = { users: string[]; actions: { code: string; name: string }[] }

// ───────────────────────────── what people save for themselves ─────────────────────────────
export type Preferences = { preferences: Record<string, JsonValue> }

export type Layout<B = unknown> = {
  id: number
  table: string
  name: string
  /** the name of the user it belongs to */
  owner: string
  is_own: boolean
  is_shared: boolean
  is_for_everyone: boolean
  body: B
  updated_at: string
  updated_by: string
}
export type Layouts<B = unknown> = {
  layouts: Layout<B>[]
  /** the layout the table starts with: the one the user chose, else the one for everybody */
  first: number | null
}

// ───────────────────────────── the state of the system ─────────────────────────────
export type CheckState = 'ok' | 'waiting' | 'warning' | 'failed'
export type Check = { name: string; state: CheckState; detail: string }
export type Program = {
  name: string
  state: CheckState
  problem: string | null
  version: string | null
  started_at: string | null
  checks: Check[]
}
export type Health = { at: string; programs: Program[] }

// ───────────────────────────── live figures ─────────────────────────────
// Money is in paise and prices are in ten-thousandths of the contract's currency, so that nothing is rounded on the way.
// Quantities are shares on NSE and BSE, lots on MCX and contracts in currency.
export type LiveContract = {
  id: number
  segment: string
  underlying: number
  kind: 'option' | 'future' | 'share'
  series: string
  /** YYYY-MM-DD; empty for a share */
  expiry: string
  strike: number
  /** CE, PE or nothing */
  side: string
  lot_size: number
  /** what quantity 1 gains when the price rises by 1 */
  multiplier: number
  /** where the MTM of the day starts from */
  previous: number | null
}
export type LiveUnderlying = { id: number; symbol: string; price: number | null }
export type LiveMark = {
  contract: number
  price: number | null
  /** where the price comes from, in words */
  price_from: string
  /** in % a year */
  volatility: number | null
  volatility_from: string
}
export type LiveMoney = [
  day_mtm: number,
  trades_mtm: number,
  month_mtm: number,
  bought: number,
  sold: number,
  cost: number,
  value: number,
  exposure: number,
]
/** of the whole quantity */
export type LiveGreeks = [delta: number, gamma: number, theta: number, vega: number]
/** a list without names, because there are very many */
export type LivePosition = [
  contract: number,
  carried: number,
  bought: number,
  sold: number,
  average: number | null,
  /** a price or the rate of the currency is missing */
  in_doubt: boolean,
  money: LiveMoney | null,
  greeks: LiveGreeks | null,
]
export type LiveParts = {
  total: number
  span: number
  exposure: number
  additional: number
  tender: number
  cash: number
  /** in no total */
  delivery: number
}
export type LivePeak = { margin: number; at: number; complete: boolean }
export type LiveMargin = {
  complete: boolean
  /** why it is not, in words */
  missing: string[]
  total: LiveParts | null
  /** on the next trading day, when today's expiries are gone */
  tomorrow: number
  peak: LivePeak | null
  segments: { segment: string; parts: LiveParts | null; peak: LivePeak | null }[]
  /** `saved`: how much more the positions would need one by one; nothing when that is not known */
  underlyings: { segment: string; underlying: number; margin: number; saved: number | null }[]
  /** what each position would need if it were the only one; nothing when something is missing for it */
  alone: { contract: number; margin: number | null }[]
}
/** How much of one limit a client uses. */
export type LiveUsage = {
  limited: string
  /** the part of the client that uses most of the limit, in words */
  about: string
  figure: number | null
  limit: number
  /** in % */
  share: number | null
  /** warning, breach or nothing */
  severity: string
}
export type LiveState = {
  name: string
  broker_account: string
  /** no client in the list has this code */
  pending: boolean
  /** otherwise some of its positions are known to be missing */
  complete: boolean
  /** gained this month in contracts that have expired */
  booked: number
  funds: { ledger: number; ad_hoc: number } | null
  margin: LiveMargin | null
  limits: LiveUsage[]
}
export type LiveClient = {
  code: string
  /** only those that changed */
  positions: LivePosition[]
  /** contracts that the client has no position in any more */
  gone: number[]
  /** nothing when it is the same as before */
  state: LiveState | null
}
export type LiveAccount = {
  code: string
  /** of the netted positions, less what cross margin saves */
  margin: number
  complete: boolean
  saved_by_netting: number
  saved_by_cross_margin: number
}
export type LiveBook = {
  type: 'book'
  /** this is everything there is; otherwise it is what changed */
  whole: boolean
  /** YYYY-MM-DD; empty while nobody has positions */
  day: string
  at: number
  /** order systems whose trades cannot be read now */
  missing_sources: string[]
  contracts: LiveContract[]
  underlyings: LiveUnderlying[]
  marks: LiveMark[]
  clients: LiveClient[]
  /** nothing when they are the same as before, or not for this user */
  accounts: { all: LiveAccount[] } | null
  /** nothing when they are the same as before */
  margin_files: { all: LiveMarginFile[] } | null
}
/** The SPAN file of a segment that needs one. */
export type LiveMarginFile = {
  segment: string
  /** empty while there is none */
  name: string
  /** of the trading day before */
  old: boolean
}
export type Alert = {
  number: number
  /** a client, or a broker account whose clients count as one */
  who: string
  severity: 'warning' | 'breach'
  reason: string
  /** the part of the client's positions, in words */
  about: string
  message: string
  raised_at: number
  breached_at: number | null
}
export type LiveMessage =
  | LiveBook
  | { type: 'alerts'; open: Alert[] }
  /** the figures stand still for this reason; nothing when they move again */
  | { type: 'problem'; message: string | null }
  | { type: 'alive' }
  | { type: 'signed_out' }
export type LiveMessages = LiveMessage[]
