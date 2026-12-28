# Architecture

The system is a modulith: ten modules in one program. The program is started once per container in a different role.

## Containers

| Container | Role | Network |
|---|---|---|
| core | Prices, positions, margins, limits: everything live | The server's own, because exchange multicast does not reach Docker's networks |
| intake | Trades, files, BOD and EOD: slow work with outside systems | Docker's, for downloads |
| web | The screens | Docker's, one published port |
| db | PostgreSQL | None |
| migrate | Brings the schema up to date at start, then ends | None |

The containers talk over local sockets in shared volumes: gRPC between the programs, and PostgreSQL's own socket. So no
container opens a port for another, although core sits on the server's network.

A backup container follows with phase 7.

## Modules

| Module | Owns | May use |
|---|---|---|
| reference | Trading day, exchanges, contracts, underlyings, closing prices, clients, funds | nothing |
| notices | Notifications and health | nothing |
| access | Users, roles, settings, saved layouts, audit | reference |
| market-data | Feeds, latest prices, IV and Greeks | reference |
| trades | OMS sources, client mapping, duplicate checks | reference, notices |
| positions | Live book, valuation, MTM, client totals | reference, market-data, trades |
| margin | SPAN, exposure, VaR, cross and peak margin | reference, market-data, positions |
| limits | Limits, rules, bans, index limits, alerts | reference, market-data, positions, margin, notices |
| day-cycle | Downloads, BOD, EOD, settlement, corporate actions | reference, market-data, trades, positions, margin, notices |
| reports | Report files, history, clean-up | all but market-data and access |

reference, market-data and day-cycle have code so far. A module gets its crate, `crates/<module>`, when its phase starts.

Inside a module:

- `domain/` holds the calculations. They are pure: no files, network, database or clock. The time is an argument.
- `ports.rs` says what the module needs from outside, as traits, where tests need a stand-in: an exchange line, for
  example. The database has no trait, because its tests run against a real PostgreSQL.
- `adapters/` holds what talks to the outside: the implementations of the ports, files and the module's own tables.
- `lib.rs` exports the public interface. Other modules see nothing else.

Around the modules stand `kernel` (words every module shares), `platform` (what a program needs to run in a container),
`rpc` (questions between the programs) and `app` (the program itself, which only wires things together).

## The trading day

`day-cycle` reads the files of a day and `reference` stores what is in them. Each file is one database transaction
together with its entry in `day_cycle.input_file`, so a load can stop anywhere and be started again.

- **A contract has one number for ever.** The exchange's token only says which contract it is on one day. Futures and
  options are recognised by name, expiry, strike and side; shares by at least two of name, token and ISIN.
- **What the exchange can change has versions.** `contract_version` keeps token, lot, multiplier and tick with the first
  and last day they applied. The open version has no last day.
- **One underlying for all exchanges.** Shares join by ISIN, everything else by its symbol.
- **One way to count money.** A gain is price change × quantity × multiplier in every segment, in rupees.
- **Core reads a finished day at once.** The last step of a load raises `reference.data_version`. Core looks at it every
  two seconds and reads the whole day in one database snapshot, so it never sees half a load.

## Rules the build enforces

`crates/architecture` holds the table above as code, and its tests fail the build when

1. a module uses a crate that its row does not allow,
2. SQL in a module names a table of another module's schema,
3. a file in `domain/` uses files, the network, the database, threads or the clock,
4. a new crate is neither a module nor part of the frame,
5. a file outside `brand/` contains the product's name.

A change of these rules is a change of that file, so it shows in review.

## What a program promises

- **Settings.** An unknown `APP_` name or a bad value stops the program with the name and the reason.
- **Health.** Each part posts its checks and says how long they stay true. A part that goes silent turns to failed.
  `app status` prints them, the web page shows them, and Docker calls a container unhealthy when one has failed.
  Another program being down is only a warning.
- **Database.** Programs start without it and connect again by themselves. A program older than the schema reports a
  failure.
- **Stop.** SIGTERM ends every program within seconds, with exit code 0.
- **Hang.** Core ends itself when its main loop stands still for 30 seconds, and Docker starts it again.
- **One of each.** A second core refuses to start while the first one answers.
- **Time.** `kernel::ist` is the only source of dates and clock times. Containers run on UTC.

## Database

Each module has its own schema. `migrations/` is applied by the `migrate` container with the owner's login. The
programs use a second login that can read and write rows but not change the schema. It has no search path, so a query
that does not name its schema fails at once. `migrate` gives it rights on every table at every start, so a new table
cannot lack them.
