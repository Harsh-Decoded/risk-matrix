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
- Live prices of NSE cash, F&O and currency, with volatility and Greeks for the options that are asked for.
- Trading hours and expiry moments of every segment. A segment that is silent for 30 seconds in trading hours has failed.
- Margins from the exchanges' files: SPAN, exposure, cash and delivery margin. `load-day` loads the margin files, and
  `app margin` shows the margin of any list of positions step by step.
- Margins of broker accounts on their clients' netted positions, tomorrow's margin, the day's peak and margins at random
  moments. They are calculated and tested, and wait for the live positions.
- A licence file (all rights reserved), editor settings, and a check of format and lints before each commit.
- How to stop, go back to the version before and restore the database, in `docs/runbooks/server.md`.

### Changed
- The folders follow the engineering standard: modules in `crates/modules`, `deploy/` is now `infra/`, runbooks in
  `docs/runbooks`.
- The product's name stands in `brand/` only. Settings start with `APP_`, and the program is called `app`.
