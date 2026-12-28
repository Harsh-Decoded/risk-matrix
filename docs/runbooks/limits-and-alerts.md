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
| `delta_open_interest` | The same in futures. |
| `warn_percent` | The share of the limit from which there is a warning. Empty: 80. `0`: no warnings. |

- An empty field sets no limit. For each figure the closest line that sets it counts: the client's own, then that of the
  broker account, then that for everyone.
- A line with a segment limits the loss and the exposure in that segment. Lines without one limit the client as a whole. For
  the size of a position both count, the one with the segment first.
- Above the limit is a breach. Exactly at the limit is none.
- The list always takes the place of the whole earlier one. One line that cannot be read refuses the list, and the limits
  from before stay in use.

After a change run `load-day` for the day again. It takes a moment and changes nothing else.

## Funds

`funds.csv` goes into the folder of the day. Template: `docs/templates/funds.csv`.

- `ledger`: what the client has with the broker. **Above zero is the client's money, below zero what the client owes.**
- `ad_hoc`: what the broker adds on top.

Until a day has its own list, the last one is used and `app status core` names its date. A code that is not in the client
list is left out and named.

With funds of zero or below, any margin in use and any loss is a breach of a limit on them, whatever the limit is. A client
with positions and such a limit but without funds has the alert "no funds are entered".

## Alerts

- There is one alert while something holds. When it gets worse, the same alert becomes a breach.
- It ends when its reason has been gone for 30 seconds. If the reason comes back, there is a new alert.
- After a restart of core the open alerts go on. Those of the day before are ended when the new day starts.

## What the status page says

| Line | Meaning |
|---|---|
| `Limits … none are entered` | Nobody is checked. Load `limits.csv`. |
| `Limits … somebody who is not in the client list` | A code in the list is wrong, or the client is missing in `clients.csv`. |
| `Funds … those of … are in use` | The day has no `funds.csv` yet. |
| `Checks of limits … a price, a margin or funds missing` | These clients can be over a limit without an alert. `app status core` says at `Margins` and `Positions` what is missing. Their open alerts stay until it is there. |
| `Alerts to store` | The database is away. The alerts are found and written when it is back. |
