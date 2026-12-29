# Changelog

Semantic Versioning. Groups: Added, Changed, Fixed, Removed, Security.

## Unreleased

### Added
- One program with the roles core, intake, web and migrate, a Compose file for one Linux server, and a status page.
- Module rules that fail the build, and a test that breaks the running containers on purpose.
- The agent instructions, project memory and decision records.
- The day snapshot: `load-day` loads contracts, closing prices, holidays and clients for six segments, and core holds the
  finished day in memory.
- NSE currency as the sixth segment.
- Live prices of all six segments, with volatility and Greeks for the options that are asked for.
- Today's prices are saved every ten seconds, and core has them again after a restart.
- `show-prices` prints the prices, volatilities and Greeks that core holds for a name.
- `check-recording` compares a recorded session of an exchange line with that day's closing prices.
- Trading hours and expiry moments of every segment. A segment that is silent for 30 seconds in trading hours has failed.
- Margins from the exchanges' files: SPAN, exposure, cash and delivery margin. `load-day` loads the margin files, and
  `app margin` shows the margin of any list of positions step by step.
- Live margins of every client, twice a second, and of the broker accounts on their clients' netted positions. With them
  tomorrow's margin, the day's peak and the margins at random moments, which last over a restart.
- `margin` followed by a code prints the live margin of a client or a broker account step by step.
- The margin that each position of a client would need alone.
- Cross margin on the netted futures and shares of the broker accounts that have it. `broker-accounts.csv` says which do,
  and `app margin --cross` shows every offset.
- Trades from the files that the order systems write all day. Each source is described in a settings file. Every line becomes
  a trade or is listed with its reason, and a trade that two systems report counts once.
- Opening positions from the broker's file, loaded with the day.
- Live positions with MTM of the day, of today's trades and of the month, cost, value, exposure and Greeks, and their totals
  per client, segment, kind, underlying and broker account.
- Positions are marked as uncertain while the file of an order system cannot be read although its segment has opened.
- Two clients can have the same trade ID in different segments: `MCX:C001` in the client list is the ID on MCX only.
- `positions` prints what a client holds and gained, and `left-out` every line that did not become a trade or a position.
- Limits on margin, loss, exposure, position size and open interest for a client, a broker account or everyone, from
  `limits.csv`. Core checks them twice a second and keeps one alert for as long as its reason lasts, also over a restart.
- Funds of the clients for each day, from `funds.csv`. A client whose funds are missing, zero or below zero has an alert.
- `alerts` lists the alerts of a day.
- Stocks in the ban period, from the exchange's list and from the desk's own `own-bans.csv`: who holds them, who added to a
  position, and the likely penalty. Stocks from 90 % of their market-wide limit are known as near a ban.
- The exchanges' position limits for index options, during the day and at its end, with the 15 minutes to cure a position,
  and lower ones of the desk from `index-limits.csv`.
- Rules of the desk from `rules.csv`: a condition on any of 74 figures of a client, a segment, an underlying or a contract.
- Warnings that need no entry: shares traded for delivery only, options sold below what they are worth when exercised, trades
  of unknown or closed clients, and trades with the broker's own clients on both sides.
- The limit on delta open interest is compared with the clearing corporation's files.
- Sign-in with four roles, sessions that end after an hour without use and at 05:00, and an audit record that nobody can
  change. `infra/add-admin.sh` makes the first administrator.
- The screens: sign-in, users and roles, the audit log and health. Every table can be sorted, filtered, grouped, saved as a
  layout and exported to Excel or CSV, also with the keyboard alone, and works on a phone.
- Live pages: the client portfolio, all positions, and a window with everything about one client. Figures change every second,
  a client in breach stands out with the reason, and the page says when the figures stand still.
- The page Alerts: the alerts of a day by kind, what nobody has looked at yet, and acknowledging them with a comment.
- The page Risk control: limits and ad hoc funds are changed in the browser and count within a second, and the use of every
  limit is shown live. Each change stands in the audit log. Two people cannot undo each other's work without noticing.
- The page Trades: every trade of the day within two seconds, added up by order system, and for the desk how far each order
  system is read, which lines are no trade and why, and which trades two systems report in different ways.
- The page Clients: clients, broker accounts and trade IDs are changed in the browser, one at a time or with a whole list
  that first shows what it would change. IDs that no client has can be given to one there.
- The pages Contracts and Market calendar: every contract of any loaded day by symbol, expiry, strike, token or ISIN, and the
  holidays of all exchanges.
