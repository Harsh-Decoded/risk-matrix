# Architecture

The system is a modulith: ten modules in one program. The program is started once per container in a different role.

## Folders

| Folder | What is in it |
|---|---|
| `.agent/` | Rules for agents, and the project's memory: tasks, questions, progress, briefs |
| `AGENTS.md`, `CLAUDE.md` | Pointers to `.agent/`, because each AI tool looks for its own file name |
| `brand/` | The product's name and icon, and nothing else has them |
| `crates/app` | The program that runs: it only wires the parts together |
| `crates/modules/` | The business modules, one folder each |
| `crates/kernel` | Words every module shares, such as the segments |
| `crates/platform` | What a program needs to run in a container: settings, logs, health, database connection |
| `crates/web` | What the browser asks for: sign-in, the check of rights, one file for each group of requests |
| `crates/rpc` | How the programs ask each other. `proto/` is the interface |
| `crates/architecture` | The rules below, as tests |
| `ui/` | The screens: `src/pages` one folder each, `src/grid` the one table they all use, `src/components` buttons and forms, `src/shell` the frame with the menu |
| `migrations/` | Changes of the database schema, in order |
| `infra/` | Compose file, image, example settings, server settings |
| `scripts/` | The checks, and `hooks/` with the one that runs before a commit |
| `docs/decisions/` | One file for each decision |
| `docs/runbooks/` | How to run the server, load a day, read trades and check prices |
| `docs/templates/` | Example files that users fill in |
| `.github/` | The same checks on GitHub |

## Containers

```mermaid
flowchart LR
  exchanges([Exchange prices]) --> core
  files([Files and OMS shares]) --> intake
  intake -- stores --> db[(PostgreSQL)]
  db --> core
  core -- live figures --> web
  db --> web
  web --> desk([Risk desk])
```

| Container | Role | Network |
|---|---|---|
| core | Prices, positions, margins, limits: everything live | The server's own, because exchange multicast does not reach Docker's networks |
| intake | Trades, files, BOD and EOD: slow work with outside systems | Docker's, for downloads |
| web | The screens | Docker's, one published port |
| db | PostgreSQL | None |
| migrate | Brings the schema up to date at start, then ends | None |
| backup | Copies the database, and tries the copies | None |

The containers talk over local sockets in shared volumes: gRPC between the programs, and PostgreSQL's own socket. So no
container opens a port for another, although core sits on the server's network.

`backup` is the image of the database with the scripts in `infra/backup`, because the tools that copy a database must have
its version. A second container of this kind, `restore`, runs only when a person starts it.

## Modules

| Module | Owns | May use |
|---|---|---|
| reference | Trading day, exchanges, contracts, underlyings, closing prices, clients, funds | nothing |
| notices | Notifications and health | nothing |
| access | Users, roles, settings, saved layouts, audit | reference |
| market-data | Exchange lines, newest prices, volatility and Greeks | reference |
| trades | OMS sources, client mapping, duplicate checks | reference, notices |
| positions | Live book, valuation, MTM, client totals | reference, market-data, trades |
| margin | SPAN, exposure, VaR, cross and peak margin | reference, market-data, positions |
| limits | Limits, rules, bans, index limits, alerts, scenarios | reference, market-data, positions, margin, notices |
| day-cycle | Downloads, BOD, EOD, settlement, corporate actions | reference, market-data, trades, positions, margin, limits, notices |
| reports | History of the clients: results, margins, short days | all but market-data and access |

notices has no code yet. It waits until messages leave the system (decision 0054). A module gets its
crate, `crates/modules/<module>`, when its phase starts.

Inside a module, a folder exists only when it has content:

- `domain/` holds the calculations. They are pure: no files, network, database or clock. The time is an argument.
- `application/` holds what the module does, step by step, such as loading a day. Its `ports.rs` says what the module
  needs from outside, as traits, where tests need a stand-in: an exchange line, for example. The database has no trait,
  because its tests run against a real PostgreSQL.
- `adapters/` holds what talks to the outside: the implementations of the ports, files and the module's own tables.
- What the browser asks for is not in the module: every request is in `crates/web`, and every screen in `ui/`.
- `lib.rs` exports the public interface. Other modules see nothing else.

Tests of one file stand at its end. Tests that need a database are in the module's `tests/` folder.

## The trading day

`day-cycle` reads the files of a day and `reference` stores what is in them. Each file is one database transaction
together with its entry in `day_cycle.input_file`, so a load can stop anywhere and be started again.

