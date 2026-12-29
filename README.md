# Broker risk management

Live positions, margins and limits for a broker on the Indian markets (NSE, BSE, MCX): one Rust program that runs in
Docker containers on a Linux server.

## Where it stands

Phases 1 to 6 of 8 are built or being built: the day snapshot, live prices with Greeks, trades with positions and MTM,
margins, and limits with alerts. Of the screens there are sign-in, users, the audit log and health; the others follow, then the
end of the day and the switch-over. Until then most results are seen through commands.

Everything is tested with made-up files and packets. A real trading day, real exchange lines and the Linux server itself are
still to be tried, see [.agent/memory/KNOWN_ISSUES.txt](.agent/memory/KNOWN_ISSUES.txt).

## Start it

On a Linux machine with Docker:

```sh
infra/setup.sh                 # creates infra/.env and the passwords
$EDITOR infra/.env             # feeds and folders; empty is fine for a first look
cd infra
docker compose up -d --build
docker compose exec web app status
```

```sh
./add-admin.sh NAME            # makes the first administrator, inside infra/
```

The screens are on <http://127.0.0.1:8080>. Next: [loading a trading day](docs/runbooks/loading-a-day.md) and
[preparing a real server](docs/runbooks/server.md) with [copies of its database](docs/runbooks/backup.md), then
[trades and positions](docs/runbooks/trades-and-positions.md).

## Work on it

```sh
git config core.hooksPath scripts/hooks   # once: checks format and lints before each commit
scripts/check.sh                # format, lints, tests, module rules; needs Docker for a test database
scripts/check-screens.sh        # the same for the screens in ui/; needs the Node version in ui/.node-version
docker build -f infra/Dockerfile -t app:local . && scripts/smoke.sh && scripts/smoke-backup.sh
```

`smoke.sh` starts every container with test packets in place of the exchange lines, then stops the database, crashes
core, mistypes a setting and so on, and checks what happens. At the end it loses the database and restores it.
`smoke-backup.sh` tries what the backup does over weeks: old copies go, a copy is tested again, changes are missing, a copy
is damaged, the folder cannot be written, somebody starts everything before the restore, and the database goes back to a
chosen moment.

To change screens, start `web` as above, then `npm ci && npm run dev` in `ui/` and open <http://localhost:5174>.
Without exchange files, `cargo run -p rpc --example made_up_figures -- $APP_ROOT/run/app/core.sock` in place of `core` sends
made-up live figures of 200 clients.

What is in which folder, how the code is divided and which rules the build enforces:
[docs/architecture.md](docs/architecture.md). Why it is so: [docs/decisions](docs/decisions). Every setting is explained
in [infra/.env.example](infra/.env.example).

Rules, open tasks and questions are in [.agent](.agent/README.txt). Read them before changing anything.

**This repository is public.** Passwords, client data, office addresses and exchange line addresses belong in
`infra/.env` and `infra/secrets` on the server, which git ignores.

## Give it another name

Change `brand/name.txt` and `brand/icon.svg`. The name and the icon users see come from there. Everything else has neutral names, such as the program
`app` and its `APP_` settings, and `scripts/check.sh` fails when the product's name appears anywhere else.

## Licence

Anyone can read this code, but it is not open source: all rights reserved, see [LICENSE](LICENSE).
