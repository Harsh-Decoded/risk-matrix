// Made by the tests of crates/web: UPDATE_CONTRACT=1 cargo test -p web contract. Do not change it by hand.
// One sample of every answer of the server. The type check compares them with the types that the screens use.
import type {
  Acknowledged,
  Added,
  AuditChoices,
  AuditEntries,
  Bans,
  BrokerAccountNames,
  Calendar,
  Changed,
  ClientFundsList,
  ClientHistory,
  ClientList,
  ClientNames,
  ClientsOfUser,
  CompanyActions,
  ContractDay,
  Contracts,
  DayAlerts,
  DayHistory,
  DayLoad,
  DayTrades,
  Deliveries,
  DeskLines,
  Endings,
  Health,
  HeldAtClose,
  IndexOptions,
  KeptMargins,
  Layouts,
  ListResult,
  LiveMessages,
  LotMargins,
  MarginSteps,
  MonthResults,
  OpeningCheck,
  OrderSystems,
  Preferences,
  ProblemBody,
  Quotes,
  RoleLines,
  Runs,
  ScenarioGains,
  SignedInUser,
  Underlyings,
  UnknownTraders,
  Users,
  WaitingAlerts,
} from './types'

export const problemBody = {
  "code": "unusable",
  "message": "Text",
  "field": "username",
  "trace": "0af7"
} satisfies ProblemBody

export const signedInUser = {
  "id": 1,
  "username": "first.user",
  "display_name": "First User",
  "role": "admin",
  "role_name": "Administrator",
  "rights": [
    "positions.read.own",
    "positions.read.all",
    "limits.write",
    "alerts.acknowledge",
    "clients.manage",
    "days.load",
    "health.read",
    "audit.read",
    "users.manage",
    "layouts.publish"
  ]
} satisfies SignedInUser

export const users = {
  "users": [
    {
      "id": 1,
      "username": "first.user",
      "display_name": "First User",
      "role": "trader",
      "role_name": "Trader",
      "is_disabled": false,
      "locked_until": "9999-12-30T22:00:00.999999999Z",
      "signed_in_at": "1970-01-01T00:00:00Z",
      "created_at": "1970-01-01T00:00:00Z",
      "clients": 2,
      "sessions": 1,
      "version": 3
    }
  ]
} satisfies Users

export const roleLines = [
  {
    "code": "admin",
    "name": "Administrator",
    "description": "Everything, including users",
    "rights": [
      "See the positions and alerts of the own clients",
      "See positions, limits and alerts of all clients",
      "Set limits, ad hoc funds and bans",
      "Acknowledge alerts",
      "Change the client list and the broker accounts",
      "Load the files of a day and list special trading sessions",
      "See the state of the system",
      "Read the audit log",
      "Manage users and their roles",
      "Share saved layouts with everybody"
    ],
    "sees_all_clients": true
  },
  {
    "code": "risk_manager",
    "name": "Risk manager",
    "description": "All clients, limits, alerts, and the audit log",
    "rights": [
      "See the positions and alerts of the own clients",
      "See positions, limits and alerts of all clients",
      "Set limits, ad hoc funds and bans",
      "Acknowledge alerts",
      "Change the client list and the broker accounts",
      "Load the files of a day and list special trading sessions",
      "See the state of the system",
      "Read the audit log",
      "Share saved layouts with everybody"
    ],
    "sees_all_clients": true
  },
  {
    "code": "operations",
    "name": "Operations",
    "description": "All clients, files of the day, order systems, client list",
    "rights": [
      "See the positions and alerts of the own clients",
      "See positions, limits and alerts of all clients",
      "Change the client list and the broker accounts",
      "Load the files of a day and list special trading sessions",
      "See the state of the system"
    ],
    "sees_all_clients": true
  },
  {
    "code": "trader",
    "name": "Trader",
    "description": "Only the clients given to this user, nothing to change",
    "rights": [
      "See the positions and alerts of the own clients"
    ],
    "sees_all_clients": false
  }
] satisfies RoleLines

export const added = {
  "id": 2
} satisfies Added

export const changed = {
  "version": 4
} satisfies Changed

export const clientsOfUser = {
  "clients": [
    {
      "code": "C001",
      "name": "A client"
    },
    {
      "code": "C001",
      "name": null
    }
  ]
} satisfies ClientsOfUser