- The page Ban period: who holds a banned stock, how much is too much and the likely penalty, the stocks near a ban, and the
  desk's own bans, which are set there.
- The page Index options: every position against the limits of the exchanges and of the desk, and the desk's limits.
- The desk's own rules are set on the page Risk control, with every figure they can look at and its meaning.
- The page Margins: the live margin of every client against the funds and in its parts, the underlyings where it is
  concentrated, the peak of any day with the margins at the random moments and what the funds did not cover, the shares that
  are to be delivered with their margin, and the broker accounts. It names the margin file of each segment and says when one
  is old or missing. Every step of a margin can be opened and copied.
- The page Day load: how each segment of a day stands, what is missing, every file with its lines in use and left out, and
  the runs that loaded, closed and cleaned up. A day can be loaded at once, also with files that were refused.
- The page Overview: MTM of today and of every trading day of the month, margin, alerts to review, segments, the clients to look
  at first, and what is missing.
- The page Underlying view: all positions by underlying and client, with net calls, puts and futures and the delta in rupees.
- The page Market watch: prices and Greeks of any contracts, in lists of one's own.
- On the page Day load: the broker's opening file against our own closing positions, contracts that ended and what became of
  them, and opening a day from our own positions when the file does not come.
- The page Day history: the results of every client for any closed days, and the positions at the end of each.
- The page Company actions: bonus, split, rights and dividends with how they were understood, and the futures and options that
  changed.
- The page Scenario analysis: what every position, client and underlying would gain or lose if prices and volatilities moved at
  once, and the worst case. The desk enters up to 16 scenarios there, with own moves for single underlyings.
- History of clients on the page Day history: for each client and day the MTM with the sums of the month and of the financial
  year, the highest margin, the funds, what they did not cover, and the days short of funds.
- A count of the alerts to review at the top of every page, and messages about new ones.
- Special trading sessions are entered on the page Market calendar.
- The page Contracts shows what one lot needs, bought and sold.
- HTTPS for the pages, with the office's certificate or one that `infra/certificate.sh` makes. Without one the pages can only
  be opened on the server itself.
- One pull request a week with newer versions of libraries, images and actions.
- A licence file (all rights reserved), editor settings, and a check of format and lints before each commit.
- How to stop, go back to the version before and restore the database, in `docs/runbooks/server.md`.
- A day is closed when its closing prices are there: what everybody held, the price it ended at and the result of the day,
  of its trades and of the month are stored for each segment. A corrected file or a late trade closes it again.
- `day-results` prints the results of a closed day, and with `--client` what a client held at its end.
- Days are loaded by themselves some seconds after a file is put into its folder or replaced, and closed when their closing
  prices are there. The status page says what is loaded, still to come, late or refused.
- Trading sessions on weekends and holidays, from `special-sessions.csv`.
- Data that is only needed for a while is deleted at night: lines without a trade after 30 days, records of files and kept
  margin files after 90.
- A warning on the status page from 30 days before the certificate of the pages ends.
- The container `backup` copies every change of the database as it happens and everything once a night, and tries the newest
  copy once a week. `docker compose run --rm restore` brings the database back, also as it was at a chosen moment.
- Company actions from NSE's list: bonus, split and rights change quantities and closing prices on the ex-date. Strikes and
  lots that the exchange changed over the night are found by themselves, also in the broker's file with the old ones.
  `company-actions` shows them.
- What becomes of contracts that end: money, the shares, or the future of a commodity option. `settlement` lists it.
- The broker's opening file is compared with our own count of the evening before. The status page says how many positions
  differ, and `compare-opening` names them.
- `open-from-own` opens a day from our own positions when the broker's file does not come. The file takes their place later.
- The files of the exchanges are fetched by themselves, also those that only members get. The line `Downloads` of the status
  page says what is late and why. A newer file placed by hand counts instead. `APP_DOWNLOADS` switches it on.
- `history` shows for every client and day the result, the sums of the month and of the financial year, the highest margin,
  the funds, and how many days in a row and in the month were short.

### Changed
- The folders follow the engineering standard: modules in `crates/modules`, `deploy/` is now `infra/`, runbooks in
  `docs/runbooks`.
- Logs are JSON lines with UTC times, an event name and a trace number that goes from program to program. Their level is a
  setting. A PAN in them shows its last four characters only.
