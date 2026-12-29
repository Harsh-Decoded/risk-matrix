#!/usr/bin/env bash
# Tries the rules of the backup that take weeks to happen by themselves, on containers of its own.
# Needs Docker and the image app:local. Leaves nothing behind. Takes about a minute. scripts/smoke.sh has the plain case:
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

compose() { docker compose -p smoke-backup --env-file "$work/env" -f infra/compose.yaml "$@"; }
# In the folder of the copies, as the user that they belong to.
in_backups() { docker run --rm -u postgres -v "$work/backups:/backups" --entrypoint bash postgres:18.7-trixie -c "cd /backups; $1"; }
sql() { compose exec -T -e PGPASSWORD="$(cat "$work/db_owner_password")" db psql -U app_owner -d app -AtqX -v ON_ERROR_STOP=1 -c "$1"; }

finish() {
    code=$?
    if [ "$code" -ne 0 ]; then
        echo "--- FAILED"
        compose logs --tail 15 backup || true
        in_backups 'find . -maxdepth 2 | sort' || true
    fi
    compose --profile restore down -v --timeout 20 >/dev/null 2>&1 || true
    in_backups 'find . -mindepth 1 -delete' || true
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
start() { compose up -d --no-build "$@" >/dev/null 2>&1; }

step "r30 the first copy is made and tried at once"
start backup
expect 1 "$(runs backup)"
expect 1 "$(runs restore_test)"

step "r30 seven copies are kept, and the changes that they need"
compose stop backup >/dev/null 2>&1
# the copy becomes one of last night, and gets eight older ones beside it
in_backups 'cd 20*; cp=$(ls -d 20*); for n in 1 2 3 4 5 6 7 8; do cp -r $cp 2026-01-0${n}_020000; done; mv $cp 2026-01-09_020000'
sql "SELECT pg_switch_wal()" >/dev/null
start backup
expect 2 "$(runs backup)"
[ "$(in_backups 'ls -d 20*/20* | wc -l')" -eq 7 ] || { echo "not seven copies"; exit 1; }
in_backups 'ls 20*/2026-01-04_020000 >/dev/null && ! ls 20*/2026-01-03_020000 2>/dev/null && ls 20*/changes/*.gz >/dev/null'
expect 1 "$(runs restore_test)"

step "r31 a copy is tried again after a week"
sql "UPDATE day_cycle.run SET started_at = started_at - interval '7 days' WHERE job = 'restore_test'"
compose stop backup >/dev/null 2>&1
in_backups 'cd 20*; mv $(ls -d 20* | tail -1) 2026-01-10_020000'
start backup
expect 2 "$(runs restore_test)"

step "changes that nobody copied begin a new series with a full copy"
compose stop backup >/dev/null 2>&1
sql "SELECT pg_drop_replication_slot('backup')" >/dev/null
start backup
expect 4 "$(runs backup)"
[ "$(in_backups 'ls -d 20* | wc -l')" -eq 2 ] || { echo "no second series"; exit 1; }

step "the database comes back as it was at a moment"
sql "CREATE TABLE public.before_it (n int)"
sleep 1
moment=$(sql "SELECT to_char(now(), 'YYYY-MM-DD HH24:MI:SS')")
sleep 2
sql "CREATE TABLE public.after_it (n int); DROP TABLE public.before_it"
compose stop >/dev/null 2>&1
text=$(compose run --rm restore "$moment" 2>&1) || { echo "$text"; exit 1; }
start db
expect "before_it" "SELECT string_agg(tablename, ',') FROM pg_tables WHERE tablename IN ('before_it', 'after_it')"

step "a damaged copy changes nothing"
compose stop >/dev/null 2>&1
in_backups 'for f in 20*/20*/base.tar.zst; do truncate -s 100000 $f; done'
if text=$(compose run --rm restore 2>/dev/null); then echo "should have failed: $text"; exit 1; fi
grep -q "the present database is as it was" <<<"$text" || { echo "no reason in: $text"; exit 1; }
start db
expect "before_it" "SELECT string_agg(tablename, ',') FROM pg_tables WHERE tablename IN ('before_it', 'after_it')"

step "done"