export const clientNames = {
  "clients": [
    {
      "code": "C001",
      "name": "A client"
    }
  ]
} satisfies ClientNames

export const brokerAccountNames = {
  "accounts": [
    {
      "code": "B01",
      "name": "An account"
    }
  ]
} satisfies BrokerAccountNames

export const clientList = {
  "clients": [
    {
      "code": "C001",
      "name": "A client",
      "status": "open",
      "pan": "…234F",
      "broker_account": null,
      "trade_ids": "T1 MCX:T2"
    },
    {
      "code": "C001",
      "name": "A client",
      "status": "open",
      "pan": null,
      "broker_account": "B01",
      "trade_ids": "T1 MCX:T2"
    }
  ],
  "accounts": [
    {
      "code": "B01",
      "name": "An account",
      "pan": "…234F",
      "cross_margin": true
    }
  ]
} satisfies ClientList

export const listResult = {
  "new": [
    "C001"
  ],
  "changed": [
    "C002"
  ],
  "unchanged": 3,
  "not_listed": 4,
  "refused": [
    {
      "reason": "The PAN is not valid.",
      "lines": 2,
      "first_line": 3
    }
  ],
  "problems": [
    "Text."
  ]
} satisfies ListResult

export const unknownTraders = {
  "unknown": [
    {
      "id": "T9",
      "segments": [
        "NSEFO"
      ],
      "trades": 2,
      "last_trade_at": "1970-01-01T00:00:00Z",
      "sources": [
        "One"
      ],
      "positions": 1
    },
    {
      "id": "T9",
      "segments": [
        "NSEFO"
      ],
      "trades": 2,
      "last_trade_at": null,
      "sources": [
        "One"
      ],
      "positions": 1
    }
  ]
} satisfies UnknownTraders

export const deskLines = {
  "lines": [
    {
      "client": "C001",
      "loss_percent": "5",
      "segment": "NSEFO",
      "warn_percent": "80"
    }
  ]
} satisfies DeskLines

export const scenarioGains = {
  "day": "2026-12-29",
  "scenarios": [
    {
      "counts": "yes",
      "name": "Large fall",
      "price": "-10",
      "volatility": "0"
    }
  ],
  "contracts": [
    {
      "contract": 1,
      "gains": [
        -8.5
      ]
    },
    {
      "contract": 2,
      "gains": null
    }
  ]
} satisfies ScenarioGains

export const bans = {
  "is_known": true,
  "stocks": [
    {
      "symbol": "ONE",
      "is_own": false,
      "holders": [
        {
          "who": "C001",
          "is_account": false,
          "name": "A name",
          "allowed": 100.0,
          "now": -50.5,
          "over": 50.5,
          "changed_side": true,
          "value": "50500.5",
          "penalty": "5000",
          "estimated": 1,
          "unknown": 1
        },
        {
          "who": "B01",
          "is_account": true,
          "name": null,
          "allowed": 100.0,
          "now": -50.5,
          "over": 50.5,
          "changed_side": true,
          "value": null,
          "penalty": null,
          "estimated": 1,
          "unknown": 1
        }
      ]
    }
  ],
  "near": [
    {
      "symbol": "TWO",
      "share": 91.5
    }
  ],
  "own": [
    "ONE"
  ]
} satisfies Bans

export const indexOptions = {
  "is_known": true,
  "positions": [
    {
      "who": "C001",
      "is_account": false,
      "name": "A name",
      "index": "NIFTY",
      "price": "24000",
      "long": 100.5,
      "short": 0.0,
      "is_estimate": false,
      "net_use": {
        "value": "1",
        "limit": "2",
        "value_at_the_end": "0",
        "limit_at_the_end": "1.5",
        "severity": "breach"
      },
      "long_use": {
        "value": "1",
        "limit": "2",
        "value_at_the_end": "0",
        "limit_at_the_end": "1.5",
        "severity": "breach"
      },
      "short_use": {
        "value": "1",
        "limit": "2",
        "value_at_the_end": "0",
        "limit_at_the_end": "1.5",
        "severity": "breach"
      }
    },
    {
      "who": "C001",
      "is_account": false,
      "name": "A name",
      "index": "NIFTY",
      "price": null,
      "long": 100.5,
      "short": 0.0,
      "is_estimate": false,
      "net_use": {
        "value": "1",
        "limit": "2",
        "value_at_the_end": "0",
        "limit_at_the_end": "1.5",
        "severity": null
      },
      "long_use": null,
      "short_use": null
    }
  ]
} satisfies IndexOptions