- **A contract has one number for ever.** The exchange's token only says which contract it is on one day. Futures and
  options are recognised by name, expiry, strike and side; shares by at least two of name, token and ISIN.
- **What the exchange can change has versions.** `contract_version` keeps token, lot, multiplier and tick with the first
  and last day they applied. The open version has no last day.
- **A company action makes a new contract out of an old one.** Every load compares the contracts on shares with those of
  the day before, and `contract_change` keeps what became of each. Shares follow the exchange's list in `company_action`.
  Closing prices, our own count and the broker's file are read through both (decision 0073).
- **One underlying for all exchanges.** Shares join by ISIN, everything else by its symbol.
- **One way to count money.** A gain is price change × quantity × multiplier in every segment, in rupees.
- **Core reads a finished day at once.** The last step of a load raises `reference.data_version`. Core looks at it every
  two seconds and reads the whole day in one database snapshot, so it never sees half a load.

## Prices

`market-data` turns the packets of six exchange lines into one price table, which positions, margin and limits read.

```mermaid
flowchart LR
  line([Exchange line]) --> thread[A thread for each line]
  thread -- packet --> reader[Reader of NSE, BSE or MCX]
  reader -- news --> market[(Price table of the day)]
  market -- once a second --> greeks[Volatility and Greeks]
  greeks --> market
  market -- every ten seconds --> file[(File for a restart)]
```

- **One form for all exchanges.** A reader knows one exchange's packets and gives back news: a trade, an official close, an
  index value. Everything after it is the same for all six segments.
- **The newest price wins.** Every trade has a mark, its time or the quantity of the day, and an older one never replaces a
  newer one. So packets may arrive twice or in the wrong order. What is heard before 09:00 is about the day before (decision
  0024).
- **One table for each loaded day.** When a day is loaded, a new table takes over the prices of the old one by contract
  number and replaces it in one step (decision 0021).
- **Greeks for those who ask.** Only options that a position or a screen needs are calculated (decision 0020).
- **Nothing is lost in silence.** Lost packets, messages that cannot be read, contracts that are not loaded and lines that
  are quiet in trading hours are counted, and the status page shows them.

How to compare the prices with another source: [runbooks/checking-prices.md](runbooks/checking-prices.md).

## The day by itself

`day-cycle` runs in intake on a thread of its own, so that reading a large file never holds up the trades.

```mermaid
flowchart LR
  exchanges([Sites of the exchanges]) --> downloads[Downloads] -- a folder of its own --> load
  folders([Folders of the days]) -- changed and settled --> load[Load]
  page([Request of a person]) --> load
  load --> db[(PostgreSQL)]
  db -- closing prices are there --> close[Close the day]
  close --> db
  night([01:00 to 06:00]) --> clean[Clean-up] --> db
  load & close & clean --> runs[Runs and the report of each day] --> db
```

- **Files start the work, not the clock.** A load begins when the folders, the settings or the days themselves differ from
  the last load. So a late or corrected file needs nobody, and no hour can be missed.
- **Today, and tomorrow once today is over.** From the first close on, the next trading day is loaded too. A segment that
  still trades keeps its order: its next day waits until today is loaded, because a day cannot be loaded behind a later one.
  For the same reason the last three trading days are looked at first. One that was missed while nothing ran is made up for
  when its files are there.
- **One at a time.** Loads, closings and the clean-up hold one lock in the database, whether the program or a person
  started them.
- **What happened is kept.** `day_cycle.run` has a row for each load that changed something, each closing, each night's
  clean-up and each new fault. `day_cycle.day_report` has what is known of every file of a day after all its loads.
- **Downloads only bring files.** They run on a thread of their own, ask for what a day still misses, and put it into a
  folder that is read like the one for people. So a file placed by hand and a fetched one go the same way, and without
  downloads nothing else changes. They ask again for a file that the load has refused, and no site waits for another one.
  Every connection checks the certificate of the other side (decisions 0074 and 0077).
- **Late is a state.** What a day misses is waited for until 08:45 and a fault afterwards.
- **Pages ask, intake does.** A page writes a wish into `day_cycle.request`, and intake answers it in the same row.

What to put where: [runbooks/loading-a-day.md](runbooks/loading-a-day.md).

## Trades and positions

`trades` runs in intake and turns the lines of the order systems' files into trades. `positions` runs in core and has what
every client holds, from the opening positions of the day and every trade since.

