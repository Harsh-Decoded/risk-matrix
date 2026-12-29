#!/usr/bin/env bash
# Tries the rules of the backup that take weeks to happen by themselves, on containers of its own.
# Needs Docker and the image app:local. Leaves nothing behind. Takes three minutes. scripts/smoke.sh has the plain case:
# a copy is made and tried, the database is lost and comes back.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
mkdir -p "$work/shares" "$work/settings" "$work/https"
touch "$work/nse_member" "$work/mcx_member"
mkdir -m 1777 "$work/backups"
for name in owner app backup; do od -An -N8 -tx1 /dev/urandom | tr -d ' \n' > "$work/db_${name}_password"; done
chmod 755 "$work"
cat > "$work/env" <<E2
APP_SECRETS_DIR=$work
APP_SHARES_DIR=$work/shares
APP_SETTINGS_DIR=$work/settings
APP_HTTPS_DIR=$work/https
APP_BACKUP_DIR=$work/backups
E2
grep -q ' / / .* shared:' /proc/self/mountinfo || echo "APP_SHARES_PROPAGATION=rprivate" >> "$work/env"

# The backup looks around every second here and tries again after two, or this would take hours.
cp -r infra/backup "$work/scripts"
sed -i 's/^readonly LOOK_EVERY=.*/readonly LOOK_EVERY=1/; s/^readonly TRY_AGAIN_AFTER=.*/readonly TRY_AGAIN_AFTER=2/' "$work/scripts/backup.sh"
printf 'services: { backup: { volumes: ["%s:/scripts:ro"] } }\n' "$work/scripts" > "$work/shorter.yaml"

# With a limit, because a restore that hangs is a fault and must not hang this script.
compose() { timeout --foreground 120 docker compose -p smoke-backup --env-file "$work/env" -f infra/compose.yaml -f "$work/shorter.yaml" "$@"; }
# In the folder of the copies, as the user that they belong to.
in_backups() { docker run --rm -u postgres -v "$work/backups:/backups" --entrypoint bash postgres:18.7-trixie -c "cd /backups; $1"; }
# Beside the kept files, as root.
in_files() { docker run --rm -v smoke-backup_files:/files --entrypoint bash postgres:18.7-trixie -c "cd /files; $1"; }
sql() { compose exec -T -e PGPASSWORD="$(cat "$work/db_owner_password")" db psql -U app_owner -d app -AtqX -v ON_ERROR_STOP=1 -c "$1"; }

finish() {
    code=$?
    if [ "$code" -ne 0 ]; then
        echo "--- FAILED"
        compose logs --tail 15 backup || true
        in_backups 'find . -maxdepth 2 | sort' || true
    fi
    chmod 1777 "$work/backups"
    # also a restore that hangs, which compose leaves alone
    docker ps -aq --filter name=smoke-backup- | xargs -r docker rm -f >/dev/null 2>&1 || true
    compose --profile restore down -v --timeout 20 >/dev/null 2>&1 || true
    in_backups 'chmod -Rf u+rwX ./*; find . -mindepth 1 -delete' || true
    rm -r -- "${work:?}"
    exit "$code"
}
trap finish EXIT

step() { printf '%3ds  %s\n' "$SECONDS" "$1"; }