export const underlyings = {
  "underlyings": [
    {
      "symbol": "NIFTY",
      "kind": "index",
      "segments": [
        "NSEFO"
      ]
    }
  ]
} satisfies Underlyings

export const clientFundsList = {
  "day": "2026-12-29",
  "list_of": "2026-12-29",
  "clients": [
    {
      "code": "C001",
      "name": "A client",
      "ledger": "100000",
      "ad_hoc": "5000.5",
      "by_hand": "5000.5"
    }
  ]
} satisfies ClientFundsList

export const dayAlerts = {
  "day": "2026-12-29",
  "alerts": [
    {
      "number": 9,
      "who": "C001",
      "is_account": false,
      "name": "A client",
      "kind": "Loss of the day",
      "severity": "breach",
      "segment": "NSE F&O",
      "underlying": "INDEX",
      "contract": "INDEX 29 Dec 2026 future",
      "message": "Text",
      "raised_at": "1970-01-01T00:00:00Z",
      "breached_at": "1970-01-01T00:00:00Z",
      "ended_at": "1970-01-01T00:00:00Z",
      "acknowledged_at": "1970-01-01T00:00:00Z",
      "acknowledged_by": "first.user",
      "comment": "Called",
      "is_unseen": false
    }
  ]
} satisfies DayAlerts

export const waitingAlerts = {
  "breaches": 2,
  "warnings": 5
} satisfies WaitingAlerts

export const acknowledged = {
  "acknowledged": 2,
  "already": 1
} satisfies Acknowledged

export const dayTrades = {
  "day": "2026-12-29",
  "list": "a1",
  "is_start": true,
  "last": 9,
  "has_more": false,
  "contracts": [
    {
      "id": 1,
      "segment": "NSEFO",
      "underlying": "INDEX",
      "contract": "INDEX 29 Dec 2026 future",
      "kind": "Future",
      "expiry": "2026-12-29",
      "rupees_per_point": "1"
    }
  ],
  "trades": [
    {
      "id": 5,
      "at": "1970-01-01T00:00:00Z",
      "source": "One",
      "client": null,
      "trade_id": "T1",
      "contract": 1,
      "side": "Buy",
      "quantity": 65,
      "price": "100.5",
      "number": "71"
    }
  ],
  "gone": [
    4
  ]
} satisfies DayTrades

export const orderSystems = {
  "day": "2026-12-29",
  "sources": [
    {
      "name": "One",
      "segment": "NSEFO",
      "problem": "Text",
      "file": "one.txt",
      "lines": 5,
      "read_at": "1970-01-01T00:00:00Z",
      "trades": 1,
      "repeats": 1,
      "without_time": 1,
      "last_trade_at": "1970-01-01T00:00:00Z",
      "waiting": 1,
      "left_out": 1
    }
  ],
  "left_out": [
    {
      "source": "One",
      "file": "one.txt",
      "line": 4,
      "reason": "Text",
      "is_waiting": true,
      "text": "Text"
    }
  ],
  "different": [
    {
      "contract": "INDEX 29 Dec 2026 future",
      "number": "71",
      "source": "One",
      "trade_id": "T1",
      "quantity": 65,
      "price": "100.5",
      "other_source": "Two",
      "other_line": 7,
      "other_trade_id": "T2",
      "other_quantity": 60,
      "other_price": "100.5"
    }
  ],
  "opening": [
    {
      "line": 3,
      "client": "C001",
      "contract": "OLD",
      "reason": "Text"
    }
  ]
} satisfies OrderSystems

export const contractDay = {
  "days": [
    "2026-12-29"
  ],
  "day": "2026-12-29",
  "segments": [
    {
      "segment": "NSEFO",
      "contracts": 2
    }
  ]
} satisfies ContractDay

