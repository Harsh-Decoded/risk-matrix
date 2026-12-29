# Trades and positions

Positions are made from two things: the broker's opening file, which is loaded once a day, and the trades that the
order systems (OMS) write into their files all day long. How your files look is written down once, in two settings files on
the server. They describe your office, so they belong in `infra/settings`, which git ignores, and never in this repository.

## Setting it up

1. Connect the shares with the files of the order systems on the server and name them in `APP_FOLDERS`, see
   [server.md](server.md).
2. Copy [oms-sources.txt](../templates/oms-sources.txt) to `infra/settings/` and describe each order system in it. The
   file explains every word. Then `docker compose restart intake`.
3. Copy [opening-file.txt](../templates/opening-file.txt) to `infra/settings/` and describe the broker's file in it.
   It is read with every load.
4. If the broker or an order system calls an index otherwise than the exchange, list it in
   [other-names.csv](../templates/other-names.csv) and put that into `shares/day-files/`.

A mistake in a settings file is named with its line on the status page.

## Every morning

Put the broker's file into the [folder of the day](loading-a-day.md) with the files of the exchanges. It is loaded some
seconds later. Until then there are no positions, and the status page says so. A corrected file goes the same way: replace
it, and the positions change in one step.

The result of the load, which [`load-day`](loading-a-day.md) prints, lists the contracts that it matched by one of two rules, so look at them: a share whose series no longer trades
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

A segment's day is closed by itself as soon as the closing prices of that day are loaded. What everybody
held is then stored with the price it ended at and with the result. For three trading days that record is made again when
a corrected file, a late trade or a change of the client list gives another result.

```sh
docker compose exec core app day-results                         # the newest closed day, one line per client and segment
docker compose exec core app day-results 2026-12-28 --client C1  # with every position that C1 held at the end
```

The page Day history shows the same for as many days as are picked.

| In `day-results` | Meaning |
|---|---|
| Closed | These segments have their result. The others wait for a file, or had a holiday. |
| End price | The settlement price. For a share the closing price, or the last known one when nobody traded it. |
| `something is missing` | A trade can be missing, a line has no contract, or a position has no end price. The result is too small by that. |

### The history of the clients

```sh
docker compose exec core app history                                        # everybody, since the first of the month
docker compose exec core app history --from 2026-12-01 --to 2026-12-31 --client C1
```

| In `history` | Meaning |
|---|---|
| Month so far, Year so far | The results of the days added up, since the first of the month and since 1 April |
| Highest margin | The highest one of the day, whenever it was |
| Short by | What the funds did not cover at one of the day's random moments or at the close. `not known`: nobody entered funds, or the program missed one of these moments. |
| Days in a row, Days in month | How many trading days were short, up to this one. The exchanges punish them harder when there are more than three in a row or more than five in a month. |
| `*` | Something is missing, so the amount or the count can be wrong: a segment that is not closed, a year whose first days were never closed, or funds of an earlier list because the day's own never came. The first lines name the segments that are not closed. |

### Contracts that ended

```sh
docker compose exec core app settlement              # of the newest closed day
docker compose exec core app settlement 2026-12-29
```

| Contract | Becomes |
|---|---|
| Future of an index, a commodity or a currency, option of an index or a currency pair | Money, at the final price of the exchange |
| Future on a share | The shares, at the settlement price of the share |
| Share option in the money | The shares, at the strike |
| Commodity option in the money | The next future of the commodity, at the strike |
| Any other option | Nothing |

`not known` says what is missing, and a line below names every segment that is not closed yet. The command then ends with an
error, so that a script notices it. The page Day load shows the same in its part "Contracts that ended".

### The broker's file against our own count

The page Day load shows this in its part "Opening positions", and there a day can also be opened without the file.

From the closed day before, less what ended and with what was delivered, follows what the broker's file should say. The
line `Opening positions` of intake says every morning whether it does, and this lists the differences:

```sh
docker compose exec core app compare-opening              # of the newest loaded day
docker compose exec core app compare-opening 2026-12-30
```

| Difference | Where to look first |
|---|---|
| `not in the broker's file` | A trade that the broker does not have, a transfer, or a contract under another name, see `left-out`. |
| `only in the broker's file` | A trade that no order system reported, shares that came in, or a client that is new to us. |
| `another quantity` | The trades of the day before, shares that are delivered later, or bonus shares that the broker credits later. See `company-actions`. |
| `another cost` | A price or charges that the broker counts otherwise. One rupee is allowed, and so is the value at the closing price. |

A company's shares are compared as one, over both exchanges and all series. A difference changes nothing: the broker's
file opens the day.

On the ex-date of a split or bonus the broker's file may still have the strikes and quantities of the day before. They are
taken as what they are now, and the result of the load says so for every line. See
[company actions](loading-a-day.md#company-actions).

### Without the broker's file

When the file does not come in time, the day can start with our own count:

```sh
docker compose exec core app open-from-own 2026-12-30
```

It needs the day before to be closed in every segment. What was left out the day before is left out here too. The status
page warns all day that the broker's file is missing, and it says when something of the day before has changed since: then
open the day again. Put the file into the folder as soon as it comes: it takes the place of our own count, and a closed day
is worked out again.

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
| `the opening file of … is not loaded` | Put it into the folder of the day. |
| `Missing trades` | The file of an order system cannot be read although its segment has opened. Its trades can be anybody's, so all positions are uncertain. Its own line in intake says why. |
| `Codes without a client` | Somebody traded under these codes, and the client list does not have them. Their positions count under the code until it does. |
| `Incomplete clients` | Some of their lines have no contract, so their figures are too small. See `left-out`. |
| `Positions without a price` | See `(look at this)` above. |
| `Totals … were wrong and were corrected` | The check that runs every minute found a difference. This is a fault of the program: please report it. |

## If something stops

- **Intake**: the figures go on without new trades. It continues at the line where it stopped.
- **The database**: the figures go on with live prices. New trades wait in the files.
- **Core**: it builds everything again from the database, within seconds.