- Lines of libraries have the event `library.message`. No log shows a statement of the database's owner, whatever its level.
- What the exchange lines repeat before 09:00 no longer counts as traded today.
- NSE's contract files are for the trading day after the date in their name. One with the date of the day itself is refused.
- The product's name stands in `brand/` only. Settings start with `APP_`, and the program is called `app`.
- A line of a list that people write is refused when it has more fields than the first line has names. Before, `1,50,000`
  without quotation marks was read as 1.
- Live figures go to the browser packed, about a quarter of what they were. Twenty pages with 50,000 positions fit into an
  ordinary office network.
- A sum in a table is empty when every figure in it is unknown. It was zero.
- Day history names a trading day that nobody closed as soon as a later day is loaded. It was silent about it until a later
  day was closed.

### Fixed
- A closed day is closed again after every correction of the three trading days after it: late trades, the prices of the day
  before, contracts and the owners of trade IDs. Corrected files of these days are loaded by themselves.
- Days short of funds are counted with the margins of all segments also after 15:30.
- A segment that was never loaded for a day is named, and our own positions no longer open the next day without it.
- What a load has stored before it breaks off reaches the running programs with the next one.
- A bonus or split goes to the share, and no longer to a bond with the same symbol.
- An ordinary dividend of exactly one strike step no longer moves the contracts of the share to other strikes.
- Funds of a client who is entered after the file came are taken from it.
- The status page names every refused file, and says when somebody else keeps the days locked.
- Contracts that ended: the page and `settlement` name the segments that are not closed yet.
- The results of a day whose trades nobody could read, because the server stood still and the order system's file is gone,
  are marked. They looked as if nobody had traded.
- A fetched file that the load refuses is asked for again until a good one comes, and the status page names it. It was kept
  for the whole day. The same goes for the lists of holidays and company actions.
- Contracts of BSE and MCX that come out later in the day are fetched too, until the segment closes. From half past eight
  on, those of the day before were good enough without a word. When nobody can tell whether the file is of the day, such as on
  the first day of use, the status page says so.
- One site that does not answer, one file of MCX that cannot be used, or one SPAN file of MCX at which the connection breaks
  no longer keeps the other files away.
- A refused login at NSE or MCX is not tried again after a new start, and MCX's server is not asked again with a login that
  it calls wrong.
- A file in `infra/settings/certificates` that is no certificate no longer stops intake. The status page names it.
- The line `Downloads` names the newest SPAN file of MCX, so that an old one is seen.
- The copies outlive a start before the restore. Kept files that are gone on the server and copies of another database stay in
  the folder of the copies, and the status page names them.
- `restore` stops while the database is still starting, and when the copies are of two databases. It leaves out a damaged copy,
  also when a single bit is wrong, says it when a file with changes is missing or damaged, and gives the time of the last job
  in India time. `restore files` puts only the kept files back, and one that cannot be read holds up no other.
- `restore` takes a time without quotation marks and one after the last change. It refuses one that is still to come, and any
  other form than `2026-12-29 14:30`.
- The status page shows a good copy also when something after it failed, and a folder of the copies that cannot be written.
- The weekly test of the backup is not begun when the disk of the server would get full from it. The status page shows how many
  lines it has read; it showed a line of a log.
- A fault in the folder of the copies does not hold up the copying of the changes, nor an older folder the nightly copy.
- `restore` stops when the copies do not have the moment that was asked for, and gives the commands for the last moment before
  the gap and the first one after it. It said that all was well and gave an older state. When there are copies of several
  databases, it lists all of them with their number and their times, also when another one ran at that moment.
- A damaged place at the end of the last whole file with changes, a file that was cut short, and a folder that cannot be read
  end a restore with the reason. They were taken for the end of the changes.
- A second restore does not start beside the first, and a file that intake writes meanwhile is not replaced by an older one.
- The backup goes on by itself after the clock of the server was wrong, after the share with the copies was away, and after the
  share was full. While the clock and the copies do not fit, the status page says so. Copies that were made in between take the
  place of no night, and kept files are copied every ten minutes.
- `restore` to a moment stops when the clock of the server was wrong after the last copy before it, says which times it has
  seen, and leaves the choice to a person: the same command with `anyway`, or everything. It ended at the first change from a
  clock that was ahead and said that all was well.
- Days that were missed are loaded before today when their files are there, for three trading days. After a restore to an
  earlier day they could not be loaded any more. The status page says when today waits for one of them, and has a line for
  every day that failed or has a damaged contract file.

### Security
- A certificate that names an address in the own network as the place of its issuer leads nowhere, and what lies at such an
  address is kept only when it is a certificate.
- What a server says about a refused login is shown without the user and the password.
