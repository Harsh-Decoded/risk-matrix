// Made by the tests of crates/web: UPDATE_CONTRACT=1 cargo test -p web contract. Do not change it by hand.
// Names that the server and the screens both use.

/** The parts of the exchanges. */
export const SEGMENTS = [
  {
    "code": "NSECM",
    "name": "NSE cash"
  },
  {
    "code": "NSEFO",
    "name": "NSE F&O"
  },
  {
    "code": "NSECD",
    "name": "NSE currency"
  },
  {
    "code": "BSECM",
    "name": "BSE cash"
  },
  {
    "code": "BSEFO",
    "name": "BSE F&O"
  },
  {
    "code": "MCX",
    "name": "MCX"
  }
] as const

/** The figures that can have a limit. */
export const LIMITS = [
  {
    "code": "margin_used",
    "field": "margin_used_percent",
    "isForSegments": false,
    "name": "Margin used",
    "unit": "percent"
  },
  {
    "code": "loss",
    "field": "loss_percent",
    "isForSegments": true,
    "name": "Loss of the day",
    "unit": "percent"
  },
  {
    "code": "gross_exposure",
    "field": "gross_exposure",
    "isForSegments": true,
    "name": "Gross exposure",
    "unit": "rupees"
  },
  {
    "code": "net_exposure",
    "field": "net_exposure",
    "isForSegments": true,
    "name": "Net exposure",
    "unit": "rupees"
  },
  {
    "code": "position",
    "field": "position",
    "isForSegments": true,
    "name": "Position in one contract",
    "unit": "quantity"
  },
  {
    "code": "open_interest",
    "field": "open_interest",
    "isForSegments": false,
    "name": "Open interest in one underlying",
    "unit": "quantity"
  },
  {
    "code": "delta_open_interest",
    "field": "delta_open_interest",
    "isForSegments": false,
    "name": "Delta open interest in one underlying",
    "unit": "quantity"
  }
] as const

/** The limits on index options, with what the exchanges allow in crore. */
export const INDEX_LIMITS = [
  {
    "field": "net_crore",
    "most": "5000",
    "name": "Net"
  },
  {
    "field": "gross_crore",
    "most": "10000",
    "name": "Long and short side"
  },
  {
    "field": "end_of_day_net_crore",
    "most": "1500",
    "name": "Net at the end of the day"
  },
  {
    "field": "end_of_day_gross_crore",
    "most": "10000",
    "name": "Long and short side at the end of the day"
  }
] as const

