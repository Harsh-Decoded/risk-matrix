# Trades and positions

Positions are made from two things: the broker's opening file, which `load-day` loads once a day, and the trades that the
order systems (OMS) write into their files all day long. How your files look is written down once, in two settings files on
the server. They describe your office, so they belong in `infra/settings`, which git ignores, and never in this repository.

## Setting it up

1. Connect the shares with the files of the order systems on the server and name them in `APP_FOLDERS`, see
   [server.md](server.md).
2. Copy [oms-sources.txt](../templates/oms-sources.txt) to `infra/settings/` and describe each order system in it. The
   file explains every word. Then `docker compose restart intake`.
3. Copy [opening-file.txt](../templates/opening-file.txt) to `infra/settings/` and describe the broker's file in it.
   `load-day` reads it every time.
4. If the broker or an order system calls an index otherwise than the exchange, list it in
   [other-names.csv](../templates/other-names.csv) and put that into `shares/day-files/`.

A mistake in a settings file is named with its line: for the order systems on the status page, for the opening file by
`load-day`.

## Every morning

Put the broker's file into the folder of the day with the files of the exchanges and run
[`load-day`](loading-a-day.md). Until it is loaded there are no positions, and the status page says so. A corrected file
goes the same way: replace it, run `load-day` again, and the positions change in one step.

`load-day` lists the contracts that it matched by one of two rules, so look at them: a share whose series no longer trades
is the same share in the only other series that does, and an expiry that a holiday moved by up to three trading days is the
listed one.

## Looking at it

The page Trades has every trade of the day. Its part Order systems is for those who see all clients: how far each file is
read, the lines without a trade and why, trades that two systems report in different ways, and the lines of the opening file
without a position. On the server the same can be asked for with:

```sh
docker compose exec core app positions C1          # a client, a broker account, or an ID that somebody trades under
docker compose exec core app left-out              # every line that did not become a trade or a position
docker compose exec core app left-out 2026-12-29   # of another day
```

| In `positions` | Meaning |
|---|---|
| Carried | From the opening file. Below zero when sold. |
| Bought, Sold | Today's trades. Shares on NSE and BSE, lots on MCX, contracts in currency. |
| Average | Where the open quantity breaks even: what was paid less what came in, for each unit. |
| Price from | Which price counts: today's close, the last trade, the theoretical price of an option that nobody traded, or one of the day before. |
| `(look at this)` | A price or the rate of a currency is missing. Without any price, a position stands at its own average and shows no gain. |
| Day MTM | The gain since the settlement price of the day before. For shares, since the closing price. |
| Trades MTM | The part of today's trades in it. |
| Month MTM | The gain since the start of the month, with what was booked in contracts that have expired. |

## A day that is over

A segment's day is closed by itself with the first `load-day` that finds the closing prices of that day. What everybody
held is then stored with the price it ended at and with the result, and that record is made again when a corrected file
or a late trade changes it.

```sh
docker compose exec core app day-results                         # the newest closed day, one line per client and segment
docker compose exec core app day-results 2026-12-28 --client C1  # with every position that C1 held at the end
```

| In `day-results` | Meaning |
|---|---|
| Closed | These segments have their result. The others wait for a file, or had a holiday. |
| End price | The settlement price. For a share the closing price, or the last known one when nobody traded it. |
| `something is missing` | A trade can be missing, a line has no contract, or a position has no end price. The result is too small by that. |

## What the status page says

Every order system has a line in intake, `OMS` and its name.

| It says | Meaning |
|---|---|
| `ok … 1520 trades, the last at …` | All lines so far became trades. |
| `… of them count from another file` | Two systems report the same trade. It counts once. |
| `… lines wait for their contract` | The contract is not in the loaded day. The lines are tried again after each load. |
| `… lines are left out` | See `left-out` for the reasons. |
| `… have no time` | These trades count, and only their time is not known. |
| `… is written again` | The file became shorter. It is read from the start as soon as it stops changing. |
| `… is not there`, `… cannot be opened` | Before the segment opens this is no fault. Afterwards trades are missing until the file can be read. |
| `… is still the one of …` | The name of the file has no date in it, and nobody wrote it today. The same holds for it. |
| `… has changed: restart intake to use it` | New settings start with intake. Trades of a file that is no longer named stop counting then. |

The lines about positions are in core.

| It says | Meaning |
|---|---|
| `the opening file of … is not loaded` | Load it with `load-day`. |
| `Missing trades` | The file of an order system cannot be read although its segment has opened. Its trades can be anybody's, so all positions are uncertain. Its own line in intake says why. |
| `Codes without a client` | Somebody traded under these codes, and the client list does not have them. Their positions count under the code until it does. |
| `Incomplete clients` | Some of their lines have no contract, so their figures are too small. See `left-out`. |
| `Positions without a price` | See `(look at this)` above. |
| `Totals … were wrong and were corrected` | The check that runs every minute found a difference. This is a fault of the program: please report it. |

## If something stops

- **Intake**: the figures go on without new trades. It continues at the line where it stopped.
- **The database**: the figures go on with live prices. New trades wait in the files.
- **Core**: it builds everything again from the database, within seconds.