export const lotMargins = {
  "day": "2026-12-29",
  "found": 2,
  "contracts": [
    {
      "id": 1,
      "segment": "NSECM",
      "contract": "ONE EQ",
      "kind": "Share",
      "symbol": "ONE",
      "series": "EQ",
      "underlying": "ONE",
      "isin": "INE000A01010",
      "name": "A company",
      "token": 7,
      "expiry": null,
      "strike": null,
      "side": null,
      "lot_size": 1,
      "multiplier": "1",
      "tick_size": "0.05",
      "close": "100.5",
      "settlement": null,
      "open_interest": null,
      "value": null,
      "bought": {
        "missing": "the calculation does not have this contract",
        "total": null,
        "span": null,
        "exposure": null,
        "additional": null,
        "cash": null
      },
      "sold": {
        "missing": "the calculation does not have this contract",
        "total": null,
        "span": null,
        "exposure": null,
        "additional": null,
        "cash": null
      }
    },
    {
      "id": 2,
      "segment": "NSEFO",
      "contract": "ONE 29 Dec 2026 100 call",
      "kind": "Option",
      "symbol": "ONE",
      "series": null,
      "underlying": "ONE",
      "isin": null,
      "name": null,
      "token": 7,
      "expiry": "2026-12-29",
      "strike": "100",
      "side": "Call",
      "lot_size": 1,
      "multiplier": "1",
      "tick_size": null,
      "close": null,
      "settlement": "2.5",
      "open_interest": 1000,
      "value": "1000",
      "bought": {
        "missing": null,
        "total": "150",
        "span": "100",
        "exposure": "50",
        "additional": "",
        "cash": ""
      },
      "sold": {
        "missing": "the contract has no price",
        "total": null,
        "span": null,
        "exposure": null,
        "additional": null,
        "cash": null
      }
    }
  ]
} satisfies LotMargins

export const quotes = {
  "quotes": [
    {
      "contract": 1,
      "last": "100.5",
      "traded_today": true,
      "traded_at": "2026-12-29T09:30:00Z",
      "previous": "100.5",
      "official_close": null,
      "underlying": "100.5",
      "greeks": {
        "volatility": 0.125,
        "volatility_from": "last trade",
        "underlying_traded_today": true,
        "delta": 0.5,
        "gamma": 0.0004,
        "theta": -2.5,
        "vega": 4.0,
        "theoretical": "101.25"
      },
      "no_greeks": null
    },
    {
      "contract": 1,
      "last": null,
      "traded_today": false,
      "traded_at": null,
      "previous": null,
      "official_close": null,
      "underlying": null,
      "greeks": null,
      "no_greeks": "the underlying has no price"
    }
  ]
} satisfies Quotes

export const contracts = {
  "found": 2,
  "contracts": [
    {
      "id": 1,
      "segment": "NSECM",
      "contract": "ONE EQ",
      "kind": "Share",
      "symbol": "ONE",
      "series": "EQ",
      "underlying": "ONE",
      "isin": "INE000A01010",
      "name": "A company",
      "token": 7,
      "expiry": null,
      "strike": null,
      "side": null,
      "lot_size": 1,
      "multiplier": "1",
      "tick_size": "0.05",
      "close": "100.5",
      "settlement": null,
      "open_interest": null
    },
    {
      "id": 2,
      "segment": "NSEFO",
      "contract": "ONE 29 Dec 2026 100 call",
      "kind": "Option",
      "symbol": "ONE",
      "series": null,
      "underlying": "ONE",
      "isin": null,
      "name": null,
      "token": 7,
      "expiry": "2026-12-29",
      "strike": "100",
      "side": "Call",
      "lot_size": 1,
      "multiplier": "1",
      "tick_size": null,
      "close": null,
      "settlement": "2.5",
      "open_interest": 1000
    }
  ]
} satisfies Contracts

export const calendar = {
  "holidays": [
    {
      "date": "2026-12-29",
      "segment": "MCX",
      "occasion": "A holiday",
      "closure": "full"
    },
    {
      "date": "2026-12-29",
      "segment": "MCX",
      "occasion": "A holiday",
      "closure": "morning"
    },
    {
      "date": "2026-12-29",
      "segment": "MCX",
      "occasion": "A holiday",
      "closure": "evening"
    }
  ]
} satisfies Calendar

export const marginSteps = {
  "text": "C001: margin 150.00\n"
} satisfies MarginSteps

