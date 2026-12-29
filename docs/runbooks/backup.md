# Copies of the database, and getting it back

The container `backup` copies the database by itself: every change as it happens, and everything once a night at 02:00. A
night that was missed is made up for as soon as the container runs again. Seven full copies are kept, with the changes that
belong to them. The kept margin files are copied too.

Once a week, after the nightly copy, the newest copy is restored beside the database, brought up to the last change and read
completely. So a copy that cannot be used is noticed before somebody needs it.

## Setting it up

1. Connect a share of **another machine** on the server, for example with `mount.cifs`. The container writes as the user with
   the number 999, so mount it with `uid=999,gid=999,file_mode=0600,dir_mode=0700`. The copies hold all client data.
2. Write its path as `APP_BACKUP_DIR` into `infra/.env`, then `docker compose up -d backup` in `infra/`.
3. Keep a copy of the folder `infra/` itself in a safe place: `.env`, `settings`, `secrets` and `https` are not in the
   database. Make a new one when you change them.

Without step 2 the copies go to `infra/backups` on this server. That helps against mistakes and not against a lost server,
and the status page says so every day.

## What the status page says

The lines are in intake: `docker compose exec web app status intake`.

| It says | Meaning |
|---|---|
| `ok … copied at 02:00 on 29 Dec: 2.1G in 40 seconds, 7 copies are kept` | All is well. |
| `… they are on this server and would be lost with it` | Set `APP_BACKUP_DIR`, see above. |
| `the newest copy is too old` | It is older than 26 hours. `docker compose logs backup` says why. |
| `what has changed since is not being copied` | The container does not run, or cannot write. After a restore only the nights are safe until it runs again. |
| `no copy could be made: …` | With the reason. It is tried again every ten minutes. |
| `Test of the backup … failed`, `cannot be restored`, `is not complete` | Do not rely on the newest copy. Look at the logs, and run `docker compose restart backup` after the cause is gone. |

If the container stands still for long, the database keeps up to 4 GB of changes for it. After that it lets them go, so that
its own disk never fills up. The backup then begins a new series with a full copy.

## Getting the database back

In `infra/`:

```sh
docker compose stop
docker compose run --rm restore                       # as it was at the last change
docker compose run --rm restore "2026-12-29 14:30"    # or as it was at a moment, in India time
docker compose up -d
```

- The present database is set aside and not deleted. The command says where it is. Delete it when all is well.
- When something goes wrong, the command says what, and the present database stays in use.
- After going back to a moment, trades that the order systems had written since are read again from their files. What people
  changed on the pages since then is gone.
- On a **new server**: do the steps of [server.md](server.md), put the saved folder `infra/` in place, connect the share with
  the copies, and run the same command before the first `docker compose up -d`.

Try it once a year on another machine, with a copy of the folder. Only then do you know that people can do it too.
