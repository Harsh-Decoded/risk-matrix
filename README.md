# RiskMatrix

Broker risk management for Indian markets (NSE, BSE, MCX): live positions, margins and limits. It is a rewrite of
PrimeRMS as one Rust program that runs in Docker containers on a Linux server.

## Where it stands

Phase 0 of 8, the foundation. All containers start, watch each other and recover from faults. The price receivers join
the exchange feeds and count what arrives; they do not read prices yet.

Not done yet, because it needs the Linux server:

- receiving real prices from NSE, BSE and MCX
- recording PrimeRMS's inputs and results on real trading days, which later phases are compared with

## Start it

On a Linux machine with Docker:

```sh
deploy/setup.sh                 # creates deploy/.env and the passwords
$EDITOR deploy/.env             # feeds and folders; empty is fine for a first look
cd deploy
docker compose up -d --build
docker compose exec web riskmatrix status
```

The status page is on <http://127.0.0.1:8080>. Preparing a real server: [docs/server.md](docs/server.md).

## Work on it

```sh
scripts/check.sh                # format, lints, tests, module rules
docker build -f deploy/Dockerfile -t riskmatrix:local . && scripts/smoke.sh
```

`smoke.sh` starts every container with test packets in place of the exchange lines, then stops the database, crashes
core, mistypes a setting and so on, and checks what happens.

How the code is divided and which rules the build enforces: [docs/architecture.md](docs/architecture.md).

**This repository is public.** Passwords, client data, office addresses and exchange line addresses belong in
`deploy/.env` and `deploy/secrets` on the server, which git ignores.
