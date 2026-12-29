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
# For so long nobody can tell whether the clock is wrong or the names of the copies are.
readonly CLOCK_SETTLES_AFTER=3600
# The weekly test unpacks a second database onto the disk of the running one, which must not get full from it.
readonly PERCENT_LEFT_BY_A_TEST=5
# Intake deletes kept files of earlier days than this, and no others.
readonly DAYS_OF_KEPT_FILES=90

# What the database answers when the newest series ends with changes that it does not have any more, or never had: the
# folder is another one or an older state of it, or the database is.
CANNOT_GO_ON="has already been removed|is not present in the server|is not in this server's history"
CANNOT_GO_ON+="|is ahead of the WAL flush position"
readonly CANNOT_GO_ON

export PGHOST=/var/run/postgresql PGUSER=app_backup PGDATABASE=app PGCONNECT_TIMEOUT=5
PGPASSWORD=$(cat /run/secrets/db_backup_password)
export PGPASSWORD

receiver=""
# the series into which it writes
following=""
last_interruption=""
last_problem=""
not_before=0
# since when there are names that are still to come, in seconds since the server started
to_come_since=""
# the newest copy with which the folder of the copies was put in order, and until when that is good enough
settled=""
settled_until=0
# the newest copy that was looked at for a test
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

# note JOB STARTED RESULT SUMMARY: a row for the status page. Gives its number. The clock can be set back in the meantime.
note() {
    ask -v job="$1" -v started="$2" -v result="$3" -v summary="$4" <<'SQL'
INSERT INTO day_cycle.run (job, started_at, ended_at, result, summary)
VALUES (:'job'::day_cycle.job, least(:'started', now()), now(), :'result'::day_cycle.run_result, :'summary') RETURNING id;
SQL
}

# failed JOB STARTED EVENT WHAT: the same problem again and again gets one row only.
failed() {
    local problem
    problem="$4: $(reason "$said" | tail -c 400)"
    log ERROR "$3" "$problem"
    if [ "$problem" != "$last_problem" ] && note "$1" "$2" failed "$problem" > /dev/null; then
        last_problem=$problem
    fi
}

seconds_since() { echo $(($(date +%s) - $(date -d "$1" +%s))); }

# is_over TIME: whether a wait of ten minutes until then is over. A longer one comes from a clock that was set back.
is_over() {
    local left=$(($1 - $(date +%s)))
    [ $left -le 0 ] || [ $left -gt $TRY_AGAIN_AFTER ]
}

stop_receiver() {
    [ -n "$receiver" ] || return 0
    kill "$receiver" 2>/dev/null
    wait "$receiver"
}

seconds_up() { cut -d. -f1 /proc/uptime; }

# A name that is still to come. Either the clock was ahead when it was given, or it is behind now, for example because the
# server has started and not heard its time server yet.
name_to_come() {
    local limit
    limit=$(date -d '1 minute' +%Y-%m-%d_%H%M%S)
    { series; copies 2>/dev/null; } | sed 's|.*/||' | sort | awk -v limit="$limit" '$0 > limit' | tail -1
}

# correct_names FOLDER: the names that are still to come get the present time, because until then nothing new would count as
# the newest.
correct_names() {
    local limit one name last=""
    limit=$(date -d '1 minute' +%Y-%m-%d_%H%M%S)
    for one in $(find "$1" -mindepth 1 -maxdepth 1 -type d -name "$NAMED_AFTER_A_TIME" -printf '%P\n' 2>/dev/null | sort); do
        if [[ $one > $limit ]]; then
            name=$(name_now "$last")
            stop_receiver
            mv "$1/$one" "$1/$name" || return 1
            log WARN backup.renamed "the clock was ahead when $one was made. It is called $name now"
            one=$name
        fi
        last=$one
    done
}

# not_copied TEXT: once, and not at every look for as long as it lasts.
not_copied() {
    [ "$1" = "$last_interruption" ] || log WARN backup.interrupted "$1"
    last_interruption=$1
}