# Asks the database until the answer is this one, or gives up.
expect() {
    local wanted=$1 query=$2 answer=""
    for _ in $(seq 60); do
        answer=$(sql "$query" 2>&1 || true)
        [ "$answer" != "$wanted" ] || return 0
        sleep 0.5
    done
    printf 'not %s but %s: %s\n' "$wanted" "$answer" "$query"
    return 1
}
runs() { echo "SELECT count(*) FROM day_cycle.run WHERE job = '$1' AND result <> 'failed'"; }
# What the status page takes for the present state of a job: its result, and whether its text has these words.
newest() { echo "SELECT result <> 'failed', summary LIKE '%$2%' FROM day_cycle.run WHERE job = '$1' ORDER BY id DESC LIMIT 1"; }
readonly TABLES="SELECT string_agg(tablename, ',' ORDER BY tablename) FROM pg_tables WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'"
readonly FOLLOWS="SELECT active FROM pg_replication_slots WHERE slot_name = 'backup'"
# The command must fail and say why.
refuses() {
    local reason=$1 text
    shift
    if text=$("$@" 2>&1); then echo "should have failed: $*: $text"; return 1; fi
    grep -q "$reason" <<<"$text" || { printf 'failed without saying "%s":\n%s\n' "$reason" "$text"; return 1; }
}
# turn FILE POSITION, inside a container: one bit gets the other value, and with the same words its old one.
readonly TURN='turn() { printf "\\x$(printf %x $(($(od -An -tu1 -j $2 -N 1 $1) ^ 1)))" | dd of=$1 bs=1 seek=$2 conv=notrunc status=none; }'
copies() { in_backups 'ls -d 20*/20* | wc -l'; }
# Writes a kept file and waits until it is among the copies, which is the last thing that a look at everything does.
is_copied() {
    in_files "echo $1 > downloads/2026-09-01/$1.zip"
    in_backups "until [ -e files/downloads/2026-09-01/$1.zip ]; do [ \$((n++)) -lt 200 ] || exit 1; sleep 0.1; done" ||
        { echo "a kept file that comes between two copies is not copied"; return 1; }
}
series_count() { in_backups 'ls -d 20* | wc -l'; }
# The present moment, more than a second away from everything before and after it.
now() { sleep 2; sql "SELECT to_char(now(), 'YYYY-MM-DD HH24:MI:SS')"; sleep 1; }
# The commands that a restore offers, one in a line.
offered() { grep 'run --rm restore "' <<<"$1" | cut -d'"' -f2; }
restore() { text=$(compose run --rm "$@" 2>&1) || { echo "$text"; return 1; }; }
start() { compose up -d --no-build "$@" >/dev/null 2>&1; }

step "r30 the first copy is made and tried at once"
start backup
expect 1 "$(runs backup)"
expect 1 "$(runs restore_test)"
expect t "SELECT summary ~ 'its [1-9][0-9]* lines were read' FROM day_cycle.run WHERE job = 'restore_test'"

step "e5 a folder of the copies that cannot be written is a fault, and it goes on by itself when it can"
chmod 555 "$work/backups"
compose restart backup >/dev/null 2>&1
expect "f|t" "$(newest backup "cannot be written")"
expect f "$FOLLOWS"
chmod 1777 "$work/backups"
expect t "$FOLLOWS"
expect "t|t" "$(newest backup "1 copies are kept")"
[ "$(copies)" -eq 1 ] || { echo "another full copy was made"; exit 1; }

step "r30 a file that cannot be copied holds up neither the entry of the copy nor the test of it"
compose stop backup >/dev/null 2>&1
sql "DELETE FROM day_cycle.run"
today=$(TZ=Asia/Kolkata date +%F)
in_files "mkdir -p downloads/2026-09-01 margin/$today && echo losses > margin/$today/1234.gz && echo contracts > downloads/2026-09-01/SCRIP.zip"
in_files 'chmod 600 downloads/2026-09-01/SCRIP.zip'
# what intake notes for itself and deletes when it is over
in_files 'echo refused > downloads/.refused-nse'
in_backups 'cd 20*; mv 20* 2026-01-01_020000'
start backup
expect "f|t" "$(newest backup "SCRIP.zip")"
expect 1 "$(runs backup)"
expect 1 "$(runs restore_test)"
in_files 'chmod 644 downloads/2026-09-01/SCRIP.zip'
expect "t|t" "$(newest backup "2 copies are kept")"
in_backups 'grep -q contracts files/downloads/2026-09-01/SCRIP.zip'
if in_backups 'ls files/downloads/.refused-nse' 2>/dev/null; then echo "a note of intake counts as a kept file"; exit 1; fi
is_copied LATE
[ "$(copies)" -eq 2 ] || { echo "another full copy was made"; exit 1; }

step "r30 seven copies are kept, and the changes that they need"
compose stop backup >/dev/null 2>&1
# the copy becomes one of last night, and gets eight older ones beside it
in_backups 'cd 20*; rm -r 2026-01-01*; cp=$(ls -d 20*); for n in 1 2 3 4 5 6 7 8; do cp -r $cp 2026-01-0${n}_020000; done; mv $cp 2026-01-09_020000'
sql "SELECT pg_switch_wal()" >/dev/null
# a kept file that a stop has cut off in the copies, two that were deleted here on other days, and a copy of another database
in_backups 'echo cut > files/downloads/2026-09-01/SCRIP.zip'
in_backups 'for n in 3 5; do mkdir -p files-before/2026-01-0${n}_020100/downloads; done'
in_backups 'other=2025-12-01_020000; mkdir -p $other/changes; cp -r 20*/2026-01-09* $other/2026-01-03_030000; echo 5 > $other/database'
start backup
expect 3 "$(runs backup)"
expect "t|t" "$(newest backup "7 copies are kept; 1 copies of another database stay in 2025-12-01_020000 until somebody deletes them")"
in_backups 'until grep -q contracts files/downloads/2026-09-01/SCRIP.zip || [ $((n++)) -gt 50 ]; do sleep 0.1; done; cat files/downloads/2026-09-01/SCRIP.zip' |
    grep -q contracts || { echo "a kept file stays cut off in the copies"; exit 1; }