```mermaid
flowchart LR
  oms([Files of the order systems]) -- new lines --> follower[A follower for each source]
  follower -- trades, lines left out, place in the file --> db[(PostgreSQL)]
  broker([Broker's opening file]) -- load --> db
  db -- every half second, what changed --> live[(Positions and totals in core)]
  prices[Price table] --> live
  live -- a finished book per client --> readers[Margin and limits]
```

- **Saved together, so counted once.** The trades of some lines and the place reached in the file are one transaction. After
  a stop, reading goes on exactly there.
- **Every line has a fate.** It counts, repeats a trade that another file has, was replaced when its file was written again,
  or is left out with its reason. Nothing is deleted.
- **Changes have numbers.** Every change of a trade gets the next number. Core remembers the last one it has and asks for
  what came after it.
- **The trade keeps the words of the order system.** Which client a trade ID belongs to follows from the client list when
  core reads the trade. So a new client list moves trades to their owner without changing them.
- **Only what a change touches is calculated again.** The old figures of a position are taken out of its totals and the new
  ones put in. Once a minute everything is added up from the beginning, and a difference is corrected and reported.
- **One price rule.** `valuation_price` says what a contract is valued at, and positions, margin and limits all use it.
- **What is missing is known.** Intake writes down whether it can read each order system. While one cannot be read although
  its segment has opened, the book names it, because the missing trades can be anybody's.
- **Readers get finished books.** A `Book` never changes. A new quantity gives a new one, in which the clients that did not
  change are the same objects, so a reader sees at once whose figures it has to renew. A client's `restated` number rises
  only when the past of that client was corrected, not when a trade came on top.

### A closed day

When the closing prices of a segment are there, `day-cycle` closes that day of it: `positions::close` takes the opening
positions, the trades and those prices, and stores what everybody held, the end price and the result. From that follows what
the next day should open with (`domain/ending.rs`, `domain/expected.rs`), which is compared with the broker's file.

- **From stored rows only.** Core has no part in it, so a day can be closed again at any time and gives the same figures.
- **The end price is the start price of the next day.** Both come from one function, so the results of the days of a month
  add up to the result of the month.
- **Closed again when something changed.** A closing keeps the versions of its three inputs. When one of them differs, the
  rows of the segment are replaced in one transaction.
- **No closing without prices.** A segment without closing prices stays open and is named, instead of being closed at the
  last traded prices.

How to describe the files and what the status page says about them:
[runbooks/trades-and-positions.md](runbooks/trades-and-positions.md).

## Margins

`day-cycle` checks every margin file and has `margin` keep it, packed, in the files volume with a row in
`margin.day_file`. Core reads them when a load is finished.

```mermaid
flowchart LR
  files([Margin files of the day]) -- load --> kept[(Files volume)]
  kept -- at the end of a load --> basis[Files linked to the contracts]
  book[Positions of every client] --> keeper[Keeper: twice a second, what has changed]
  prices[Price table] --> keeper
  basis --> keeper
  keeper -- all margins at one moment --> readers[Limits, margin CODE]
  keeper -- peaks, margins at the drawn moments --> db[(PostgreSQL)]
```

- **Linked once.** A `Basis` joins the files of a day to our contracts. A calculation then only looks numbers up. There are
  two: with the newest SPAN files for the live margin, with the first ones for the peak ([decision
  0040](decisions/0040-margin-file-of-the-peak.txt)).
- **One calculation for every use.** `margin(basis, day, positions, prices)` takes any list of contracts and quantities: a
  client's, those of a broker account netted together, or one that a person types.
- **Cross margin only lowers.** For the broker accounts that the desk marked, `cross_margin` takes the clearing
  corporation's index files and gives back a part of the margin on futures and shares that offset each other. A share or
  file that is missing ends the offset, never the margin.
- **Kept up to date in one place.** `Live` has the margins of all clients and broker accounts. A change of positions, files
  or of a price that a margin follows from leads to a new calculation of just the clients concerned.
- **One day at a time.** Positions, prices and files are used together only when they are of the same loaded day. After a
  load they come one after the other, and the last margins stay until all three are there.
- **Readers get finished margins.** `Margins` never changes and names its files. In the next one, the margins that did not
  change are the same objects.
- **Peaks and samples last.** The highest margin of each client is in `margin.peak`, and goes on after a restart. The
  moments at which all margins are kept are drawn once a day; one that nobody took in time counts as missed. Saving runs
  beside the calculations and gives up after a few seconds, so a slow database never holds up a margin.