export const deliveries = {
  "deliveries": [
    {
      "client": "C001",
      "name": "A client",
      "segment": "NSEFO",
      "underlying": "ONE",
      "expiry": "2026-12-29",
      "trading_days_left": 3,
      "shares": "-100",
      "charged": "100",
      "price": "250.5",
      "rate": "20",
      "step": "20",
      "margin": "1002"
    },
    {
      "client": "C001",
      "name": null,
      "segment": "NSEFO",
      "underlying": "ONE",
      "expiry": "2026-12-29",
      "trading_days_left": 3,
      "shares": null,
      "charged": null,
      "price": null,
      "rate": null,
      "step": "20",
      "margin": null
    }
  ]
} satisfies Deliveries

export const keptMargins = {
  "days": [
    "2026-12-29"
  ],
  "day": "2026-12-29",
  "moments": [
    {
      "at": "1970-01-01T00:00:00Z",
      "is_close": false,
      "is_missed": true
    },
    {
      "at": "1970-01-01T00:00:00Z",
      "is_close": true,
      "is_missed": false
    }
  ],
  "clients": [
    {
      "who": "C001",
      "is_account": false,
      "name": "A client",
      "peak": {
        "margin": "1000.5",
        "at": "1970-01-01T00:00:00Z",
        "is_complete": true,
        "file": "one.spn"
      },
      "funds": "700",
      "shortfall": "300.5",
      "samples": [
        {
          "margin": "900",
          "is_complete": false
        },
        null
      ]
    },
    {
      "who": "C001",
      "is_account": false,
      "name": null,
      "peak": {
        "margin": null,
        "at": "1970-01-01T00:00:00Z",
        "is_complete": false,
        "file": null
      },
      "funds": null,
      "shortfall": null,
      "samples": [
        {
          "margin": null,
          "is_complete": false
        },
        null
      ]
    },
    {
      "who": "C001",
      "is_account": false,
      "name": null,
      "peak": null,
      "funds": null,
      "shortfall": null,
      "samples": [
        null,
        null
      ]
    }
  ]
} satisfies KeptMargins

export const dayLoad = {
  "days": [
    "2026-12-29"
  ],
  "day": "2026-12-29",
  "can_load": true,
  "standing": {
    "since": "1970-01-01T00:00:00Z",
    "missing": [
      "Funds refused: ",
      "NSE F&O: its contracts are missing",
      "NSE F&O: its contracts are missing",
      "NSE F&O: its contracts are missing",
      "no file for: Funds"
    ],
    "warnings": [
      "A warning"
    ],
    "unused": [
      "two.csv"
    ],
    "segments": [
      {
        "segment": "NSEFO",
        "state": "closed",
        "notes": [
          "its contracts are missing"
        ]
      },
      {
        "segment": "NSEFO",
        "state": "not_ready",
        "notes": [
          "its contracts are missing"
        ]
      },
      {
        "segment": "NSEFO",
        "state": "ready_with_gaps",
        "notes": [
          "its contracts are missing"
        ]
      },
      {
        "segment": "NSEFO",
        "state": "ready",
        "notes": [
          "its contracts are missing"
        ]
      }
    ],
    "files": [
      {
        "what": "Funds",
        "file_name": "one.csv",
        "outcome": "loaded",
        "lines": 5,
        "loaded": 4,
        "notes": []
      },
      {
        "what": "Funds",
        "file_name": null,
        "outcome": "unchanged",
        "lines": null,
        "loaded": null,
        "notes": []
      },
      {
        "what": "Funds",
        "file_name": null,
        "outcome": "refused",
        "lines": null,
        "loaded": null,
        "notes": []
      },
      {
        "what": "Funds",
        "file_name": null,
        "outcome": "missing",
        "lines": null,
        "loaded": null,
        "notes": []
      },
      {
        "what": "Funds",
        "file_name": null,
        "outcome": "waiting",
        "lines": null,
        "loaded": null,
        "notes": []
      }
    ]
  },
  "request": {
    "asked_at": "1970-01-01T00:00:00Z",
    "wish": "open_from_own",
    "started_at": "1970-01-01T00:00:00Z",
    "ended_at": null,
    "answer": null
  }
} satisfies DayLoad

