# Loading a trading day

A trading day is loaded from files, by hand until the automatic downloads of phase 7. The evening before or early in the
morning, once the exchanges have published the files:

```sh
# on the server, in deploy/
cp /where/you/downloaded/* shares/day-files/2026-12-29/
docker compose exec intake app load-day 2026-12-29
```

The command prints what became of every file and ends with an error when a segment has no contracts or a file was
refused. Run it as often as you like: files that have not changed are skipped, and a corrected file replaces what the
wrong one gave.

## Folders

```text
shares/day-files/
  holidays-2026.json          the exchange's holiday list, one file for each year
  broker-accounts.csv         templates: docs/templates
  clients.csv
  2026-12-29/                 the files of this trading day
```

## Files of a day

Files keep the names the exchanges give them. `.gz` and `.zip` need no unpacking.

| Segment | Contracts, of the day itself | Closing prices, of the trading day before |
|---|---|---|
| NSE cash | `NSE_CM_security_29122026.csv` | `BhavCopy_NSE_CM_0_0_0_20261228_F_0000.csv` |
| NSE F&O | `NSE_FO_contract_29122026.csv` | `BhavCopy_NSE_FO_0_0_0_20261228_F_0000.csv` |
| NSE currency | `NSE_CD_contract_29122026.csv` | `BhavCopy_NSE_CD_0_0_0_20261228_F_0000.csv` |
| BSE cash | `BSE_EQ_SCRIP_29122026.csv` | `BhavCopy_BSE_CM_0_0_0_20261228_F_0000.csv` |
| BSE F&O | `BSE_EQD_CONTRACT_29122026.csv` | `BhavCopy_BSE_FO_0_0_0_20261228_F_0000.csv` |
| MCX | `MCXScrips.bcp` | `BhavCopy_MCX_CO_0_0_0_20261228_F_0000.csv` |

Closing values of indices: `ind_close_all_28122026.csv` (NSE) and `DailyIndexFile28122026.csv` (MCX).

A contract file named after the evening before, or after a day since the last trading day, is accepted too.

## What the result means

| It says | Meaning |
|---|---|
| `ready` | Everything is there. |
| `ready with gaps` | The contracts are there and something else is missing. The result says what. |
| `not ready` | The segment has no contracts for this day. The day before stays in use. |
| `closed` | A weekend or a holiday. |
| `REFUSED … it is for …` | The file belongs to another date. |
| `REFUSED … fewer than half`, `REFUSED … cannot be read` | The file looks incomplete or damaged. Download it again. If it is right after all: `load-day 2026-12-29 --accept-doubtful`. |
| `it is the same file as on …` | This contract file was loaded for an earlier day already, so it may be an old one that nobody replaced. |
| `no holiday list for … is loaded` | Every weekday counts as open until the list is there, which asks for the wrong closing prices after a holiday. |

`docker compose exec web app status core` and the status page show which day the calculations use. They change to a new
one a few seconds after the command ends. A day in the future waits until its date.

## Limits

- Days build on each other. Only the latest day can be loaded again, not one before it.
- A trading session on a weekend, such as Diwali's or a budget day, cannot be loaded yet.
- On the day an option expires, the exchanges put the price of the underlying where its own closing price belongs. The
  closing price stored instead is what the option was worth: how far it was in the money, or zero.