in_backups 'ls -d 2025*/2026* files-before/2026-01-05* >/dev/null && ! ls -d files-before/2026-01-03* 2>/dev/null && rm -r 2025*'
[ "$(copies)" -eq 7 ] || { echo "not seven copies"; exit 1; }
in_backups 'ls 20*/2026-01-04_020000 >/dev/null && ! ls 20*/2026-01-03_020000 2>/dev/null && ls 20*/changes/*.gz >/dev/null'
expect 1 "$(runs restore_test)"

step "r30 copies that were made in between take the place of no night"
compose stop backup >/dev/null 2>&1
in_backups 'cd 20*; for c in 2026-01-0*; do n=$((n + 1)); mv $c $(date -d "$n days ago" +%F_%H%M%S); done
    for n in 1 2 3; do cp -r $(ls -d 20* | tail -1) $(date -d "$n hours ago" +%F_%H%M%S); done'
start backup
is_copied AFTER_TIDYING
[ "$(copies)" -eq 10 ] || { echo "not ten copies"; exit 1; }
compose stop backup >/dev/null 2>&1
in_backups 'cd 20*; newest=$(ls -d 20* | tail -1); for c in 20*; do [ $c = $newest ] || rm -r $c; done
    for n in 4 5 6 7 8 9; do cp -r $newest 2026-01-0${n}_020000; done'
start backup

step "r31 a copy is tried again after a week"
sql "UPDATE day_cycle.run SET started_at = started_at - interval '7 days' WHERE job = 'restore_test'"
compose stop backup >/dev/null 2>&1
in_backups 'cd 20*; mv $(ls -d 20* | tail -1) 2026-01-10_020000'
start backup
expect 2 "$(runs restore_test)"

step "r31 a test for which there is no room is not begun, and a restart of the backup repeats it"
sql "UPDATE day_cycle.run SET started_at = started_at - interval '7 days' WHERE job = 'restore_test'"
compose rm -sf backup >/dev/null 2>&1
docker volume rm smoke-backup_restore-test >/dev/null
docker volume create -o type=tmpfs -o device=tmpfs -o o=size=30m,uid=999,gid=999 \
    --label com.docker.compose.project=smoke-backup --label com.docker.compose.volume=restore-test \
    smoke-backup_restore-test >/dev/null
start backup
expect "f|t" "$(newest restore_test "there is no room")"
compose rm -sf backup >/dev/null 2>&1
docker volume rm smoke-backup_restore-test >/dev/null
start backup
expect "t|t" "$(newest restore_test "lines were read")"

step "r30 a folder that cannot be read holds up no copy, and has a fault with its name"
compose stop backup >/dev/null 2>&1
in_backups 'cd 20*; mv $(ls -d 20* | tail -1) 2026-01-11_020000; mkdir -m 0 ../2025-12-01_020000'
start backup
expect 5 "$(runs backup)"
expect "f|t" "$(newest backup "2025-12-01_020000%Permission denied")"
in_backups 'rmdir 2025-12-01_020000'
expect "t|t" "$(newest backup "7 copies are kept")"

step "r30 a copy that fails says why, and does not fill the folder with files that nobody packs"
compose stop backup >/dev/null 2>&1
in_backups 'cd 20*; mv $(ls -d 20* | tail -1) 2026-01-12_020000; chmod 555 .'
sql "CREATE TABLE public.x (n int); DROP TABLE public.x; SELECT pg_switch_wal()" >/dev/null
start backup
expect "f|t" "$(newest backup "no copy could be made%Permission denied")"
in_backups 'while ls 20*/changes/???????????????????????? >/dev/null 2>&1; do [ $((n++)) -lt 50 ] || exit 1; sleep 0.1; done' ||
    { echo "the files with changes are not packed"; exit 1; }
in_backups 'chmod 755 20*'
expect "t|t" "$(newest backup "7 copies are kept")"
printf '%s\n' "pg_basebackup: error: could not write: No space left on device" "pg_basebackup: removing data" |
    docker run --rm -i -v "$work/scripts:/scripts:ro" --entrypoint bash postgres:18.7-trixie \
        -c 'cat > /tmp/x; . /scripts/common.sh; reason /tmp/x' | grep -q "No space left" ||
    { echo "the last line is taken for the reason"; exit 1; }

