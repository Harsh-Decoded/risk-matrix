# Copies the database for as long as it runs: every change as it happens, and everything once a night. Once a week it
# starts the newest copy beside the database and reads all of it. What it did stands in day_cycle.run, from where the
# status page takes it.
set -uo pipefail
. "$(dirname "$0")/common.sh"

readonly SLOT=backup
readonly KEEP=7
readonly HOUR=02:00
readonly LOOK_EVERY=5
readonly TRY_AGAIN_AFTER=600
# The weekly test unpacks a second database onto the disk of the running one, which must not get full from it.
readonly PERCENT_LEFT_BY_A_TEST=5

export PGHOST=/var/run/postgresql PGUSER=app_backup PGDATABASE=app PGCONNECT_TIMEOUT=5
PGPASSWORD=$(cat /run/secrets/db_backup_password)
export PGPASSWORD

receiver=""
last_problem=""
not_before=0
# the newest copy with which the folder of the copies was put in order, and the newest that was looked at for a test
settled=""
tried=""

ask() { psql -AtqX -v ON_ERROR_STOP=1 "$@"; }

stop() {
    log INFO program.stopped "stopped"
    # shellcheck disable=SC2046
    kill $(jobs -p) 2>/dev/null
    wait
    exit 0
}
trap stop TERM INT

# note JOB STARTED RESULT SUMMARY: a row for the status page. Gives its number.
note() {
    ask -v job="$1" -v started="$2" -v result="$3" -v summary="$4" <<'SQL'
INSERT INTO day_cycle.run (job, started_at, ended_at, result, summary)
VALUES (:'job'::day_cycle.job, :'started', now(), :'result'::day_cycle.run_result, :'summary') RETURNING id;
SQL
}

# failed JOB STARTED EVENT WHAT: the same problem again and again gets one row only.
failed() {
    local problem
    problem="$4: $(tail -1 "$said" | tail -c 400)"
    log ERROR "$3" "$problem"
    if [ "$problem" != "$last_problem" ] && note "$1" "$2" failed "$problem" > /dev/null; then
        last_problem=$problem
    fi
}

seconds_since() { echo $(($(date +%s) - $(date -d "$1" +%s))); }

# Keeps the changes coming. The database holds back what has not been copied, up to the limit in compose.yaml.
follow() {
    local state now
    [ -z "$receiver" ] || ! kill -0 "$receiver" 2>/dev/null || return 0
    if [ -n "$receiver" ]; then
        log WARN backup.interrupted "the changes were not copied for a moment: $(tail -1 /tmp/receiver)"
        receiver=""
    fi
    state=$(ask -c "SELECT wal_status FROM pg_catalog.pg_replication_slots WHERE slot_name = '$SLOT'" 2>/dev/null) || return 1
    now=$(series | tail -1)
    if [ -n "$state" ] && { [ "$state" = lost ] || [ -z "$now" ]; }; then
        log WARN backup.gap "changes are missing, so a new series begins with a full copy"
        quietly pg_receivewal --drop-slot --slot=$SLOT || return 1
        state=""
    fi
    if [ -z "$state" ]; then
        now=$(name_now)
        mkdir -p "/backups/$now/changes" && quietly pg_receivewal --create-slot --slot=$SLOT || return 1
    fi
    pg_receivewal --directory="/backups/$now/changes" --slot=$SLOT --synchronous --no-loop --no-password \
        > /tmp/receiver 2>&1 &
    receiver=$!
}

is_copy_due() {
    local newest due
    newest=$(copies | grep "^$(series | tail -1)/" | tail -1)
    [ -n "$newest" ] || return 0
    due=$(date -d "today $HOUR" +%s)
    [ "$(date +%s)" -ge "$due" ] || due=$((due - 86400))
    [ "$(date -d "$(time_of "$newest")" +%s)" -lt "$due" ]
}

# The first file with changes that a copy needs, from the list of its contents.
first_needed() {
    local range='.*"Timeline": \([0-9]*\), "Start-LSN": "\([0-9A-F]*\)/\([0-9A-F]*\)".*' timeline high low
    read -r timeline high low < <(sed -n "s|$range|\1 \2 \3|p" "/backups/$1/backup_manifest" | head -1)
    [ -n "${low:-}" ] && printf '%08X%08X%08X' "$timeline" "0x$high" $((0x$low >> 24))
}

# Deletes what is older than the copies that are kept, and packs the rest.
tidy() {
    local one oldest file
    copies | head -n -$KEEP | while read -r one; do rm -rf -- "/backups/${one:?}"; done
    series | head -n -1 | while read -r one; do
        [ -n "$(copies | grep "^$one/")" ] || rm -rf -- "/backups/${one:?}"
    done
    for one in $(series); do
        oldest=$(copies | grep "^$one/" | head -1)
        file=$(first_needed "$oldest") || { echo "the list of contents of $oldest cannot be read"; return 1; }
        pg_archivecleanup -x .gz "/backups/$one/changes" "$file" || return 1
        for file in "/backups/$one"/changes/????????????????????????; do
            [ ! -f "$file" ] || gzip -1 -f "$file" || return 1
        done
    done
}

# The kept margin files are not in the database, and its rows name them.
copy_files() {
    local file
    mkdir -p /backups/files && cp -ru --preserve=timestamps /files/. /backups/files/ || return 1
    (cd /backups/files && find . -type f -print0) | while IFS= read -r -d '' file; do
        [ -e "/files/$file" ] || rm -f -- "/backups/files/${file:?}"
    done
}

is_on_this_server() {
    case $(stat -f -c %T /backups) in
        nfs* | smb* | cifs | ceph) return 1 ;;
    esac
}