export const openingCheck = {
  "day": "2026-12-29",
  "opened_by": "broker",
  "can_open_from_own": false,
  "closed": [
    {
      "segment": "NSEFO",
      "day": "2026-12-29"
    }
  ],
  "not_closed": [
    {
      "segment": "MCX",
      "day": "2026-12-29"
    }
  ],
  "left_out": 2,
  "compared": 900,
  "differences": [
    {
      "client": "C001",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "segment": "NSEFO",
      "kind": "only_ours",
      "ours": 50,
      "brokers": 75,
      "our_cost": "1000.5",
      "brokers_cost": "1500"
    },
    {
      "client": "C001",
      "contract_id": 5,
      "contract": null,
      "segment": null,
      "kind": "only_brokers",
      "ours": 50,
      "brokers": 75,
      "our_cost": "1000.5",
      "brokers_cost": "1500"
    },
    {
      "client": "C001",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "segment": "NSEFO",
      "kind": "quantity",
      "ours": 50,
      "brokers": 75,
      "our_cost": "1000.5",
      "brokers_cost": "1500"
    },
    {
      "client": "C001",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "segment": "NSEFO",
      "kind": "cost",
      "ours": 50,
      "brokers": 75,
      "our_cost": "1000.5",
      "brokers_cost": "1500"
    }
  ]
} satisfies OpeningCheck

export const endings = {
  "days": [
    "2026-12-29"
  ],
  "day": "2026-12-29",
  "not_closed": [
    "MCX"
  ],
  "lines": [
    {
      "client": "C001",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "quantity": -50,
      "becomes": "money",
      "delivered": null,
      "delivered_quantity": null,
      "price": "24000.5",
      "why": null
    },
    {
      "client": "C001",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "quantity": -50,
      "becomes": "nothing",
      "delivered": null,
      "delivered_quantity": null,
      "price": null,
      "why": null
    },
    {
      "client": "C001",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "quantity": -50,
      "becomes": "delivery",
      "delivered": "INDEX 29 Dec 2026 future",
      "delivered_quantity": -50,
      "price": "100",
      "why": null
    },
    {
      "client": "C001",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "quantity": -50,
      "becomes": "unknown",
      "delivered": null,
      "delivered_quantity": null,
      "price": null,
      "why": "the final price is missing"
    }
  ]
} satisfies Endings

export const monthResults = {
  "days": [
    {
      "day": "2026-12-29",
      "mtm": "-125.5",
      "missing": [
        "MCX"
      ],
      "is_complete": true
    },
    {
      "day": "2026-12-29",
      "mtm": null,
      "missing": [
        "NSEFO",
        "MCX"
      ],
      "is_complete": false
    }
  ]
} satisfies MonthResults

export const dayHistory = {
  "first": "2026-12-29",
  "last": "2026-12-29",
  "days": [
    {
      "day": "2026-12-29",
      "mtm": "120",
      "missing": [
        "MCX"
      ],
      "is_complete": false
    }
  ],
  "results": [
    {
      "day": "2026-12-29",
      "client": "C001",
      "segment": "NSEFO",
      "mtm": "120",
      "trades_mtm": "-5.5",
      "month_mtm": "900",
      "is_complete": false
    }
  ]
} satisfies DayHistory

export const clientHistory = {
  "first": "2026-12-29",
  "last": "2026-12-29",
  "since": "2026-12-29",
  "days": [
    {
      "day": "2026-12-29",
      "mtm": "120",
      "missing": [],
      "is_complete": true
    }
  ],
  "lines": [
    {
      "day": "2026-12-29",
      "client": "C001",
      "results": {
        "mtm": "120",
        "trades_mtm": "-5.5",
        "month_mtm": "900",
        "year_mtm": "1200",
        "is_complete": true,
        "month_is_complete": false,
        "year_is_complete": false
      },
      "peak": {
        "margin": "1500",
        "is_complete": false
      },
      "funds": "1000",
      "funds_are_old": true,
      "not_covered": "350",
      "nobody_looked": false,
      "short_in_a_row": 2,
      "short_in_month": 3,
      "unknown_in_month": 1
    },
    {
      "day": "2026-12-29",
      "client": "C001",
      "results": null,
      "peak": null,
      "funds": null,
      "funds_are_old": true,
      "not_covered": null,
      "nobody_looked": false,
      "short_in_a_row": 2,
      "short_in_month": 3,
      "unknown_in_month": 1
    },
    {
      "day": "2026-12-29",
      "client": "C001",
      "results": {
        "mtm": "120",
        "trades_mtm": "-5.5",
        "month_mtm": "900",
        "year_mtm": "1200",
        "is_complete": true,
        "month_is_complete": false,
        "year_is_complete": false
      },
      "peak": {
        "margin": "1500",
        "is_complete": false
      },
      "funds": "1000",
      "funds_are_old": true,
      "not_covered": null,
      "nobody_looked": true,
      "short_in_a_row": 2,
      "short_in_month": 3,
      "unknown_in_month": 1
    }
  ]
} satisfies ClientHistory