- **Nothing counts as zero.** A contract without risk figures, rate or price is named in the result, and the margin is
  marked as incomplete. While the trades of an order system cannot be read, no margin counts as complete.

## Limits and alerts

```mermaid
flowchart LR
  lists([limits, rules, funds, bans, open interest, volatilities]) -- load --> db[(PostgreSQL)]
  db -- when their version rises --> keeper[Keeper: twice a second]
  positions[Positions and totals] --> keeper
  margins[Margins] --> keeper
  prices[Values of the indices] --> keeper
  trades[Trades with our clients on both sides] --> keeper
  span([SPAN files]) -- deltas, read beside the checks --> keeper
  keeper -- alerts that changed, bases of banned stocks --> db
  keeper -- open alerts, use of every limit --> readers[Whoever shows them]
```

- **Calculated in `domain`, joined in `application`.** `check(figures, limits)` compares what is known of one client with the
  limits that apply. It knows neither the database nor the other modules' tables.
- **Only who changed is checked.** The positions count their changes, and a margin that did not change is the same object.
- **A finding is not an alert.** A check finds the same thing twice a second. `Tracker` makes one alert of it, raises it when
  it gets worse, and ends it when it has been gone for 30 seconds.
- **Not known is not good.** When a margin or the funds are missing, or the margins are old, the check says that it is not
  sure. What it finds counts, but it ends no alert.
- **Lists have versions.** Every change of the limits raises `limits.list_version`, every change of the funds
  `reference.funds_version`, in the same transaction. Core looks at both on every round.
- **Bans have a base.** What everybody held when a ban began is stored as positions and not as a number, so base and
  position are always counted with the same deltas. [Decision 0051](decisions/0051-how-bans-are-judged.txt).
- **Index options are looked at all the time.** The exchanges look at moments that nobody knows before, so each one counts.
  The keeper remembers for the last 15 minutes when somebody was over a limit, and nothing longer.
  [Decision 0052](decisions/0052-how-index-options-are-watched.txt).
- **A rule is a figure and a condition.** The figures are a fixed list in `domain/rule/figure.rs`, and only those that a rule
  asks for are worked out. [Decision 0053](decisions/0053-rules-of-the-desk-and-smaller-checks.txt).
- **What takes seconds runs beside the checks.** `BanWatch` reads the SPAN files in the background. Until it is done, what
  was known before stays in use, and open alerts stay open.
- **A scenario is calculated for each contract, not for each position.** `Market::gains` says what one unit would gain, and
  whoever shows it multiplies. Core does it when somebody asks. [Decision 0082](decisions/0082-scenario-analysis.txt).
- **Core gives an alert its number.** So alerts are found and counted while the database is away, and written afterwards.

What the desk enters and what the status page says: [runbooks/limits-and-alerts.md](runbooks/limits-and-alerts.md).

## Sign-in and requests

```mermaid
flowchart LR
  browser([Browser]) -- HTTPS, cookie --> guard[Guard: site, session, right]
  guard --> request[Request]
  request --> module[Module]
  module -- change and its entry together --> db[(PostgreSQL)]
```

- **Every request says what it needs.** `crates/web/src/router.rs` takes no request without `Needs`: nothing, a session, or
  one of some rights. The guard checks it before the request is looked at. Which role has which right is one table, in
  `access`.
- **The browser holds no secret that a script can read.** The session is a random number in a cookie that scripts cannot
  read. The database has only its hash, so sessions outlive a restart and end at once when an administrator ends them.
- **Only our own pages can change something.** A request that changes something must come from the address it goes to.
- **A change and its audit entry are one transaction.** An entry can never be changed or deleted, also not in SQL.
- **One form for every refusal**: a code for the program, a sentence for the person, the field it is about, the trace number
  for the logs.
- **The browser's types are checked against the server.** The tests of `crates/web` write one example of every answer to
  `ui/src/lib/server/samples.gen.ts`, and the browser's compiler compares it with its types.

## Live figures in the browser

```mermaid
flowchart LR
  core[(Figures in core)] -- every second, what changed --> web[(Book in web)]
  web -- one connection per page: whole picture, then changes --> page[(Book in the page)]
  page --> tables[Tables]
```

- **Core tells only what changed**, over `crates/rpc/proto/live/v1/live.proto`. `crates/app/src/live_figures` keeps what each
  reader was told, so a client whose figures stand still costs nothing.
