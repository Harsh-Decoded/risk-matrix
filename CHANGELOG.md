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

### Changed
- The product's name stands in `brand/` only. Settings start with `APP_`, and the program is called `app`.