step "a name is one that is seen, also while the clock of the server is at its beginning"
docker run --rm -v "$work/scripts:/scripts:ro" --entrypoint bash postgres:18.7-trixie -c '. /scripts/common.sh
    date() { if [ "$1" = -d ]; then command date "$@"; else command date -d "1970-01-01 00:00:10" "$@"; fi; }
    [[ $(name_now) = $NAMED_AFTER_A_TIME ]]' || { echo "it is not"; exit 1; }

step "r30 a file with changes for which there was no room is written again when there is some"
compose stop backup >/dev/null 2>&1
in_backups 'truncate -s 6144000 20*/changes/*.partial'
start backup
expect t "$FOLLOWS"

step "a series whose number of the database was lost goes on"
compose stop backup >/dev/null 2>&1
in_backups 'rm 20*/database'
start backup
expect t "$FOLLOWS"
[ "$(series_count)" -eq 1 ] || { echo "a new series was begun without a reason"; exit 1; }

step "changes that nobody copied begin a new series with a full copy"
compose stop backup >/dev/null 2>&1
sql "SELECT pg_drop_replication_slot('backup')" >/dev/null
made=$(sql "$(runs backup)")
start backup
expect $((made + 1)) "$(runs backup)"
[ "$(series_count)" -eq 2 ] || { echo "no second series"; exit 1; }

step "changes that cannot be added to those in the folder begin a new series too"
# While it runs, the folder is another one for a while, like that of a share that is not connected, and comes back.
in_backups 'mkdir away; mv 20* away'
expect $((made + 2)) "$(runs backup)"
sql "SELECT pg_switch_wal()" >/dev/null
sql "CREATE TABLE public.x (n int); SELECT pg_switch_wal()" >/dev/null
sql "DROP TABLE public.x; SELECT pg_switch_wal()" >/dev/null
sql "CHECKPOINT"
in_backups 'mkdir hidden; mv 20* hidden; mv away/* .; rmdir away'
expect $((made + 3)) "$(runs backup)"
expect t "$FOLLOWS"
in_backups 'rm -r hidden'
[ "$(series_count)" -eq 3 ] || { echo "no third series"; exit 1; }
# the same with the copies of another database, and a slot in this one
compose stop backup >/dev/null 2>&1
in_backups 'echo 5 > $(ls -d 20* | tail -1)/database'
start backup
expect $((made + 4)) "$(runs backup)"
[ "$(series_count)" -eq 4 ] || { echo "the copies of two databases are in one series"; exit 1; }
in_backups 'rm -r $(ls -d 20* | tail -2 | head -1)'
# and the same with a slot that has no place yet, which a stop right after it was made leaves behind
compose stop backup >/dev/null 2>&1
sql "SELECT pg_drop_replication_slot('backup'); SELECT pg_create_physical_replication_slot('backup')" >/dev/null
start backup
expect $((made + 5)) "$(runs backup)"
expect t "$FOLLOWS"
in_backups 'rm -r $(ls -d 20* | tail -2 | head -1)'

step "r30 names from a clock that was ahead hold nothing up"
compose stop backup >/dev/null 2>&1
in_backups 'last=$(ls -d 20* | tail -1); ahead=$(date -d "1 day" +%F_%H%M%S); mv $last/20* $last/$ahead; mv $last $ahead'
sql "UPDATE day_cycle.run SET started_at = started_at + interval '1 day', ended_at = ended_at + interval '1 day'
     WHERE id = (SELECT max(id) FROM day_cycle.run WHERE job = 'backup')"
sql "SELECT pg_drop_replication_slot('backup')" >/dev/null
start backup
# or it is this server's clock that is behind, and then the names are right
expect "f|t" "$(newest backup "the clock of this server is behind%still to come")"
expect t "$FOLLOWS"
in_backups '[[ $(ls -d 20* | tail -2 | head -1) > $(date -d "20 hours" +%F_%H%M%S) ]]' || { echo "the names were changed at once"; exit 1; }
sed -i 's/^readonly CLOCK_SETTLES_AFTER=.*/readonly CLOCK_SETTLES_AFTER=1/' "$work/scripts/backup.sh"
compose restart backup >/dev/null 2>&1
expect "t|t" "$(newest backup "copies are kept")"
expect 1 "SELECT count(*) FROM (SELECT ended_at <= now() AS is_over FROM day_cycle.run WHERE job = 'backup' ORDER BY id DESC LIMIT 1) WHERE is_over"
expect t "$FOLLOWS"
[ "$(series_count)" -eq 4 ] || { echo "no new series"; exit 1; }
in_backups 'ls $(ls -d 20* | tail -1)/20*/backup_manifest $(ls -d 20* | tail -1)/changes/*.partial >/dev/null
    [[ ! $(ls -d 20*/20* | sort -t/ -k2 | tail -1 | cut -d/ -f2) > $(date -d "6 hours" +%F_%H%M%S) ]]' ||
    { echo "a name is still to come, or the changes do not go into the newest series"; exit 1; }