export const heldAtClose = {
  "day": "2026-12-29",
  "result": {
    "day": "2026-12-29",
    "mtm": "120",
    "missing": [
      "MCX"
    ],
    "is_complete": false
  },
  "positions": [
    {
      "client": "C001",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "underlying": "INDEX",
      "carried": 0,
      "bought": 75,
      "sold": 25,
      "quantity": 50,
      "price": "24000.5",
      "mtm": "120",
      "trades_mtm": "-5.5",
      "month_mtm": "900"
    },
    {
      "client": "C001",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": null,
      "underlying": null,
      "carried": 0,
      "bought": 75,
      "sold": 25,
      "quantity": 50,
      "price": null,
      "mtm": null,
      "trades_mtm": null,
      "month_mtm": null
    }
  ]
} satisfies HeldAtClose

export const companyActions = {
  "first": "2026-12-29",
  "last": "2026-12-29",
  "reach": "2026-12-29",
  "actions": [
    {
      "ex_date": "2026-12-29",
      "symbol": "ACME",
      "underlying_id": 7,
      "purpose": "Bonus 1:1",
      "taken_as": "2 shares for 1",
      "changes_share": true,
      "is_unclear": false
    },
    {
      "ex_date": "2026-12-29",
      "symbol": "ACME",
      "underlying_id": 7,
      "purpose": "Dividend - Rs 5 Per Share",
      "taken_as": "a dividend of 5",
      "changes_share": false,
      "is_unclear": false
    },
    {
      "ex_date": "2026-12-29",
      "symbol": "ACME",
      "underlying_id": 7,
      "purpose": "Demerger",
      "taken_as": "something that only a person can say",
      "changes_share": true,
      "is_unclear": true
    }
  ],
  "changes": [
    {
      "day": "2026-12-29",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "became_id": 5,
      "became": "INDEX 29 Dec 2026 future",
      "lot_before": 50,
      "lot_after": 100,
      "lowered": null
    },
    {
      "day": "2026-12-29",
      "segment": "NSEFO",
      "contract_id": 5,
      "contract": "INDEX 29 Dec 2026 future",
      "became_id": 6,
      "became": null,
      "lot_before": 50,
      "lot_after": 100,
      "lowered": "2.5"
    }
  ]
} satisfies CompanyActions

export const runs = {
  "runs": [
    {
      "job": "Load of a day",
      "day": "2026-12-29",
      "started_at": "1970-01-01T00:00:00Z",
      "ended_at": "1970-01-01T00:00:00Z",
      "result": "fine",
      "summary": "loaded: Funds"
    },
    {
      "job": "Load of a day",
      "day": null,
      "started_at": "1970-01-01T00:00:00Z",
      "ended_at": "1970-01-01T00:00:00Z",
      "result": "look",
      "summary": "loaded: Funds"
    },
    {
      "job": "Load of a day",
      "day": null,
      "started_at": "1970-01-01T00:00:00Z",
      "ended_at": "1970-01-01T00:00:00Z",
      "result": "failed",
      "summary": "loaded: Funds"
    }
  ]
} satisfies Runs

export const auditEntries = {
  "entries": [
    {
      "id": 7,
      "at": "1970-01-01T00:00:00Z",
      "user": "first.user",
      "address": "192.0.2.1",
      "action": "user.role_changed",
      "action_name": "Role changed",
      "subject": "second.user",
      "before": {
        "role": "Trader"
      },
      "after": {
        "role": "Operations"
      },
      "trace": "0af7"
    }
  ],
  "has_more": false
} satisfies AuditEntries

export const auditChoices = {
  "users": [
    "first.user"
  ],
  "actions": [
    {
      "code": "user.added",
      "name": "User added"
    }
  ]
} satisfies AuditChoices

export const preferences = {
  "preferences": {
    "grid.density": "compact"
  }
} satisfies Preferences

