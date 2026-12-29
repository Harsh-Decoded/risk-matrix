# Copies of the database, and getting it back

The container `backup` copies the database by itself: every change as it happens, and everything once a night at 02:00. A
night that was missed is made up for as soon as the container runs again. Seven full copies are kept, with the changes that
belong to them. The kept files, which are margin files and downloads, are copied too. One that intake deletes after its 90
days stays in the copies for as long as one of the seven needs it.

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
| `… copies of another database stay in … until somebody deletes them` | The folders that the line names do not belong to the present database. They do not count among the seven. There are two cases. The present database was made new, and the folders are of the one before: if something is missing now, get that one back, see below. Or the old database came back after a start by mistake, and the folders are of the empty one that was there for a short time. When nobody needs them, delete exactly the folders that the line names, and no other. |
| `the newest copy is too old` | It is older than 26 hours. `docker compose logs backup` says why. |
| `what has changed since is not being copied` | The container does not run, or cannot write. After a restore only the nights are safe until it runs again. |
| `no copy could be made: …`, `the folder of the copies cannot be written: …`, `… cannot be read: …` | With the reason. It is tried again every ten minutes. |
| `the folder of the copies is not in order: …` | The copy itself is good. Something after it failed, and is tried again every ten minutes. `Permission denied` comes after a folder that belongs to somebody else, for example one that was put back by hand: `chown -R 999:999` helps. Until then no old copy is deleted. |
| `… kept files are gone on this server and stand in the copies only, such as …` | They were lost here, because nothing deletes them so early. Put them back while everything runs: `docker compose run --rm restore files`. If somebody deleted one on purpose, delete it below `files` in the folder of the copies too. |
| `Test of the backup … failed`, `cannot be restored`, `is not complete` | Do not rely on the newest copy. Look at the logs, and run `docker compose restart backup` after the cause is gone, which repeats the test. Otherwise it is repeated after the next nightly copy. |
| `… there is no room: …` | The test unpacks a second database onto the disk of this server and leaves a twentieth of it free. Make room. |

If the container stands still for long, the database keeps up to 4 GB of changes for it. After that it lets them go, so that
its own disk never fills up. The backup then begins a new series with a full copy. It does the same when `APP_BACKUP_DIR` was
another folder for a while, or belongs to another database.

## Getting the database back

In `infra/`:

```sh
docker compose stop
docker compose run --rm restore                       # as it was at the last change
docker compose run --rm restore "2026-12-29 14:30"    # or as it was at a moment, in India time
docker compose up -d
```

- **Restore first, and start after it.** Whoever starts everything after a loss gets a new, empty database. Nothing is lost by
  that: the copies of the old one stay. The restore then says that there are copies of two databases, and gives the command
  for each. Take the older one.
- A time is written exactly as above, with the year first. One that is still to come is refused, because it would bring back
  all changes, also the mistake.
- The present database is set aside and not deleted. The command says where it is. Delete it when all is well.
- When something goes wrong, the command says what, and the present database stays in use. A damaged copy is left out, and the
  one before it is taken with all changes since.
- If it was the wrong moment, run the command again with another time. The copies from before are still there.
- After going back to a moment **of today**, trades that the order systems had written since are read again from their files.
  What people changed on the pages since then is gone.
- After going back to a moment **of an earlier day**, load the days between before the last line, the oldest first, as in
  [After a day without the server](loading-a-day.md#after-a-day-without-the-server). The trades of the last three trading days
  are then read again from the files of the order systems, when these have the day in their names. Older days stay without
  trades. Their results are marked, and they and the sums of the month and the year are not to be relied on, so go back that far
  only when nothing else helps.
- On a **new server**: do the steps of [server.md](server.md), put the saved folder `infra/` in place, connect the share with
  the copies, and run the same command before the first `docker compose up -d`.
- The kept files that are missing on this server come back with the database. One that cannot be read is named, and the others
  come back. Try it again at any time with `docker compose run --rm restore files`.

Try it once a year on another machine, with a copy of the folder. Only then do you know that people can do it too.