in_backups 'rm -r $(ls -d 20* | tail -2 | head -1)'

step "the database comes back as it was at a moment"
sql "CREATE TABLE public.before_it (n int)"
sleep 1
moment=$(sql "SELECT to_char(now(), 'YYYY-MM-DD HH24:MI:SS')")
sleep 2
sql "CREATE TABLE public.after_it (n int); DROP TABLE public.before_it"
last_job=$(sql "SELECT to_char(max(ended_at), 'YYYY-MM-DD HH24:MI:SS') FROM day_cycle.run")
# whoever mistypes it hears so before everything is stopped
refuses "write files" compose run --rm restore file
compose stop >/dev/null 2>&1
refuses "without --user" compose run --rm --user postgres restore
# a standby that lets nobody in answers like a database that is starting
docker run -d --rm --name smoke-backup-starting -u postgres -v smoke-backup_db-socket:/var/run/postgresql postgres:18.7-trixie \
    bash -c 'initdb -D /tmp/data >/dev/null && touch /tmp/data/standby.signal && exec postgres -D /tmp/data -c hot_standby=off' >/dev/null
docker exec smoke-backup-starting bash -c 'until pg_isready -q; [ $? -eq 1 ]; do sleep 0.1; done'
refuses "the database is running or just starting" compose run --rm restore
docker stop smoke-backup-starting >/dev/null
refuses "is not a time" compose run --rm restore 2026-12-29
refuses "is not a time" compose run --rm restore "01/02/2026 14:30"
refuses "is still to come" compose run --rm restore "$(TZ=Asia/Kolkata date -d '1 year' '+%F %H:%M')"
# a wrong clock gave this one its name
in_backups 'cd $(ls -d 20* | tail -1); cp -r $(ls -d 20* | tail -1) 2025-01-01_020000'
refuses "this copy cannot be used: it was made after that time" compose run --rm restore "2025-01-02 14:30"
in_backups 'rm -r 20*/2025-01-01_020000'
# A clock that was ahead and was put right: here the changes after that moment say that they are from the day before. Those
# before it are older too, so every restore for a moment fails when they are taken for some that stand behind it.
yesterday=$(TZ=Asia/Kolkata date -d "1 day ago" +%F)
printf '#!/bin/sh\n/usr/lib/postgresql/18/bin/pg_waldump "$@" | sed "s/COMMIT 20[0-9-]*/COMMIT %s/"\n' "$yesterday" > "$work/pg_waldump"
chmod 755 "$work/pg_waldump"
refuses "Later still, the clock said $yesterday " compose run --rm -v "$work/pg_waldump:/usr/local/bin/pg_waldump:ro" restore "$moment"
restore -v "$work/pg_waldump:/usr/local/bin/pg_waldump:ro" restore "$moment" anyway
printf '#!/bin/sh\necho "$@" >> /backups/arguments\nexec /usr/bin/psql "$@"\n' > "$work/psql"
chmod 755 "$work/psql"
# shellcheck disable=SC2086 # the time without quotation marks counts as well
text=$(compose run --rm -v "$work/psql:/usr/local/bin/psql:ro" restore $moment 2>&1) || { echo "$text"; exit 1; }
grep -q "last job in it ended at $last_job" <<<"$text" || { echo "not $last_job in: $text"; exit 1; }
if in_backups 'cat arguments; rm arguments' | grep -F "$(cat "$work/db_owner_password")"; then echo "a password can be seen"; exit 1; fi
start db
expect "before_it" "$TABLES"

step "after a new start without the restore nothing is lost, and the empty database does not come back by mistake"
made=$(sql "$(runs backup)")
start backup
expect $((made + 1)) "$(runs backup)"
compose down -v --timeout 20 >/dev/null 2>&1
start backup
expect 1 "$(runs backup)"
kept_files='cat files/margin/*/1234.gz $(find . -name SCRIP.zip) | grep -c -e losses -e contracts'
[ "$(in_backups "$kept_files")" -eq 2 ] || { echo "the only copies of the kept files were deleted"; exit 1; }
expect "f|t" "$(newest backup "1 kept files are gone on this server")"
[ "$(in_backups "$kept_files")" -eq 2 ] || { echo "the only copies of the kept files were deleted"; exit 1; }
expect 1 "SELECT count(*) FROM day_cycle.run WHERE summary LIKE '%copies of another database%'"

