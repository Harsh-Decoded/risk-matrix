# Limits and alerts

Core checks every client twice a second and keeps an alert for whatever is beyond a limit.

```sh
# on the server, in infra/
docker compose exec web app alerts                 # the newest loaded day, the open ones first
docker compose exec web app alerts 2026-12-29
```

## Limits

`shares/day-files/limits.csv`, next to `clients.csv`. Template: `docs/templates/limits.csv`.

| Column | Meaning |
|---|---|
| `client` | The code of a client. |
| `broker_account` | The code of a broker account: for each of its clients. With neither of the two the line is for everyone. |
| `segment` | `NSECM`, `NSEFO`, `NSECD`, `BSECM`, `BSEFO` or `MCX`. Empty: for all segments together. |
| `margin_used_percent` | Margin in % of the client's funds. |
| `loss_percent` | Loss of the day in % of the funds. |
| `gross_exposure` | In rupees, bought and sold positions added up. |
| `net_exposure` | In rupees, bought less sold. Both directions count. |
| `position` | Quantity of one contract, as the exchange counts it: shares, lots on MCX, contracts in currency. |
| `open_interest` | Quantity of all futures and options of one underlying. |
| `delta_open_interest` | The same in futures, as the clearing corporation counted it. It needs a file, see below. |
| `warn_percent` | The share of the limit from which there is a warning. Empty: 80. `0`: no warnings. |

- A number or a text with a comma in it needs quotation marks, in this list as in all others: `"5,00,000"`. A line with more
  fields than the first line has names is refused.
- An empty field sets no limit. For each figure the closest line that sets it counts: the client's own, then that of the
  broker account, then that for everyone.
- A line with a segment limits the loss and the exposure in that segment. Lines without one limit the client as a whole. For
  the size of a position both count, the one with the segment first.
- Above the limit is a breach. Exactly at the limit is none.
- The list always takes the place of the whole earlier one. One line that cannot be read refuses the list, and the limits
  from before stay in use.

After a change of the list run `load-day` for the day again. It takes a moment and changes nothing else.

Limits can also be set on the page Risk control. They count within a second and stay from day to day. **Whoever uses the page
leaves `limits.csv` as it is:** a list that has not changed is not loaded again, and a changed one takes the place of
everything that was set on the page.

## Funds

`funds.csv` goes into the folder of the day. Template: `docs/templates/funds.csv`.

- `ledger`: what the client has with the broker. **Above zero is the client's money, below zero what the client owes.**
- `ad_hoc`: what the broker adds on top.

The page Risk control shows the funds of every client and can set another ad hoc amount for the day. That amount counts until
somebody takes it back there, also when the list is loaded again, and not on the next day.

Until a day has its own list, the last one is used and `app status core` names its date. A code that is not in the client
list is left out and named.

With funds of zero or below, any margin in use and any loss is a breach of a limit on them, whatever the limit is. A client
with positions and such a limit but without funds has the alert "no funds are entered".

## Banned stocks

The exchange bans a stock from 95 % of its market-wide limit until it is down to 80 %. While it is banned, nobody may add to
a position in its futures and options. These files go into the folder of the day:

| File | Of | What for |
|---|---|---|
| `fo_secban_29122026.csv` | the day itself | The banned stocks. NSE publishes it on the evening before. |
| `combineoi_28122026.csv` | the trading day before | How close every stock is to a ban. |
| `F_CM_DELOI_….csv`, `F_TM_DELOI_….csv` | the trading day before | Only for a limit on `delta_open_interest`: what the clearing corporation counts for each client. NSE gives them only to its members. When both are there, that of the clearing member (`CM`) counts. |

`shares/day-files/own-bans.csv` bans stocks for the broker's clients alone, until they are taken off that list. Template:
`docs/templates/own-bans.csv`. The page Ban period can do the same, and shows who holds which banned stock. **A new list takes
the place of the bans that were set there.**

- Who holds a banned stock has a warning. Beyond what was held when the ban began, or on the other side, it is a breach.
  The alert says how much is too much, what it is worth and what the exchange is likely to charge.
- When the desk bans a stock during the day, what the day began with may be held. Who bought more before that has a breach.
- Everything is counted in futures: an option at its delta. Clients of one broker account count as one.
- In the morning the day before is judged with its closing positions, as the exchange does it. A smaller position is all
  that may be held from then on. Who added to a position has the alert "in the ban period … at the end of …" for this day.
- **The deltas come from the SPAN file that NSE makes at 14:00**, `nsccl.20261229.i04.spn`. Load it on every day on which a
  stock is banned, at the latest before the next day begins. Without it options of that day cannot be judged.