export const layouts = {
  "layouts": [
    {
      "id": 3,
      "table": "layout-sets",
      "name": "Desk",
      "owner": "First User",
      "is_own": true,
      "is_shared": true,
      "is_for_everyone": true,
      "body": {
        "version": 1
      },
      "updated_at": "1970-01-01T00:00:00Z",
      "updated_by": "first.user"
    }
  ],
  "first": 3
} satisfies Layouts

export const health = {
  "at": "1970-01-01T00:00:00Z",
  "programs": [
    {
      "name": "core",
      "state": "ok",
      "problem": null,
      "version": "1",
      "started_at": "1970-01-01T00:00:00Z",
      "checks": [
        {
          "name": "Database",
          "state": "ok",
          "detail": "connected"
        }
      ]
    },
    {
      "name": "intake",
      "state": "failed",
      "problem": "is not running",
      "version": null,
      "started_at": null,
      "checks": []
    }
  ]
} satisfies Health

export const liveMessages = [
  {
    "type": "book",
    "whole": true,
    "day": "2026-12-29",
    "at": 1,
    "missing_sources": [
      "One"
    ],
    "contracts": [
      {
        "id": 1,
        "segment": "NSEFO",
        "underlying": 7,
        "kind": "option",
        "series": "",
        "expiry": "2026-12-29",
        "strike": 1000000,
        "side": "CE",
        "lot_size": 10,
        "multiplier": 1.0,
        "previous": 1
      }
    ],
    "underlyings": [
      {
        "id": 7,
        "symbol": "XYZ",
        "price": 1
      }
    ],
    "marks": [
      {
        "contract": 1,
        "price": 1,
        "price_from": "last trade",
        "volatility": 12.5,
        "volatility_from": "own price"
      }
    ],
    "clients": [
      {
        "code": "C001",
        "positions": [
          [
            1,
            1,
            0,
            0,
            1,
            false,
            [
              0,
              0,
              0,
              0,
              0,
              0,
              0,
              0
            ],
            [
              0.0,
              0.0,
              0.0,
              0.0
            ]
          ]
        ],
        "gone": [
          2
        ],
        "state": {
          "name": "A client",
          "broker_account": "A1",
          "pending": false,
          "complete": true,
          "booked": 1,
          "funds": {
            "ledger": 1,
            "ad_hoc": 1
          },
          "margin": {
            "complete": false,
            "missing": [
              "Some positions are missing"
            ],
            "total": {
              "total": 1,
              "span": 1,
              "exposure": 1,
              "additional": 1,
              "tender": 1,
              "cash": 1,
              "delivery": 1
            },
            "tomorrow": 1,
            "peak": {
              "margin": 1,
              "at": 1,
              "complete": true
            },
            "segments": [
              {
                "segment": "NSEFO",
                "parts": {
                  "total": 1,
                  "span": 1,
                  "exposure": 1,
                  "additional": 1,
                  "tender": 1,
                  "cash": 1,
                  "delivery": 1
                },
                "peak": {
                  "margin": 1,
                  "at": 1,
                  "complete": true
                }
              }
            ],
            "underlyings": [
              {
                "segment": "NSEFO",
                "underlying": 7,
                "margin": 1,
                "saved": 1
              }
            ],
            "alone": [
              {
                "contract": 1,
                "margin": 1
              }
            ]
          },
          "limits": [
            {
              "limited": "margin_used",
              "about": "XYZ",
              "figure": 1.5,
              "limit": 2.0,
              "share": 75.0,
              "severity": "warning"
            }
          ]
        }
      }
    ],
    "accounts": {
      "all": [
        {
          "code": "A1",
          "margin": 1,
          "complete": true,
          "saved_by_netting": 1,
          "saved_by_cross_margin": 1
        }
      ]
    },
    "margin_files": {
      "all": [
        {
          "segment": "NSEFO",
          "name": "one.spn",
          "old": true
        }
      ]
    }
  },
  {
    "type": "alerts",
    "open": [
      {
        "number": 1,
        "who": "C001",
        "severity": "breach",
        "reason": "margin_used",
        "about": "XYZ",
        "message": "Text",
        "raised_at": 1,
        "breached_at": 1
      }
    ]
  },
  {
    "type": "problem",
    "message": "The calculation program is not running"
  },
  {
    "type": "alive"
  },
  {
    "type": "signed_out"
  }
] satisfies LiveMessages