step "r30 the changes are copied again at once after a restart of the database, also while another fault lasts"
sed -i 's/^readonly TRY_AGAIN_AFTER=.*/readonly TRY_AGAIN_AFTER=600/' "$work/scripts/backup.sh"
faults="SELECT count(*) FROM day_cycle.run WHERE job = 'backup' AND result = 'failed'"
before=$(sql "$faults")
compose restart backup >/dev/null 2>&1
expect $((before + 1)) "$faults"
compose restart db >/dev/null 2>&1
expect t "$FOLLOWS"
# when they cannot be copied, every look tries it again, and the log says it once
in_backups 'chmod 555 $(ls -d 20* | tail -1)/changes'
sql "SELECT pg_switch_wal()" >/dev/null
expect f "$FOLLOWS"
sleep 3
# and a series that begins now gets its full copy at once, because its changes are worth nothing without
made=$(sql "$(runs backup)")
until sql "SELECT pg_drop_replication_slot('backup')" >/dev/null 2>&1; do sleep 0.2; done
expect $((made + 1)) "$(runs backup)"
expect t "$FOLLOWS"
in_backups 'chmod 755 20*/changes'
times=$(compose logs backup | grep "backup.interrupted" | grep -c "Permission denied")
[ "$times" -eq 1 ] || { echo "the log says the same fault $times times"; exit 1; }
sed -i 's/^readonly TRY_AGAIN_AFTER=.*/readonly TRY_AGAIN_AFTER=2/' "$work/scripts/backup.sh"

step "the old database comes back although an empty one was started, and the kept files with it"
compose stop >/dev/null 2>&1
started_by_mistake=$(in_backups 'ls -d 20* | tail -2 | paste -sd " " | sed "s/ /, /"')
# and another one after it
in_backups 'last=$(ls -d 20* | tail -1); cp -r $last $(date -d "1 day" +%F_%H%M%S); echo 6 > $(ls -d 20* | tail -1)/database'
if text=$(compose run --rm restore 2>/dev/null); then echo "should have failed: $text"; exit 1; fi
[ "$(offered "$text" | wc -l)" -eq 3 ] || { echo "not three databases in: $text"; exit 1; }
in_backups 'rm -r $(ls -d 20* | tail -1)'
# a time at which the empty one ran is not answered with the old one, also when its first copy was not ready
began=${started_by_mistake%%,*}
in_backups "mkdir away; mv $began/20* away"
refuses "at that time another database was running" \
    compose run --rm restore "${began:0:10} ${began:11:2}:${began:13:2}:${began:15:2}"
in_backups "mv away/* $began; rmdir away"
docker run --rm -v smoke-backup_db-data:/data --entrypoint mkdir postgres:18.7-trixie -p /data/18/restored-2026-01-01_000000
restore restore "$(offered "$text" | head -1)"
docker run --rm -v smoke-backup_db-data:/data --entrypoint ls postgres:18.7-trixie /data/18 | grep restored- &&
    { echo "what a restore has left behind stays"; exit 1; }
start db
expect "before_it" "$TABLES"
kept_files='cat margin/*/1234.gz downloads/2026-09-01/SCRIP.zip | grep -c -e losses -e contracts'
in_files "$kept_files" | grep -qx 2 || { echo "the kept files are not back"; exit 1; }
# one that cannot be read holds up no other, and an older one with its name does not take its place
in_files 'rm -r margin downloads'
in_backups "mkdir -p files-before/2026-01-01_020000/margin/$today && echo older > files-before/2026-01-01_020000/margin/$today/1234.gz"
cat > "$work/cp" <<'E2'
#!/bin/sh
case "$*" in
    */backups/files/margin*) echo "cp: cannot read $2" >&2; exit 1 ;;
    # intake writes the same file in this moment
    *LATE.zip*) setpriv --reuid 10001 --clear-groups sh -c 'echo newer > /files/downloads/2026-09-01/LATE.zip' || exit 1 ;;
    */changes/*) echo "cp: error writing '$2': No space left on device" >&2; exit 1 ;;
esac
exec /usr/bin/cp "$@"
E2
chmod 755 "$work/cp"
refuses "not all kept files could be put back" compose run --rm -v "$work/cp:/usr/local/bin/cp:ro" restore files
in_files 'cat downloads/2026-09-01/SCRIP.zip' | grep -qx contracts || { echo "one file has held up the others"; exit 1; }
if in_files 'cat margin/*/1234.gz' 2>/dev/null; then echo "an older file has taken the place of a newer one"; exit 1; fi
[ "$(in_files 'find . ! -uid 10001')" = "" ] || { echo "intake cannot write beside what came back"; exit 1; }
in_files 'cat downloads/2026-09-01/LATE.zip' | grep -qx newer || { echo "an older file was written over a newer one"; exit 1; }
docker run -d --rm --name smoke-backup-holding -v smoke-backup_files:/files --entrypoint flock postgres:18.7-trixie /files sleep 60 >/dev/null
refuses "another restore is still running" compose run --rm restore files
docker rm -f smoke-backup-holding >/dev/null
in_backups 'mv files away'
refuses "has no kept files. Is its share connected" compose run --rm restore files
in_backups 'mv away files'
compose run --rm restore files >/dev/null 2>&1
in_files "$kept_files" | grep -qx 2 || { echo "the kept files alone are not back"; exit 1; }