## Index options

The exchanges limit what one tax number may hold in the options of one index. Everything is counted in futures, an option at
its delta, times the value of the index:

| | Net | Bought side, sold side |
|---|---|---|
| At any moment of the day | ₹5,000 crore | ₹10,000 crore each |
| At the end of the day | ₹1,500 crore | ₹10,000 crore each |

Calls bought and puts sold are the long side, calls sold and puts bought the short side. Net is the difference.

- From 80 % of a limit there is a warning.
- The exchanges look at moments that nobody knows before, and again 15 minutes later. Over a limit there is a warning that
  says by when the position has to be back. After that it is a breach.
- **From 14:45 there is no second look**, so a position over a limit is a breach at once.
- From 14:45 there is also a warning when more is held than may be left at the end of the day. Options that end that day do not
  count for it. From 16:00 it is a breach.
- A breach on a day on which options of the index expire costs a deposit. The alert says so.
- Clients of one broker account count as one. Options that have ended no longer count.
- Cash and shares that cover a position are not counted, although the exchanges allow a larger position with them.

`fovolt_28122026.csv` has the volatilities that the exchanges count with. It is on NSE's page of daily reports for
derivatives and goes into the folder of the next day. Without it our own deltas count, and the alerts say so.

`shares/day-files/index-limits.csv` sets lower limits than those of the exchanges, in crores of rupees. Template:
`docs/templates/index-limits.csv`. They can also be set on the page Index options, which shows every position against its
limits. **A new list takes the place of what was set there.**

- A line is for a `client`, for a `broker_account` whose clients count as one, or with neither for everyone, and for one
  `index` or with an empty field for all of them.
- For each figure the closest line that sets it counts. A line for one index comes before a line for all.
- The list always takes the place of the whole earlier one. A limit above that of the exchanges refuses the list.

## Rules of the desk

`shares/day-files/rules.csv` has whatever else the desk wants to be warned of. Template: `docs/templates/rules.csv`.
Rules can also be set on the page Risk control, which names every figure and says what it means. **A new list takes the place
of the rules that were set there**, and a rule that keeps its name keeps its alerts.

| Column | Meaning |
|---|---|
| `name` | Stands in the alert. Each rule needs its own. |
| `figure` | What is looked at, see below. |
| `condition` | `> 80`, `>= 10 and < 20`, `< -50000 or > 50000`. The signs are `<`, `<=`, `>`, `>=` and `=`. A number can have commas, `"< -5,00,000"`, and then the field needs quotation marks. |
| `severity` | `warning` or `breach`. Empty: `warning`. |
| `clients`, `broker_accounts` | Codes with a space between them. The rule is for these clients and for those of these broker accounts, with neither for everyone. |
| `underlyings` | Symbols with a space between them, only for a figure that begins with `underlying_` or `position_`. Empty: all. |
| `message` | Stands at the end of the alert, such as what to do. Can be empty. |

A figure without a beginning is of the whole client. With one, each part is looked at by itself:

| Beginning | Of |
|---|---|
| `options_`, `futures_`, `shares_` | All options of the client, all futures, all shares |
| `segment_` | What the client has in one segment |
| `underlying_` | What the client has in one stock, index or commodity |
| `position_` | One contract |

| Figure | What it is | Beginnings |
|---|---|---|
| `mtm` | What was gained today, below zero for a loss | none, or any |
| `trades_mtm` | What today's trades alone gained | none, or any |
| `gross_exposure` | What the positions are worth, bought and sold added up | none, or any |
| `net_exposure` | The same, those sold below zero | none, or any |
| `cost` | What the open positions cost, below zero when more came in than was paid | none, or any |
| `bought` | What was paid in today's trades | none, or any |
| `sold` | What came in with today's trades | none, or any |
| `turnover` | Bought and sold today, added up | none, or any |
| `mtm_percent` | The MTM in % of the client's funds | none, `segment_` |
| `loss_percent` | The loss in % of the client's funds, zero with a gain | none, `segment_` |
| `margin` | The margin needed now | none, `underlying_` |
| `margin_percent` | In % of the client's funds. For an underlying, in % of what all underlyings of the client need | none, `underlying_` |
| `margin_available` | The funds less the margin, below zero when they do not suffice | none |
| `peak_margin` | The highest margin of the day | none |
| `peak_shortfall` | By how much the highest margin of the day was more than the funds | none |
| `delta` | In units of the underlying, below zero when it gains with falling prices | `underlying_`, `position_` |
| `quantity` | The open quantity as the exchange counts it, below zero when sold | `position_` |
| `open_interest` | The open quantities of all futures and options added up | `underlying_` |
| `open_interest_percent` | The same in % of what the exchange allows the whole market to hold | `underlying_` |
| `delta_open_interest` | The exchange's own count, as futures, below zero when sold. It needs the `DELOI` file | `underlying_` |
| `delta_open_interest_percent` | The same in % of what the exchange allows the whole market to hold | `underlying_` |