- **Web holds the figures once** and sends the same message to everybody who may see all clients. The page of a trader gets the
  own clients only: the others never reach that browser.
- **Long messages go packed** (deflate), so twenty pages do not fill the network of an office. The page unpacks them in the
  order in which they came.
- **A page asks for positions only while it shows them.** Alerts and the state of the connection come always.
- **Trades come from the database, not from core.** The page asks every two seconds and names the last change that it knows,
  so the answer has only what is new. A new day or another list of clients begins the list again.
- **Some margins are asked for.** The steps of a margin, deliveries and the margin of a lot come from core when somebody looks
  at them, over `crates/rpc/proto/margins/v1/margins.proto`. Peaks of a day come from the database.
- **Silence is a fault.** After 15 seconds without a word a page connects again. It keeps the last figures and says that they
  stand still, and why.
- **Names have one home.** The names of segments and limits are written from the Rust code to `ui/src/lib/server/words.gen.ts`,
  in the same way as the examples of the answers.

With 10,000 positions that all change every second, no step in the page takes 50 milliseconds. With 50,000 a second's news
takes 300 to 600, and twenty such pages need 0.4 Gbit/s together (measured with `made_up_figures` in Chromium).

## Rules the build enforces

`crates/architecture` holds the table above as code, and its tests fail the build when

1. a module uses a crate that its row does not allow,
2. SQL in a module names a table of another module's schema,
3. a file in `domain/` uses files, the network, the database, threads or the clock,
4. a new crate is neither a module nor part of the frame,
5. a module stands outside `crates/modules`, or has a file or folder beside those named above,
6. a file outside `brand/` contains the product's name,
7. a log entry has no event name.

A change of these rules is a change of that file, so it shows in review.

## What a program promises

- **Settings.** An unknown `APP_` name or a bad value stops the program with the name and the reason.
- **Health.** Each part posts its checks and says how long they stay true. A part that goes silent turns to failed.
  `app status` prints them, the page Health shows them, and Docker calls a container unhealthy when one has failed.
  Another program being down is only a warning.
- **Database.** Programs start without it and connect again by themselves. A program older than the schema reports a
  failure.
- **Logs.** One line of JSON for each event, with the same first fields everywhere. A trace number goes with a request from
  program to program, in the W3C header `traceparent`. A PAN shows its last four characters only, whoever wrote the line.
- **Stop.** SIGTERM ends every program within seconds, with exit code 0.
- **Hang.** Core ends itself when its main loop stands still for 30 seconds, and Docker starts it again.
- **One of each.** A second core refuses to start while the first one answers.
- **Time.** `kernel::ist` is the only source of dates and clock times. Containers run on UTC.

## Database

Each module has its own schema. `migrations/` is applied by the `migrate` container with the owner's login. The
programs use a second login that can read and write rows but not change the schema. It has no search path, so a query
that does not name its schema fails at once. `migrate` gives it rights on every table at every start, so a new table
cannot lack them.

## Copies of the database

```mermaid
flowchart LR
  db[(PostgreSQL)] -- every change --> changes([Changes])
  db -- once a night --> copy([Full copy])
  copy & changes -- once a week --> test[Database beside it, read completely]
  test & copy -- what was done --> run[day_cycle.run] --> status[Status page]
```

- **The database's own tools.** `pg_basebackup` copies, `pg_verifybackup` checks each file of a copy when it is made and
  before it is restored, and `pg_receivewal` takes every change. The scripts say when, tidy up and write down what happened.
- **A series is a unit.** Copies and changes stand in one folder. Whenever changes may be missing, because nobody copied them
  for too long, the database was restored or the folder is another one, a new series begins with a full copy. So a restore
  never joins what does not belong together. A file with changes that is damaged or missing ends a restore with a fault and is
  never taken for the end of the changes. Neither is a moment between two series: the restore names the last one before it and
  the first one after it.
- **Copies are not a mirror.** What is gone on the server may have been lost there. Copies of another database are never deleted
  by the program, and kept files stay in the copies for as long as a copy may need them. So nothing is lost when somebody
  starts everything before the restore.
- **The test looks for its own trace.** After a copy the backup writes a row. The restored database must have the newest row,
  which shows that the changes after the copy are complete too.
- **A login of its own.** It may copy the database and add to `day_cycle.run`, and has no right on any other table.
- **It never holds up the database.** What is not copied is kept up to 4 GB and then given up.

How to set it up and get a database back: [runbooks/backup.md](runbooks/backup.md).