step "when the newest copies are damaged, the one before them and the changes since give the same"
made=$(sql "$(runs backup)")
start backup
expect $((made + 1)) "$(runs backup)"
# here the copies of the other database are the later ones
expect "t|t" "$(newest backup "; 2 copies of another database stay in $started_by_mistake until somebody deletes them")"
compose stop backup >/dev/null 2>&1
in_backups 'cd $(ls -d 20* | tail -1); mv 20* 2026-01-11_020000'
start backup
expect $((made + 2)) "$(runs backup)"
sql "CREATE TABLE public.last (n int)"
compose stop >/dev/null 2>&1
# one is cut off, and in the newest a bit is turned that only its list of contents shows
in_backups 'cd $(ls -d 20* | tail -1); cp -r 2026-01-11_020000 2026-01-12_020000; truncate -s 100000 2026-01-12_020000/base.tar.zst'
in_backups "$TURN"'; cd $(ls -d 20*/20* | tail -1); at=$(($(stat -c %s base.tar.zst) / 2)); turn base.tar.zst $at
    until zstd -tq base.tar.zst 2>/dev/null && ! pg_verifybackup --no-parse-wal . >/dev/null 2>&1; do
        turn base.tar.zst $at; at=$((at + 1000)); turn base.tar.zst $at
    done'
# and there was no room for all of the file that was being written
in_backups 'truncate -s 6144000 $(ls -d 20* | tail -1)/changes/*.partial'
restore restore
[ "$(grep -c "this copy cannot be used" <<<"$text")" -eq 2 ] || { echo "not two damaged copies in: $text"; exit 1; }
start db
expect "before_it,last" "$TABLES"

step "a restored database that starts and answers no question is not waited for"
made=$(sql "$(runs backup)")
start backup
expect $((made + 1)) "$(runs backup)"
lets_in() { compose exec -T -e PGPASSWORD="$(cat "$work/db_owner_password")" db psql -U app_owner -d postgres -qXc "ALTER DATABASE app ALLOW_CONNECTIONS $1"; }
lets_in false
compose stop >/dev/null 2>&1
refuses 'this copy cannot be used: .*database "app" is not currently accepting connections' compose run --rm restore
start db
until lets_in true >/dev/null 2>&1; do sleep 0.2; done
expect "before_it,last" "$TABLES"

step "a gap or a turned bit in the changes is not taken for their end"
start backup
expect t "$FOLLOWS"
sql "CREATE TABLE public.more (n int)"
moment=$(now)
# a moment is reached when something later is found
sql "CREATE TABLE public.x (n int); DROP TABLE public.x" >/dev/null
for _ in 1 2 3; do sql "CREATE TABLE public.x (n int); DROP TABLE public.x; SELECT pg_switch_wal()" >/dev/null; done
compose stop >/dev/null 2>&1
# in the last whole file, and in the one before it
for at in 1 2; do
    turned="$TURN; cd \$(ls -d 20* | tail -1)/changes; turn \$(ls ???????????????????????? | tail -$at | head -1) 500"
    in_backups "$turned"
    refuses "a file with changes is missing or damaged" compose run --rm restore
    in_backups "$turned"