- Amounts are in rupees. Figures are rounded to two places before they are compared.
- A rule looks only at clients who hold something or traded today.
- When a price or a position is missing, the rule goes by what is known, as the limits do. When a figure cannot be told at
  all, for example without funds, or a delta while an option has none, the rule finds nothing new. Open alerts stay in both
  cases.
- The list always takes the place of the whole earlier one, and one line that cannot be read refuses it. A rule that keeps its
  name keeps its alerts.

## Other warnings

These need no entry:

| Alert | Reason |
|---|---|
| Traded for delivery only | A client traded or holds a share of the series `BE`, `BZ`, `ST` or `SZ` of NSE. Buying and selling on one day do not cancel out there. BSE's groups of this kind are not known yet. |
| Sold below what it is worth when exercised | The buyer of a sold option gains more by exercising it now than the price at which the position breaks even. That price is what came in this month less what was paid for buying back, for each unit that is still sold. |
| No client has the ID | A trade or a position came under an ID that no client has. The page Clients can give it to one. |
| Closed client | A client who is closed in the client list has positions or trades. |
| Both sides of a trade | The same client, or two clients of one broker account, bought from each other. It is found by the exchange's trade number, so a file of an order system needs that column. |
| Traded with another client of ours | The buyer and the seller of one trade are both clients of the broker. |

The last two stay for the rest of the day, because what happened cannot be undone.

## Alerts

- There is one alert while something holds. When it gets worse, the same alert becomes a breach, and it is written again.
- It ends when its reason has been gone for 30 seconds. If the reason comes back, there is a new alert.
- After a restart of core the open alerts go on. Those of the day before are ended when the new day starts.
- No message leaves the system. Somebody has to look at the page Alerts or at the status page to hear of a breach.
- The page Alerts lists them, first those that nobody has acknowledged, also when they have ended by themselves. A warning
  that somebody has acknowledged is there again when it becomes a breach. An acknowledgement cannot be taken back.
- A trader sees the alerts of the own clients. An alert about a broker account, whose clients count as one, is for the desk
  only.

## What the status page says

| Line | Meaning |
|---|---|
| `Limits … none are entered, and no rules` | Only the warnings that need no entry are given. Load `limits.csv`. |
| `Limits … somebody who is not in the client list` | A code in the list is wrong, or the client is missing in `clients.csv`. |
| `Funds … those of … are in use` | The day has no `funds.csv` yet. |
| `Checks of limits … a position, a price, a delta, a margin or funds missing` | These clients can be over a limit or a rule without an alert. `app status core` says at `Margins` and `Positions` what is missing. Their open alerts stay until it is there. |
| `Banned stocks … the list of … is in use` | The day has no `fo_secban` file yet. |
| `Banned stocks nobody knows` | The desk's or the exchange's list has a stock without futures. Look for a typing error in `own-bans.csv`. |
| `Ban period … cannot be judged` | The SPAN files of the day before were not loaded. Put them into the folder of the day and load it again. |
| `Checks of banned stocks` | A line has no contract yet, or an option has no delta, neither in a file nor from its price. |
| `Delta open interest` | Somebody has a limit on it, and the file is missing or old. |
| `Index options … our own deltas count` | The file with the volatilities is missing, or it does not have this index. |
| `Index options … the volatility of … is in use` | The day has no `fovolt` file yet. |
| `Own limits for index options` | A line is for a code or an index that nobody knows, or for a client whose options count for a broker account. |
| `Checks of index options` | The index has no value yet, or an option has no delta. Open alerts stay until it is there. |
| `Rules … things that nobody knows` | A client, a broker account or a symbol in `rules.csv` is wrong, or missing in the lists of the day. |
| `Market-wide limits` | A rule goes by shares of them, and the file `combineoi` of the day before is missing or old. |
| `Trades between clients … have no number of the exchange` | Nobody can see who was on the other side of these trades. Add the column `trade number` to the settings of the order system. |
| `Alerts to store` | The database is away. The alerts are found and written when it is back. |
