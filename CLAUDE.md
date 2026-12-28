# Instructions for Claude Code

Start with `README.md` (state and commands) and `docs/architecture.md` (containers, modules, enforced rules).

## Rules

- **This repository is public.** Never commit passwords, client data, office addresses, host names, people's names or
  exchange line addresses. Tests and examples use 233.252.0.0/24 (multicast) and 192.0.2.0/24.
- **The product's name stands in `brand/` only.** It will change. Names in code, settings, containers and the database
  say what a thing does.
- **Every commit works**: `scripts/check.sh` passes. Run `scripts/smoke.sh` after a change to the containers, the
  programs' start and stop, or the database logins.
- **Shape**: calculations in `domain/` are pure, everything outside comes through a port, `app` only wires. Each rule is
  written once. A new crate or a new use between modules goes into `crates/architecture` first.
- **Store only what something reads**: a column needs a calculation, a screen, a report or a legal duty.
- **Nothing fails silently**: a missing input, a skipped check or a lost packet has a state that people can see.
- **A system of its own**: it reads no other system's data or settings and need not agree with one. Results are checked
  against the exchanges' own files and worked examples.
- **Versions**: a new dependency or an upgrade needs the owner's yes. Dates use jiff.
- **Words on screens and in messages** are plain. No JSON and no code names reach a user.
- **Comments say why**, not what or when. No dates, names or ticket numbers in code.
