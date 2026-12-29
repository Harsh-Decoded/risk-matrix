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