copy() {
    local started current name target
    started=$(date -Iseconds)
    current=$(series | tail -1)
    # what a stop has left behind
    rm -rf -- "/backups/${current:?}/unfinished"
    target=/backups/$current/unfinished
    if ! quietly pg_basebackup --pgdata="$target" --format=tar --compress=client-zstd:3 --wal-method=stream \
        --checkpoint=fast --no-password; then
        failed backup "$started" backup.failed "no copy could be made"
        return 1
    fi
    # the changes cannot be checked inside a packed copy; the weekly test replays them
    if ! quietly pg_verifybackup --no-parse-wal "$target"; then
        failed backup "$started" backup.failed "the copy differs from the database"
        return 1
    fi
    name=$current/$(name_now)
    if ! quietly mv "$target" "/backups/$name"; then
        failed backup "$started" backup.failed "a copy was made, but not put in place"
        return 1
    fi
    log INFO backup.made "a full copy was made in $(seconds_since "$started") seconds"
    # when this fails, look_after makes up for it
    enter "$name" "$started"
}

# enter COPY [STARTED]: the row from which the status page takes how old the newest copy is.
enter() {
    local started=${2:-$(time_of "$1")} result=fine summary
    summary="$(du -sh "/backups/$1" | cut -f1)${2:+ in $(seconds_since "$2") seconds}, $(copies | tail -n $KEEP | wc -l) copies are kept"
    if is_on_this_server; then
        result=look
        summary+="; they are on this server and would be lost with it"
    fi
    note backup "$started" $result "$summary" > /dev/null || return 1
    last_problem=""
}

# Whether the newest row is a good one and about this copy. After a fault that is over it is not.
is_entered() {
    [ "$(ask -v copied="$(time_of "$1")" <<'SQL'
SELECT coalesce((SELECT result <> 'failed' AND ended_at >= :'copied' FROM day_cycle.run WHERE job = 'backup'
                 ORDER BY id DESC LIMIT 1), false)
SQL
    )" = t ]
}

# Half a day less than a week, so that it falls on the same night again.
is_test_due() {
    [ "$(ask -c "SELECT NOT EXISTS (SELECT FROM day_cycle.run WHERE job = 'restore_test' AND result = 'fine'
                 AND started_at > now() - interval '6 days 12 hours')")" = t ]
}

# Waits until everything that has happened so far is copied.
catch_up() {
    local target
    target=$(ask -c "SELECT pg_current_wal_lsn()") || return 1
    for _ in $(seq 60); do
        [ "$(ask -c "SELECT restart_lsn >= '$target' FROM pg_catalog.pg_replication_slots WHERE slot_name = '$SLOT'")" != t ] ||
            return 0
        sleep 1 &
        wait $!
    done
    echo "the changes were not copied within a minute" > "$said"
    return 1
}

# Reads every row of the restored copy, while the database checks every page. $entry is the newest row of the jobs and was
# written after the copy was made, so finding it shows that the changes since are there too.
read_restored() {
    set -o pipefail
    [ "$(in_scratch -c "SELECT count(*) FROM day_cycle.run WHERE id = $entry")" = 1 ] ||
        { echo "what happened after the copy is missing"; return 1; }
    pg_dump -h "$scratch" -U app_owner -d app --data-only | wc -l
}

test_restore() {
    local started newest result=0
    started=$(date -Iseconds)
    newest=$(copies | tail -1)
    recovered=""
    rm -rf -- /var/lib/postgresql/test
    entry=$(ask -c "SELECT max(id) FROM day_cycle.run" 2> "$said")
    if [ -z "$entry" ] || ! catch_up || ! has_room "$newest" /var/lib/postgresql $PERCENT_LEFT_BY_A_TEST ||
        ! recover "$newest" /var/lib/postgresql/test; then
        failed restore_test "$started" restore_test.failed "the newest copy cannot be restored"
        result=1
    elif ! quietly read_restored; then
        failed restore_test "$started" restore_test.failed "the restored copy is not complete"
        result=1
    fi
    stop_recovered
    rm -rf -- /var/lib/postgresql/test
    [ $result -eq 0 ] || return 1
    log INFO restore_test.passed "the newest copy was restored and read"
    note restore_test "$started" fine \
        "the newest copy was restored and its $(tail -1 "$said") lines were read, in $(seconds_since "$started") seconds" > /dev/null
}

put_in_order() {
    local problem=0
    tidy || problem=1
    copy_files || problem=1
    return $problem
}

# A new file each time, because the time of an old one can be set also where nothing can be written.
can_write() { rm -f /backups/can-be-written && echo yes > /backups/can-be-written; }

# One look at everything. Fails when something has to be tried again later. A fault in one thing does not hold up the next.
look_after() {
    local newest problem=0
    if ! quietly can_write; then
        failed backup "$(date -Iseconds)" backup.failed "the folder of the copies cannot be written"
        settled=""
        return 1
    fi
    # while the database is away, this fails and is tried again at once
    follow || return 0
    if is_copy_due; then copy || return 1; fi
    newest=$(copies | tail -1)
    if [ "$settled" != "$newest" ]; then
        if ! quietly put_in_order; then
            failed backup "$(date -Iseconds)" backup.failed "the folder of the copies is not in order"
            problem=1
        elif is_entered "$newest" || enter "$newest"; then
            settled=$newest
        fi
    fi
    # a test that failed is repeated with the next copy, or when somebody restarts this
    if [ "$tried" != "$newest" ]; then
        if is_test_due; then test_restore; fi
        tried=$newest
    fi
    return $problem
}

log INFO program.started "started"
while true; do
    if [ "$(date +%s)" -ge "$not_before" ]; then
        look_after || not_before=$(($(date +%s) + TRY_AGAIN_AFTER))
    fi
    sleep $LOOK_EVERY &
    wait $!
done