done
refuses "No space left on device.*present database is as it was" compose run --rm -v "$work/cp:/usr/local/bin/cp:ro" restore
in_backups 'chmod 0 $(ls -d 20* | tail -1)/changes'
refuses "Permission denied" compose run --rm restore
in_backups 'chmod 755 $(ls -d 20* | tail -1)/changes; rm $(ls 20*/changes/???????????????????????? | tail -2 | head -1)'
refuses "a file with changes is missing or damaged" compose run --rm restore
# what does not need it can still be had, and it says that it could not look into all of them
in_backups 'truncate -s 1000 $(ls 20*/changes/???????????????????????? | tail -1)'
restore restore "$moment"
[[ $text == *"cannot be seen in all changes"* ]] || { echo "nobody hears of a file that cannot be read: $text"; exit 1; }
start db
expect "before_it,last,more" "$TABLES"

step "a moment that nobody copied is not answered with an older state"
made=$(sql "$(runs backup)")
start backup
expect $((made + 1)) "$(runs backup)"
sql "CREATE TABLE public.since (n int)"
sql "SELECT pg_switch_wal()" >/dev/null
expect t "SELECT restart_lsn >= pg_current_wal_lsn() FROM pg_replication_slots"
compose stop backup >/dev/null 2>&1
sql "SELECT pg_drop_replication_slot('backup'); CREATE TABLE public.not_copied (n int)" >/dev/null
moment=$(now)
start backup
expect $((made + 2)) "$(runs backup)"
compose stop >/dev/null 2>&1
if text=$(compose run --rm restore "$moment" 2>&1); then echo "should have failed: $text"; exit 1; fi
[ "$(offered "$text" | wc -l)" -eq 2 ] || { echo "not two moments in: $text"; exit 1; }
restore restore "$(offered "$text" | head -1)"
start db
expect "before_it,last,more,since" "$TABLES"
compose stop >/dev/null 2>&1
restore restore "$(offered "$text" | tail -1)"
start db
expect "before_it,last,more,not_copied,since" "$TABLES"
# when nothing was changed after a copy, it can still be had with the command that is given
compose stop >/dev/null 2>&1
in_backups "cd \$(ls -d 20* | tail -2 | head -1); mv \$(ls -d 20* | tail -1) $(date -d "$moment 2 seconds ago" +%F_%H%M%S)"
if text=$(compose run --rm restore "$moment" 2>&1); then echo "should have failed: $text"; exit 1; fi
restore restore "$(offered "$text" | head -1)"
start db
expect "before_it,last,more,since" "$TABLES"
# one that got its name from another clock than its changes is not offered, because it does not take that time
compose stop >/dev/null 2>&1
in_backups "cd \$(ls -d 20* | tail -1); mv 20* $(date -d "$moment 1 second" +%F_%H%M%S)"
if text=$(compose run --rm restore "$moment" 2>&1); then echo "should have failed: $text"; exit 1; fi
[[ $(offered "$text" | wc -l) -eq 1 && $text == *"together with everything since"* ]] ||
    { echo "a copy is offered that cannot be taken: $text"; exit 1; }
# After many changes, only the first of two tries says when the last of them was made.
docker run --rm -i -v "$work/scripts:/scripts:ro" --entrypoint bash postgres:18.7-trixie <<'E2' || { echo "the time of the last change is lost"; exit 1; }
. /scripts/common.sh
scratch=/tmp
postgres() { echo "$says"; }
says="LOG:  last completed transaction was at log time 2026-12-29 14:30:00+05:30"
replay changes "2026-12-29 15:00"
says="LOG:  redo is not required"
replay changes ""
[ "$(last_change)" = "2026-12-29 14:30:00+05:30" ]
E2
# the same when the server was lost before the first copy of a series was ready
compose stop >/dev/null 2>&1
in_backups 'last=$(ls -d 20* | tail -1); new=$(date -d "1 day" +%F_%H%M%S); mkdir -p $new/changes; cp $last/database $new'
refuses "the first full copy for it was not ready" compose run --rm restore
in_backups 'rm -r $(ls -d 20* | tail -1)'

step "a copy whose last file with changes was only begun is good"
in_backups 'cd $(ls -d 20* | tail -1); f=$(tar -tf 20*/pg_wal.tar | grep -m 1 -xE "[0-9A-F]{24}"); rm changes/*; truncate -s 16M changes/$f.partial'
restore restore
start db
expect "before_it,last,more,not_copied,since" "$TABLES"

step "a damaged copy changes nothing"
compose stop >/dev/null 2>&1
in_backups 'for f in 20*/20*/base.tar.zst; do truncate -s 100000 $f; done'
refuses "An older state can still be tried" compose run --rm restore
start db
expect "before_it,last,more,not_copied,since" "$TABLES"

step "done"