/** The figures that a rule of the desk can look at. */
export const FIGURES = [
  {
    "code": "mtm",
    "isOfUnderlyings": false,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM",
    "unit": "rupees"
  },
  {
    "code": "trades_mtm",
    "isOfUnderlyings": false,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades",
    "unit": "rupees"
  },
  {
    "code": "gross_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure",
    "unit": "rupees"
  },
  {
    "code": "net_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure",
    "unit": "rupees"
  },
  {
    "code": "cost",
    "isOfUnderlyings": false,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost",
    "unit": "rupees"
  },
  {
    "code": "bought",
    "isOfUnderlyings": false,
    "meaning": "What was paid in today's trades.",
    "name": "bought today",
    "unit": "rupees"
  },
  {
    "code": "sold",
    "isOfUnderlyings": false,
    "meaning": "What came in with today's trades.",
    "name": "sold today",
    "unit": "rupees"
  },
  {
    "code": "turnover",
    "isOfUnderlyings": false,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover",
    "unit": "rupees"
  },
  {
    "code": "mtm_percent",
    "isOfUnderlyings": false,
    "meaning": "Today's MTM in % of the client's funds.",
    "name": "MTM of the funds",
    "unit": "percent"
  },
  {
    "code": "loss_percent",
    "isOfUnderlyings": false,
    "meaning": "Today's loss in % of the client's funds, zero with a gain.",
    "name": "loss of the funds",
    "unit": "percent"
  },
  {
    "code": "margin",
    "isOfUnderlyings": false,
    "meaning": "The margin needed now.",
    "name": "margin",
    "unit": "rupees"
  },
  {
    "code": "margin_percent",
    "isOfUnderlyings": false,
    "meaning": "The margin needed now in % of the client's funds.",
    "name": "margin of the funds",
    "unit": "percent"
  },
  {
    "code": "margin_available",
    "isOfUnderlyings": false,
    "meaning": "The client's funds less the margin needed now, below zero when they do not suffice.",
    "name": "funds left after the margin",
    "unit": "rupees"
  },
  {
    "code": "peak_margin",
    "isOfUnderlyings": false,
    "meaning": "The highest margin of the day.",
    "name": "peak margin",
    "unit": "rupees"
  },
  {
    "code": "peak_shortfall",
    "isOfUnderlyings": false,
    "meaning": "By how much the highest margin of the day was more than the client's funds.",
    "name": "peak margin beyond the funds",
    "unit": "rupees"
  },
  {
    "code": "options_mtm",
    "isOfUnderlyings": false,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM of all options",
    "unit": "rupees"
  },
  {
    "code": "options_trades_mtm",
    "isOfUnderlyings": false,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades of all options",
    "unit": "rupees"
  },
  {
    "code": "options_gross_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure of all options",
    "unit": "rupees"
  },
  {
    "code": "options_net_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure of all options",
    "unit": "rupees"
  },
  {
    "code": "options_cost",
    "isOfUnderlyings": false,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost of all options",
    "unit": "rupees"
  },
  {
    "code": "options_bought",
    "isOfUnderlyings": false,
    "meaning": "What was paid in today's trades.",
    "name": "bought today of all options",
    "unit": "rupees"
  },
  {
    "code": "options_sold",
    "isOfUnderlyings": false,
    "meaning": "What came in with today's trades.",
    "name": "sold today of all options",
    "unit": "rupees"
  },
  {
    "code": "options_turnover",
    "isOfUnderlyings": false,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover of all options",
    "unit": "rupees"
  },
  {
    "code": "futures_mtm",
    "isOfUnderlyings": false,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_trades_mtm",
    "isOfUnderlyings": false,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_gross_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_net_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_cost",
    "isOfUnderlyings": false,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_bought",
    "isOfUnderlyings": false,
    "meaning": "What was paid in today's trades.",
    "name": "bought today of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_sold",
    "isOfUnderlyings": false,
    "meaning": "What came in with today's trades.",
    "name": "sold today of all futures",
    "unit": "rupees"
  },
  {
    "code": "futures_turnover",
    "isOfUnderlyings": false,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover of all futures",
    "unit": "rupees"
  },
  {
    "code": "shares_mtm",
    "isOfUnderlyings": false,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_trades_mtm",
    "isOfUnderlyings": false,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_gross_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_net_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_cost",
    "isOfUnderlyings": false,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_bought",
    "isOfUnderlyings": false,
    "meaning": "What was paid in today's trades.",
    "name": "bought today of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_sold",
    "isOfUnderlyings": false,
    "meaning": "What came in with today's trades.",
    "name": "sold today of all shares",
    "unit": "rupees"
  },
  {
    "code": "shares_turnover",
    "isOfUnderlyings": false,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover of all shares",
    "unit": "rupees"
  },
  {
    "code": "segment_mtm",
    "isOfUnderlyings": false,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_trades_mtm",
    "isOfUnderlyings": false,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_gross_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_net_exposure",
    "isOfUnderlyings": false,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_cost",
    "isOfUnderlyings": false,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_bought",
    "isOfUnderlyings": false,
    "meaning": "What was paid in today's trades.",
    "name": "bought today in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_sold",
    "isOfUnderlyings": false,
    "meaning": "What came in with today's trades.",
    "name": "sold today in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_turnover",
    "isOfUnderlyings": false,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover in one segment",
    "unit": "rupees"
  },
  {
    "code": "segment_mtm_percent",
    "isOfUnderlyings": false,
    "meaning": "Today's MTM in % of the client's funds.",
    "name": "MTM of the funds in one segment",
    "unit": "percent"
  },
  {
    "code": "segment_loss_percent",
    "isOfUnderlyings": false,
    "meaning": "Today's loss in % of the client's funds, zero with a gain.",
    "name": "loss of the funds in one segment",
    "unit": "percent"
  },
  {
    "code": "underlying_mtm",
    "isOfUnderlyings": true,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_trades_mtm",
    "isOfUnderlyings": true,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_gross_exposure",
    "isOfUnderlyings": true,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_net_exposure",
    "isOfUnderlyings": true,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_cost",
    "isOfUnderlyings": true,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_bought",
    "isOfUnderlyings": true,
    "meaning": "What was paid in today's trades.",
    "name": "bought today in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_sold",
    "isOfUnderlyings": true,
    "meaning": "What came in with today's trades.",
    "name": "sold today in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_turnover",
    "isOfUnderlyings": true,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_margin",
    "isOfUnderlyings": true,
    "meaning": "The margin needed now.",
    "name": "margin in one underlying",
    "unit": "rupees"
  },
  {
    "code": "underlying_margin_percent",
    "isOfUnderlyings": true,
    "meaning": "The margin of one underlying in % of what all underlyings of the client need. It is 100 % with only one.",
    "name": "share of the margin in one underlying",
    "unit": "percent"
  },
  {
    "code": "underlying_delta",
    "isOfUnderlyings": true,
    "meaning": "The delta in units of the underlying, below zero when it gains with falling prices.",
    "name": "delta in one underlying",
    "unit": "quantity"
  },
  {
    "code": "underlying_open_interest",
    "isOfUnderlyings": true,
    "meaning": "The open quantities of all futures and options added up.",
    "name": "open interest in one underlying",
    "unit": "quantity"
  },
  {
    "code": "underlying_open_interest_percent",
    "isOfUnderlyings": true,
    "meaning": "The same in % of what the exchange allows the whole market to hold.",
    "name": "open interest of the market-wide limit in one underlying",
    "unit": "percent"
  },
  {
    "code": "underlying_delta_open_interest",
    "isOfUnderlyings": true,
    "meaning": "The exchange's own count of what is open, as futures, below zero when sold.",
    "name": "delta open interest in one underlying",
    "unit": "quantity"
  },
  {
    "code": "underlying_delta_open_interest_percent",
    "isOfUnderlyings": true,
    "meaning": "The same in % of what the exchange allows the whole market to hold, whether it is bought or sold.",
    "name": "delta open interest of the market-wide limit in one underlying",
    "unit": "percent"
  },
  {
    "code": "position_mtm",
    "isOfUnderlyings": true,
    "meaning": "What was gained today, below zero for a loss.",
    "name": "MTM in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_trades_mtm",
    "isOfUnderlyings": true,
    "meaning": "What today's trades alone gained, below zero for a loss.",
    "name": "MTM of today's trades in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_gross_exposure",
    "isOfUnderlyings": true,
    "meaning": "What the positions are worth, bought and sold added up.",
    "name": "gross exposure in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_net_exposure",
    "isOfUnderlyings": true,
    "meaning": "What the positions are worth, those sold below zero.",
    "name": "net exposure in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_cost",
    "isOfUnderlyings": true,
    "meaning": "What the open positions cost, below zero when more came in than was paid.",
    "name": "cost in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_bought",
    "isOfUnderlyings": true,
    "meaning": "What was paid in today's trades.",
    "name": "bought today in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_sold",
    "isOfUnderlyings": true,
    "meaning": "What came in with today's trades.",
    "name": "sold today in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_turnover",
    "isOfUnderlyings": true,
    "meaning": "Bought and sold today, added up.",
    "name": "turnover in one contract",
    "unit": "rupees"
  },
  {
    "code": "position_quantity",
    "isOfUnderlyings": true,
    "meaning": "The open quantity as the exchange counts it, below zero when sold.",
    "name": "quantity in one contract",
    "unit": "quantity"
  },
  {
    "code": "position_delta",
    "isOfUnderlyings": true,
    "meaning": "The delta in units of the underlying, below zero when it gains with falling prices.",
    "name": "delta in one contract",
    "unit": "quantity"
  }
] as const
