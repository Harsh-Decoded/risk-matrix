# Preparing the Linux server

Nothing here has been tried on the real server yet, because it does not exist. The steps were tested on a cloud machine
with test packets.

## What it needs

- 64-bit Linux with Docker Engine and the Compose plugin. Docker Desktop is fine for a first look without prices.
- A network card on the office network that carries NSE and BSE prices, and one on the MCX line.
- Outgoing internet access to the NSE, BSE and MCX download sites.
- A starting size of 8 cores, 32 GB of memory and 500 GB of SSD. This is an estimate.

## Steps

1. Allow a large receive buffer, or prices are lost at the open:

   ```sh
   sudo cp infra/host/90-receive-buffer.conf /etc/sysctl.d/ && sudo sysctl --system
   ```

2. Keep the server's clock right with a time service such as chrony.
3. Run `infra/setup.sh`. Fill in the feeds in `infra/.env`, each with the address of the network card its line is on.
4. Put MCX's list of messages, `MDIFastTemplates-1.1.xml`, into `infra/settings/mcx/`. MCX gives it to its members
   together with the description of its price line. A new version takes effect when core starts again.
5. Connect the office shares on the server itself, for example with `mount.cifs` and a credentials file that only root
   can read. Put each below `APP_SHARES_DIR` and name it in `APP_FOLDERS`. The programs read them and never write.
6. Describe the files of the order systems and the broker's opening file:
   [trades and positions](trades-and-positions.md).
   For the files that the exchanges give only to members, fill in `infra/secrets/nse_member` and `infra/secrets/mcx_member`:
   [downloads](loading-a-day.md#downloads).
7. Start:

   ```sh
   cd infra && docker compose up -d --build
   ```

8. Make the first administrator, who then makes the other users on the page Users and roles:

   ```sh
   infra/add-admin.sh NAME
   ```

9. Open the pages to the office. Without this step they can be opened on the server only:

   ```sh
   infra/certificate.sh NAME-OR-ADDRESS-OF-THE-SERVER...
   ```

   Then set `APP_WEB_ADDRESS` in `infra/.env` to the server's address in the office network, and run
   `docker compose up -d` in `infra/`. Install `infra/https/certificate.pem` as a trusted certificate on every computer
   that opens the pages. If the office has its own certificate authority, use its files instead, as the script explains.
   The certificate that the script makes ends after 825 days, and browsers then warn. Move the old files away, run the
   script again and `docker compose restart web`. The status page warns 30 days before.
10. Give the backup a share of another machine: [backup.md](backup.md).

## Nobody can sign in

- **An administrator forgot the password, or is locked**: `infra/add-admin.sh NAME` with a new password.
- **Another user forgot it**: an administrator sets a new one on the page Users and roles.
- **Five wrong passwords** lock a name for 15 minutes. An administrator can unlock it.

## Is it working?

```sh
docker compose exec core app status core
```

During trading hours every feed should say `ok … receiving`.

| It says | Meaning |
|---|---|
| `waiting … listening, no packet yet` | The line is joined but silent. Outside trading hours this is normal. Otherwise check the group, the port, the card, the server's firewall, and `rp_filter` on the card of a leased line. |
| `failed … no network card of this server has the address …` | The part after `@` is not an address of this server. |
| `warning … receive buffer is …` | Step 1 is missing. |
| `failed … MCX's list of messages cannot be read …` | Step 4 is missing. Core looks for the file again by itself. |
| `warning … packets lost` | The server could not keep up. Prices were missed. |
| `failed … the share is not connected on this server` | The folder exists, but the other machine's share is not mounted on it. |
| `failed … does not answer for … seconds` | The other machine is off or its share hangs. |

## Reading the logs

Every line is one event: time in UTC, level, program, version, environment, trace number, name of the event, a sentence.
Docker keeps the newest 200 MB of each program.

```sh
docker compose logs -f core                                                # as it happens
docker compose logs --no-log-prefix core | jq -r '[.timestamp, .level, .event, .message] | join("  ")'
docker compose logs --no-log-prefix core | grep '"event":"feed.stopped"'   # one kind of event
docker compose logs --no-log-prefix | grep 4bf92f3577b34da6                # one request through all programs
```

A command that fails prints its trace number. Lines that belong to no request carry the number of the program's run.
`APP_LOG_LEVEL_WEB=debug` in `infra/.env` and `docker compose up -d` show more of one program, every request that it answers
for example, and restart only that one. `APP_LOG_LEVEL` is for all of them. Core restarts outside trading hours only.

## Updating

```sh
git pull && infra/setup.sh && cd infra && docker compose up -d --build && docker compose restart backup
```

`setup.sh` adds what a new version needs, such as another password file, and replaces nothing. The backup is restarted because
its scripts stand in the folder `infra/backup` and not in the image, so Docker does not notice that they are new.

Update core only outside trading hours: prices, margins and limits stand still while it restarts.

## Going back to the version before

Note the time before every update, and the version that runs: `git rev-parse HEAD`. The database schema moves forward only. If
the update brought no new file in `migrations/`, this is enough, in `infra/`:

```sh
git checkout THE_VERSION_BEFORE
docker compose up -d --build && docker compose restart backup
```

If it did, the older program reports a failure with the newer database. Restore the database to the moment before the update, and
start nothing in between, because the newer program would change it again at once:

```sh
docker compose stop
docker compose run --rm restore "2026-12-29 18:40"    # the time that you have noted
git checkout THE_VERSION_BEFORE
docker compose up -d --build && docker compose restart backup
```

What came into the database since that moment is gone. [backup.md](backup.md#getting-the-database-back) says what is read again
from the files. `git checkout main` leads back to the newest version for the next update.

## Stopping and starting

```sh
docker compose stop             # ends every program within seconds; all data stays
docker compose up -d            # starts again where it stopped
```

`docker compose down` keeps the data too. `docker compose down -v` deletes the database and the kept files, but not the copies.
To get them back, restore before the next start: [backup.md](backup.md#getting-the-database-back).

## Recovery

- **A program crashes**: Docker starts it again by itself. `docker compose ps` shows how long each has been running.
- **The server restarts**: all containers start again with Docker.
- **The database is lost, or the whole server**: [backup.md](backup.md#getting-the-database-back).

Who to call when a line, a share or the server itself fails is to be filled in by the owner on the server. Names and phone
numbers do not belong in this public repository.