# Keeps the changes coming. The database holds back what has not been copied, up to the limit in compose.yaml.
follow() {
    local last now state this reason=""
    last=$(series | tail -1) || return 1
    now=$last
    if [ -n "$receiver" ] && kill -0 "$receiver" 2>/dev/null; then
        if [ "$now" = "$following" ] && [ -d "/backups/$now/changes" ]; then
            last_interruption=""
            return 0
        fi
        # such as a share that was connected again: the changes would go on into the folder that it hides now
        stop_receiver
        reason="the folder of the copies is another one"
    fi
    if [ -n "$receiver" ]; then
        [ -n "$reason" ] || reason=$(grep -v ': disconnected$' /tmp/receiver | tail -1)
        not_copied "the changes were not copied for a moment: ${reason:-it was stopped}"
        receiver=""
        ! grep -Eq "$CANNOT_GO_ON" /tmp/receiver || now=""
    fi
    # it has no status when everything ended right after it was made, and is of no use then
    state=$(ask -c "SELECT coalesce(wal_status, 'lost') FROM pg_catalog.pg_replication_slots
                    WHERE slot_name = '$SLOT'" 2>/dev/null) || return 1
    this=$(ask -c "SELECT system_identifier FROM pg_catalog.pg_control_system()" 2>/dev/null) || return 1
    if [ -n "$state" ] && { [ "$state" = lost ] || [ -z "$now" ] || [ "$(database_of "$now")" != "$this" ]; }; then
        if ! quietly pg_receivewal --drop-slot --slot=$SLOT; then
            not_copied "the changes are not being copied: $(reason "$said")"
            return 1
        fi
        log WARN backup.gap "changes are missing, so a new series begins with a full copy"
        state=""
    fi
    if [ -z "$state" ]; then
        now=$(name_now "$last")
        if ! quietly begin_series "$now" "$this"; then
            not_copied "the changes are not being copied: $(reason "$said")"
            return 1
        fi
        # nothing in a series can be restored before it has a full copy, so that does not wait
        not_before=0
    fi
    # It fills a new file with zeros before it writes into it, and does not go on with one for which there was no room.
    find "/backups/$now/changes" -name '*.partial' ! -size 16777216c -delete
    pg_receivewal --directory="/backups/$now/changes" --slot=$SLOT --synchronous --no-loop --no-password \
        > /tmp/receiver 2>&1 &
    receiver=$!
    following=$now
}

begin_series() {
    # a folder that is there already is somebody else's
    mkdir "/backups/$1" || return 1
    mkdir "/backups/$1/changes" && echo "$2" > "/backups/$1/database" && pg_receivewal --create-slot --slot=$SLOT && return 0
    rm -rf -- "/backups/${1:?}"
    return 1
}

# The newest copy in the series that goes on. The older series do not count here, so one that cannot be read holds nothing up.
newest_copy() {
    local current
    current=$(series | tail -1)
    [ -z "$current" ] || copies_of "$current" | tail -1
}

is_copy_due() {
    local newest=$1 due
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

# The copies of the database that runs now.
own_copies() {
    local all one this
    all=$(copies) || return 1
    this=$(database_of "$(series | tail -1)")
    for one in $all; do
        [ "$(database_of "${one%/*}")" != "$this" ] || echo "$one"
    done
}

# Those that are not needed any more, from a list of them: over the number, and older than so many nights. A copy that was
# made in between, such as after a restore, takes the place of no night.
not_needed() {
    local limit one
    limit=$(date -d "$KEEP days ago 12 hours" +%Y-%m-%d_%H%M%S)
    for one in $(head -n -$KEEP <<< "$1"); do
        [[ ! ${one##*/} < $limit ]] || echo "$one"
    done
}

# Packs the files with changes that are finished.
pack() {
    local file
    for file in /backups/20*/changes/????????????????????????; do
        [ ! -f "$file" ] || gzip -1 -f --synchronous "$file" || return 1
    done
}

# Deletes what is older than the copies that are kept, and packs the rest. Copies of another database may be all that is
# left of it, so they do not count, and only a person deletes them.
tidy() {
    local all one oldest file problem=0
    all=$(own_copies) || return 1
    for one in $(not_needed "$all"); do rm -rf -- "/backups/${one:?}" || problem=1; done
    all=$(copies) || return 1
    for one in $(series | head -n -1); do
        grep -q "^$one/" <<< "$all" || rm -rf -- "/backups/${one:?}" || problem=1
    done
    oldest=$(sed 's|.*/||' <<< "$all" | sort | head -1)
    for one in /backups/files-before/20*; do
        [[ ! ${one##*/} < $oldest ]] || rm -rf -- "${one:?}" || problem=1
    done
    for one in $(series); do
        oldest=$(grep "^$one/" <<< "$all" | head -1)
        file=$(first_needed "$oldest") || { echo "the list of contents of $oldest cannot be read"; problem=1; continue; }
        pg_archivecleanup -x .gz "/backups/$one/changes" "$file" || problem=1
    done
    pack || problem=1
    return $problem
}

# bring FROM TO NAME: under its name there is either the whole file or none, also after a stop in the middle.
bring() {
    mkdir -p "$(dirname "$2/$3")" && cp --preserve=timestamps "$1/$3" "$2/one.unfinished" &&
        mv -f "$2/one.unfinished" "$2/$3"
}

# The kept files are not in the database, and its rows name them. One that intake deleted or replaced is set aside, because
# the copies until then still need it. One that was lost here stays where it is, and is a fault.
copy_files() {
    local file day from aside lost=0 example problem=0
    from=$(date -d "$DAYS_OF_KEPT_FILES days ago" +%Y-%m-%d)
    aside=/backups/files-before/$(name_now)
    mkdir -p /backups/files && list_files /files > /tmp/here && list_files /backups/files > /tmp/copied || return 1
    while read -r _ _ file; do
        # such as margin/2026-12-29/NAME
        day=${file#*/}
        day=${day%%/*}
        if [ ! -e "/files/$file" ] && [[ ! $day < $from ]]; then
            lost=$((lost + 1)) example=$file
        else
            mkdir -p "$(dirname "$aside/$file")" && mv "/backups/files/$file" "$aside/$file" || return 1
        fi
    done < <(LC_ALL=C comm -13 /tmp/here /tmp/copied)
    while read -r _ _ file; do
        # a file can be deleted after the list was made
        bring /files /backups/files "$file" || [ ! -e "/files/$file" ] || problem=1
    done < <(LC_ALL=C comm -23 /tmp/here /tmp/copied)
    if [ $lost -gt 0 ]; then
        echo "$lost kept files are gone on this server and stand in the copies only, such as $example"
        problem=1
    fi
    return $problem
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
    name=$current/$(name_now "$(copies_of "$current" | tail -1)")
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
    local started=${2:-$(time_of "$1")} result=fine summary own others
    summary="$(du -sh "/backups/$1" | cut -f1)${2:+ in $(seconds_since "$2") seconds}"
    # without the count when a folder cannot be read, which tidying reports
    if own=$(own_copies 2>/dev/null); then
        # the others go only after this row is written
        summary+=", $(($(wc -l <<< "$own") - $(not_needed "$own" | wc -l))) copies are kept"
        others=$(copies | grep -vxF "$own")
        if [ -n "$others" ]; then
            result=look
            # by name, because the older copies are not always the ones that nobody needs
            summary+="; $(wc -l <<< "$others") copies of another database stay in"
            summary+=" $(cut -d/ -f1 <<< "$others" | uniq | paste -sd ' ' | sed 's/ /, /g') until somebody deletes them"
        fi
    fi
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
SELECT coalesce((SELECT result <> 'failed' AND ended_at BETWEEN :'copied' AND now() FROM day_cycle.run
                 WHERE job = 'backup' ORDER BY id DESC LIMIT 1), false)
SQL
    )" = t ]
}

# Half a day less than a week, so that it falls on the same night again.
is_test_due() {
    [ "$(ask -c "SELECT NOT EXISTS (SELECT FROM day_cycle.run WHERE job = 'restore_test' AND result = 'fine'
                 AND started_at BETWEEN now() - interval '6 days 12 hours' AND now())")" = t ]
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
    local lines
    [ "$(in_scratch -c "SELECT count(*) FROM day_cycle.run WHERE id = $entry")" = 1 ] ||
        { echo "what happened after the copy is missing"; return 1; }
    # when this fails, the last line has to be the reason and no number
    lines=$(pg_dump -h "$scratch" -U app_owner -d app --data-only | wc -l) && echo "$lines"
}

test_restore() {
    local newest=$1 started result=0
    started=$(date -Iseconds)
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

# One look at everything. Fails when something has to be tried again later. A fault in one thing does not hold up the next, and
# none of them holds up the changes, which are lost with the server until they are copied.
look_after() {
    local newest one to_come problem=0
    if ! quietly can_write; then
        is_over "$not_before" || return 0
        failed backup "$(date -Iseconds)" backup.failed "the folder of the copies cannot be written"
        settled=""
        return 1
    fi
    to_come=$(name_to_come)
    [ -n "$to_come" ] || to_come_since=""
    if [ -n "$to_come" ] && [ $(($(seconds_up) - ${to_come_since:=$(seconds_up)})) -ge $CLOCK_SETTLES_AFTER ]; then
        correct_names /backups
        for one in $(series); do correct_names "/backups/$one"; done
        to_come=""
    fi
    # while the database is away, this fails and is tried again at once
    follow || return 0
    is_over "$not_before" || return 0
    if ! newest=$(newest_copy 2> "$said"); then
        failed backup "$(date -Iseconds)" backup.failed "the folder of the copies cannot be read"
        settled=""
        return 1
    fi
    if is_copy_due "$newest"; then
        if ! copy; then
            # every try ends a file with changes, and unpacked they would soon take the room that is left
            quietly pack
            return 1
        fi
        newest=$(newest_copy 2>/dev/null)
    fi
    # what is old cannot be told then
    if [ -n "$to_come" ]; then
        echo "a copy is from $(time_of "$to_come"), which is still to come" > "$said"
        failed backup "$(date -Iseconds)" backup.clock_differs "the clock of this server is behind, or was ahead before"
        settled=""
        return 1
    fi
    # also between two copies, because kept files come all day
    if [ "$settled" != "$newest" ] || is_over "$settled_until"; then
        if ! quietly put_in_order; then
            failed backup "$(date -Iseconds)" backup.failed "the folder of the copies is not in order"
            settled=""
            problem=1
        elif is_entered "$newest" || enter "$newest"; then
            settled=$newest
            settled_until=$(($(date +%s) + TRY_AGAIN_AFTER))
        fi
    fi
    # a test that failed is repeated with the next copy, or when somebody restarts this
    if [ "$tried" != "$newest" ]; then
        if is_test_due; then test_restore "$newest"; fi
        tried=$newest
    fi
    return $problem
}

log INFO program.started "started"
while true; do
    look_after || not_before=$(($(date +%s) + TRY_AGAIN_AFTER))
    sleep $LOOK_EVERY &
    wait $!
done
