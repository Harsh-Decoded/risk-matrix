# Loading a trading day

A trading day is loaded from files. The program [fetches those of the exchanges by itself](#downloads). The broker's files and
the lists of the desk are put into the folder of the day, and so is every other file that did not come:

```sh
# on the server, in infra/
cp /where/you/downloaded/* shares/day-files/2026-12-29/
```

The rest goes by itself. Intake looks at the folders every five seconds and loads a file ten seconds after its last change.
It loads today, and from the moment a segment closes on also the next trading day. Files may come one by one and in any
order, and a corrected file replaces what the wrong one gave. In the folders of the last three trading days it also takes
files that come late or are corrected, and it makes up for a day that was missed. What is still missing stands on the status
page and in `docker compose exec web app status intake`:

| Line | What it says |
|---|---|
| `Files of today`, `Files of 30 Dec 2026` | What is loaded, still to come, refused or worth a look. Refused files come first, with their names. From 08:45 on, contracts of today that are missing are a fault. |
| `Downloads` | What has not come yet, what is late and why, and whether a login was refused. See [below](#downloads). |
| `Days to close` | Days that ended and wait for their closing prices, never had opening positions, or were never loaded. Closing prices belong into the folder of the trading day after. `nobody has looked at them yet` stands there for a moment after a start. |
| `Missed day` | Only while today waits for an earlier day that is still to be loaded, and for which one. After two minutes it is a warning. Mostly somebody is still copying files into its folder. To do without that day, move its folder away. |
| `Files of the days` | Only when a folder cannot be looked at, with its day. The other days go on. |
| `Opening positions`, `Opening positions of 30 Dec 2026` | Whether the broker's file says the same as [our own count](trades-and-positions.md#the-brokers-file-against-our-own-count), or that the day was opened without it. |
| `Changes of the days` | Only when somebody else has kept the days locked for two minutes, such as a `load-day` that hangs. Nothing is loaded or closed until it ends. |
| `Holiday lists` | From 15 December on it asks for the list of the next year. |
| `Settings of the opening file` | Only when there is a mistake in them. |
| `Load of a day`, `Closing of a day`, `Clean-up` | Only while the last try failed, and why. |

The page Day load shows what became of every file of a day. For today and the next trading day it has two buttons: `Load now`
does not wait for the next look at the folders, and `Take refused files` takes files that look wrong but are right after all.
Both still wait until no file has changed for ten seconds, and for the days that were
[missed](#after-a-day-without-the-server).

To load any other day, run the load yourself. It ends with an error when a segment has
no contracts or a file was refused, and files that have not changed are skipped:

```sh
docker compose exec intake app load-day 2026-12-29
```

## Downloads

With `APP_DOWNLOADS=true` in `infra/.env`, intake asks for every file of the exchanges from the hour on in which it can be
out, again and again until it is there: contracts, closing prices, margin files, the lists of bans, open interest and
volatilities, the holidays and the company actions. What it has fetched is in its own folder:

```sh
docker compose exec intake ls /files/downloads/2026-12-29
```

A file that you put into `shares/day-files` counts instead when it is newer. So when a download is missing or wrong, place
the right file there, and nothing else is needed.

**What only members get.** `F_AEL_OPT_CONTRACTS` and `CDSael` come from NSE's site for members, and everything of MCX from
its file server. Both need the member's own login, in `infra/secrets/nse_member` and `infra/secrets/mcx_member`:

```text
member code =                  server =
login =                        user =
password =                     password =
key =
```

The key is the one that NSE sends by e-mail when a member registers for the interface of this site, and login and password
are those of this registration too. A login that is left empty means that its files are placed by hand. Ask both exchanges
whether they must know the server's address in the internet.

After every change of a login, start intake again. Many editors write a new file, and the running program keeps the old one:

```sh
docker compose restart intake
```

| It says | What to do |
|---|---|
| `… not there yet` | Nothing. The exchange has not published them. |
| `late: …` | Look on the exchange's website. If the file is there, place it by hand. |
| `… is the same as on an earlier day` | BSE or MCX has not replaced its contracts yet. If the website has newer ones, place them by hand. |
| `nobody can tell whether … is of this day …` | The first day of use, or one after a day without contracts of BSE or MCX. An old file looks like a new one then. Get the contracts from the website and place them by hand. |
| `in use until a newer one comes: …` | Nothing. BSE's contracts have the date of the day before, and may be the right ones. |
| `refused by the load, and asked for again: …` | The page Day load says what is wrong with the file. If it stays, get it from the website, or use `Take refused files` when it is right after all. |
| `the newest MCX SPAN is …` | Compare the time in its name with the clock. Nobody knows when the next one is due, so an old one is no warning. |
| `the site has not answered yet` | Nothing at first. The other sites go on. |
| `… refused the sign-in …: tried again at …` | Nothing at first. If it stays, check the login on the website. |
| `… not tried again until the login is changed` | The password is wrong or has ended. Try it on the website, write the right one into the file, and start intake again. Starting alone tries nothing, because more tries would lock the login. If the login was right after all, save the file again without a change before the start: it gets one new try. |
| `nobody we know has signed its certificate` | See below. |
| `certificate …: …, so it is not used` | The file in `infra/settings/certificates` is no certificate. Often it is a page that was saved instead. |
| `nothing is fetched, so every file is placed by hand: …` | The program cannot read the certificates that the system knows. Everything else goes on. |
| `its certificate has ended`, `… is for another server` | The mistake is on the other side. Place the files by hand until it is put right. |

**A certificate that nobody we know has signed.** The program checks that the other side is the exchange. When an exchange
moves to a new authority, get the authority's root certificate from the authority's own website, compare its fingerprint with
the one that the exchange has published, and put the file into `infra/settings/certificates`. Then
`docker compose restart intake`. Never add a certificate that came over the connection which failed.

MCX's website keeps programs out, so nothing is fetched there. To see what was fetched and why something failed:

```sh
docker compose logs --no-log-prefix intake | grep '"event":"download\.'
```

Nobody has tried the downloads against the real sites yet, see K-75 in `.agent/memory/KNOWN_ISSUES.txt`.

## Folders

```text
shares/day-files/
  holidays-2026.json          the exchange's holiday list, one file for each year
  broker-accounts.csv         templates: docs/templates
  cf-ca-equities-….csv        NSE's list of company actions, see below
  clients.csv
  other-names.csv             only if others call an index otherwise than the exchange
  limits.csv                  see limits-and-alerts.md
  own-bans.csv                stocks that the desk bans by itself, see limits-and-alerts.md
  index-limits.csv            only if the desk allows less in index options than the exchanges, see limits-and-alerts.md
  rules.csv                   what else the desk wants to be warned of, see limits-and-alerts.md
  special-sessions.csv        only if an exchange trades on a weekend or a holiday, see below
  2026-12-29/                 the files of this trading day
    funds.csv                 what the clients have with the broker, see limits-and-alerts.md
```

## Special sessions

An exchange can hold a session on a weekend or a holiday, such as Diwali's or that of a budget day.
`docs/templates/special-sessions.csv` shows how to list them, with the hours in India time. The day then counts as a trading
day of these segments, needs its files like any other, and has a result. The list replaces the one before, so leave earlier
sessions in it.

Sessions can also be entered on the page Market calendar. A list that somebody changes on the server **takes the place of
all sessions of the page**.

## Company actions

Bonus, split and rights change what a client holds and what yesterday's price is worth today. The program fetches NSE's list
every day. If that fails, it is on NSE's website under Corporate Filings, Corporate Actions, Equities. Download the file for
today and the next two weeks, `CF-CA-equities-….csv`, and put it beside the folders of the days. Each list takes the place
of the earlier ones for the time between its first and its last ex-date, and older files may stay.

What it says is applied on the ex-date. The strikes and lots of futures and options need no list: the exchange's contract
file of the day is compared with that of the day before. The result of the load tells what was found:

| It says | Meaning |
|---|---|
| `ACME: a company action changed 84 contracts, 100 are what 50 were` | Strikes and lots have changed. Positions and closing prices follow. |
| `… The list of company actions does not have it` | The contracts have changed, but the shares have not. Download the list again. |
| `the exchange took 10.25 off 84 contracts for a dividend` | The strikes are lower. Options keep their price, futures fall by it. |
| `another name, 84 contracts` | The share is traded under a new symbol. The old one is still understood. |
| `futures and options are not those of the day before` | Nobody can say what became of them, so nothing was changed. Compare the positions with the exchange's circular. |
| `ACME: "Demerger": this changes the share, and only a person can say how` | Nothing was changed. The broker's file must have the new positions. |
| `no list of company actions reaches …` | The list is missing or ends before this day. |

```sh
docker compose exec core app company-actions              # of the newest loaded day
docker compose exec core app company-actions 2026-12-30
```

The page Company actions shows the same for all days from 30 back to 60 ahead, and how many clients hold the share.

## Clients

`docs/templates/clients.csv` shows the columns. A client has a PAN of its own or belongs to a broker account, never both.
The last column lists the IDs that its trades arrive under, with a space between them:

- `C001`: every trade under this ID is the client's.
- `MCX:C001`: only the trades on MCX are. This way two clients can have the same ID in different segments. An ID without
  a segment then stands for all the others. The segments are `NSECM`, `NSEFO`, `NSECD`, `BSECM`, `BSEFO` and `MCX`.

A list in which two clients have the same ID in the same segment is refused, because nobody could say whose the trades are.

Clients and broker accounts can also be changed on the page Clients, one at a time or with a list that has the same columns.
A change there counts within seconds and needs no `load-day`. The files on the server are read again only when somebody
changes them, and then **take the place of what was set on the page for every client they name**. Whoever uses the page
leaves them as they are. The page also lists trade IDs that no client has.

## Files of a day

Files keep the names the exchanges give them. `.gz` and `.zip` need no unpacking.

| Segment | Contracts of the day | Closing prices, of the trading day before |
|---|---|---|
| NSE cash | `NSE_CM_security_28122026.csv` | `BhavCopy_NSE_CM_0_0_0_20261228_F_0000.csv` |
| NSE F&O | `NSE_FO_contract_28122026.csv` | `BhavCopy_NSE_FO_0_0_0_20261228_F_0000.csv` |
| NSE currency | `NSE_CD_contract_28122026.csv` | `BhavCopy_NSE_CD_0_0_0_20261228_F_0000.csv` |
| BSE cash | `BSE_EQ_SCRIP_29122026.csv` | `BhavCopy_BSE_CM_0_0_0_20261228_F_0000.csv` |
| BSE F&O | `BSE_EQD_CONTRACT_29122026.csv` | `BhavCopy_BSE_FO_0_0_0_20261228_F_0000.csv` |
| MCX | `MCXScrips.bcp` | `BhavCopy_MCX_CO_0_0_0_20261228_F_0000.csv` |

Closing values of indices: `ind_close_all_28122026.csv` (NSE) and `DailyIndexFile28122026.csv` (MCX).

NSE makes its contract files after the close, for the trading day after. So the ones of 29 December carry the date of the
evening before, and a file with the date of the day itself is refused: the contracts that end on that day are gone from it.
BSE's may carry the date of the evening before, of the day itself or of a day between them.

Stocks in the ban period and the open interest behind it: `fo_secban_29122026.csv` and `combineoi_28122026.csv`, see
[limits and alerts](limits-and-alerts.md#banned-stocks).

Volatilities for the position limits of index options: `fovolt_28122026.csv`, of the trading day before, see
[limits and alerts](limits-and-alerts.md#index-options).

## Opening positions

The broker's file with the positions that the day starts from goes into the same folder. How it is named and written stands
in `infra/settings/opening-file.txt`, see [trades and positions](trades-and-positions.md). The result says how many lines
became positions, and names contracts that were matched although the file has them slightly wrong. Without this file there
are no positions on this day.

## Margin files

They are for the day itself and come during the day. Put each new one into the folder: the margins use it some seconds
later. All of them are kept, because the live margin takes the newest SPAN file and the
day's highest margin the first one. So load the day's first file too, also when a later one is there already: without it
`app status core` says which file the highest margin is measured by. When a corrected first file is loaded, the highest
margins of that segment start again from the start of the day.

| For | SPAN | Rates |
|---|---|---|
| NSE and BSE shares | | `C_VAR1_29122026_1.DAT` |
| NSE F&O | `nsccl.20261229.i01.spn`, after the close `nsccl.20261229.s.spn` | `ael_29122026.csv`, `F_AEL_OPT_CONTRACTS_29122026.csv` |
| NSE currency | `nsccl_x.20261229.i01.spn` or `nsccl_ix.…` | `CDSael_29122026.csv` |
| BSE F&O | `BSERISK20261229-00.spn` or `.xml` | those of NSE |
| MCX | `MCXRPF-20261229-0930-01-I.spn`, or `MCXRPF-20261229-01.spn` | `Margin Detail Report 20261229.csv` |
| Cross margin | | `IW_281226` and `IB_281226`, of the evening before |

Until the first file of the day is there, the last ones of the trading day before are used, so put those into the folder
too if they were never loaded. `app status core` then says that the files are old.

Without `F_AEL_OPT_CONTRACTS`, sold options pay the rates of the general rule.

The two files for cross margin are on BSE's download page as `IW_281226.zip` and `IB_281226.Zip`. Put in what is inside
them. They say which shares an index stands for, and which indices offset each other. Only broker accounts with `yes` in
the column `cross_margin` of `broker-accounts.csv` get cross margin. When a share of an index is not known by the name in
the file, that index offsets nothing against its shares, and `app status core` names the share. It also names the indices
that are not known. When one of them has futures, add its name to `other-names.csv`.

### The margin of a client

```sh
docker compose exec core app margin C1             # a client or a broker account, as it is now
```

It prints every step with the files, the margin of tomorrow and the highest one of the day. What makes a margin
incomplete stands below it. `app status core` counts the clients whose margin is not complete.

### The margin of a list of positions

```sh
# the form of the list: docs/templates/positions.csv
docker compose exec -T intake app margin < positions.csv
```

It prints every step. Quantities are counted as the exchange counts them, lots on MCX, and are negative when sold.
`--cross` adds what a broker account with these positions saves by cross margin.
`--tomorrow` leaves out what expires today, and `--first-file` takes the files of the day's highest margin. Shares count
at the closing price of the day before.

## What the result means

| It says | Meaning |
|---|---|
| `ready` | Everything is there. |
| `… comes first` | An exchange still trades on the day before, and its files are not loaded. This day follows by itself afterwards. |
| `ready with gaps` | The contracts are there and something else is missing. The result says what. |
| `not ready` | The segment has no contracts for this day. The day before stays in use. |
| `closed` | A weekend or a holiday. |
| `REFUSED … it is for …` | The file belongs to another date. |
| `REFUSED … fewer than half`, `REFUSED … cannot be read` | The file looks incomplete or damaged. Download it again. If it is right after all: `Take refused files` on the page Day load, or `load-day 2026-12-29 --accept-doubtful`. |
| `it is the same file as on …` | This contract file was loaded for an earlier day already, so it may be an old one that nobody replaced. |
| `no holiday list for … is loaded` | Every weekday counts as open until the list is there, which asks for the wrong closing prices after a holiday. |

`docker compose exec web app status core` and the status page show which day the calculations use. They change to a new
one a few seconds after the load. A day in the future waits until its date.

`Days that are closed now` stands below when the closing prices of a day came with this load. What that means is in
[trades-and-positions.md](trades-and-positions.md#a-day-that-is-over).

## What is deleted

Every night between 01:00 and 06:00:

| After | What |
|---|---|
| 30 days | Lines of the order systems' files that did not become a trade. |
| 90 days | The record of loaded files, what the page Day load says about a day, answered requests of that page, lines of the opening file without a contract, closing values of indices, the clearing corporation's open interest, downloads, and kept margin files. The last SPAN file of each day and segment stays, and so do the contract files of BSE and MCX. |

Trades, positions, prices, contracts, margins, funds, alerts, results and the audit record are never deleted by the program.
Files in `shares/day-files` are yours: delete old folders when you like.

## After a day without the server

The containers start with the server. Intake then makes up for the days that were missed, up to three trading days back: each
one that has files in its folder is loaded, the oldest first, and then today. Nobody has to do anything when the files are
there. One that cannot be loaded, or that has a damaged contract file, is tried twice, a minute apart, and then the later ones
go on without it. The status page names it under `Load of a day` with the reason.

**The files of the missed days have to come before those of today**, because contracts cannot be loaded for a day once those
of a later one are. The program fetches only the files of today and of the next trading day, so put the others into their
folders, the earliest day first, as soon as the server runs. When today is loaded already, the closing prices of a missed day
are still taken as those of the day before, but its contracts are not, and `load-day` says `… is loaded already`. If you need
them, go back to a moment before today was loaded, see [Getting the database back](backup.md#getting-the-database-back). The
page Day load shows under `Runs` when that was.

```sh
docker compose stop
docker compose run --rm restore "2026-12-29 07:10"    # a minute before it
cp /where/you/downloaded/* shares/day-files/2026-12-28/
docker compose up -d
```

What people changed on the pages since that moment is gone then.

Days before the last three have to be loaded by hand, the oldest first, while nothing runs:

```sh
docker compose stop
docker compose run --rm intake load-day 2026-12-21
docker compose run --rm intake load-day 2026-12-22
docker compose up -d
```

Intake reads the trades of the last three trading days from the files of the order systems, when these have the day in their
names. Of an older day, or when a file is gone, the trades stay missing. The results of such a day are marked, and are not to
be relied on. A day that was not loaded in time is named in the line `Days to close`.

## Limits

- Days build on each other, so **contracts** can only be loaded for the latest day. For a day before it their file is refused:
  `29 Dec 2026 is loaded already, and a day before the latest one cannot be loaded again`.
- Everything else can come late. Closing prices, the opening file and funds go into the folder that they belong to. Up to
  three trading days later they are taken by themselves. After that, load this folder's day: `app load-day 2026-12-29`.
- A day that is closed is closed again when a file or trade of it changes within three trading days. After that its result
  stays as it is. A day that was never closed is named and tried for twenty trading days.
- On the day an option expires, the exchanges put the price of the underlying where its own closing price belongs. The
  closing price stored instead is what the option was worth: how far it was in the money, or zero.
