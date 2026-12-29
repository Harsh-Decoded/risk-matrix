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
`docs/templates/own-bans.csv`.

- Who holds a banned stock has a warning. Beyond what was held when the ban began, or on the other side, it is a breach.
  The alert says how much is too much, what it is worth and what the exchange is likely to charge.
- When the desk bans a stock during the day, what the day began with may be held. Who bought more before that has a breach.
- Everything is counted in futures: an option at its delta. Clients of one broker account count as one.
- In the morning the day before is judged with its closing positions, as the exchange does it. A smaller position is all
  that may be held from then on. Who added to a position has the alert "in the ban period … at the end of …" for this day.
- **The deltas come from the SPAN file that NSE makes at 14:00**, `nsccl.20261229.i04.spn`. Load it on every day on which a
  stock is banned, at the latest before the next day begins. Without it options of that day cannot be judged.

## Alerts

- There is one alert while something holds. When it gets worse, the same alert becomes a breach.
- It ends when its reason has been gone for 30 seconds. If the reason comes back, there is a new alert.
- After a restart of core the open alerts go on. Those of the day before are ended when the new day starts.

- The page Alerts lists them, first those that nobody has acknowledged, also when they have ended by themselves. A warning
  that somebody has acknowledged is there again when it becomes a breach. An acknowledgement cannot be taken back.
- A trader sees the alerts of the own clients. An alert about a broker account, whose clients count as one, is for the desk
  only.

## What the status page says

| Line | Meaning |
|---|---|
| `Limits … none are entered` | Nobody is checked. Load `limits.csv`. |
| `Limits … somebody who is not in the client list` | A code in the list is wrong, or the client is missing in `clients.csv`. |
| `Funds … those of … are in use` | The day has no `funds.csv` yet. |
| `Checks of limits … a position, a price, a margin or funds missing` | These clients can be over a limit without an alert. `app status core` says at `Margins` and `Positions` what is missing. Their open alerts stay until it is there. |
| `Banned stocks … the list of … is in use` | The day has no `fo_secban` file yet. |
| `Banned stocks nobody knows` | The desk's or the exchange's list has a stock without futures. Look for a typing error in `own-bans.csv`. |
| `Ban period … cannot be judged` | The SPAN files of the day before were not loaded. Put them into the folder of the day and load it again. |
| `Checks of banned stocks` | A line has no contract yet, or an option has no delta, neither in a file nor from its price. |
| `Delta open interest` | Somebody has a limit on it, and the file is missing or old. |
| `Alerts to store` | The database is away. The alerts are found and written when it is back. |
