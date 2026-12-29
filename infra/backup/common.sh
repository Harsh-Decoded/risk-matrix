# What the backup and the restore share. Both run in the image of the database, because its tools must have its version.
#
# /backups/SERIES/COPY         a full copy, named after its time
# /backups/SERIES/changes      every change since the series began. A new one begins whenever changes may be missing, and for
#                              another database, so everything in a series belongs together.
# /backups/SERIES/database     the number that PostgreSQL gave the database at its first start. A restored one keeps it.
# /backups/files               the kept files: margin files and downloads
# /backups/files-before/TIME   those that were replaced or deleted at that time, for as long as a copy may need them

here=$(dirname "${BASH_SOURCE[0]}")
trace=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')

# The same first fields as the lines of the programs.
log() {
    local level=$1 event=$2 message=$3
    message=${message//\\/\\\\}
    message=${message//\"/\\\"}
    message=${message//[$'\n\r\t']/ }
    printf '{"timestamp":"%s","level":"%s","service":"backup","version":"%s","environment":"%s","trace_id":"%s","event":"%s","message":"%s"}\n' \
        "$(date -u +%Y-%m-%dT%H:%M:%S.%3NZ)" "$level" "${APP_TAG:-local}" "${APP_ENVIRONMENT:-prod}" "$trace" "$event" "$message"
}

# Runs a long command in the background, so that a stop is heard at once. What it says goes to $said.
said=/tmp/said
quietly() {
    "$@" > "$said" 2>&1 &
    wait $!
}

# reason FILE: why a command failed, from what it said. Its last line is often only about cleaning up.
reason() {
    grep -m 1 -E 'No space left on device|Permission denied' "$1" ||
        grep -E 'error:|FATAL|PANIC' "$1" | tail -1 | grep . || tail -1 "$1"
}

readonly NAMED_AFTER_A_TIME='20[0-9][0-9]-[01][0-9]-[0-3][0-9]_[0-2][0-9][0-5][0-9][0-5][0-9]'
# 2026-12-29_143000 as a time that date understands
time_of() { local n=${1##*/}; echo "${n:0:10} ${n:11:2}:${n:13:2}:${n:15:2}"; }
# name_now [LAST]: a name that comes after this one in any case, because the order of the names counts. Without one it is at
# least a time that the pattern knows, also when the clock of the server begins at 1970.
name_now() {
    local name last=${1:-2000-01-01_000000}
    last=${last##*/}
    name=$(date +%Y-%m-%d_%H%M%S)
    [[ $name > $last ]] || name=$(date -d "$(time_of "$last") 1 second" +%Y-%m-%d_%H%M%S)
    echo "$name"
}

series() { find /backups -mindepth 1 -maxdepth 1 -type d -name "$NAMED_AFTER_A_TIME" -printf '%P\n' 2>/dev/null | sort; }
# The finished copies of one series as SERIES/COPY, the oldest first.
copies_of() {
    find "/backups/$1" -mindepth 1 -maxdepth 1 -type d -name "$NAMED_AFTER_A_TIME" -printf "$1/%P\n" | sort
}
# All of them. Fails when one of the folders cannot be read, because a copy that is only not seen must not count as gone.
copies() {
    local all one
    all=$(series) || return 1
    for one in $all; do copies_of "$one" || return 1; done
}

# The number of a series is in its copies too, for when the file was lost.
database_of() {
    local its
    its=$(cat "/backups/$1/database" 2>/dev/null)
    [ -n "$its" ] ||
        its=$(sed -n 's/.*"System-Identifier": \([0-9]*\).*/\1/p' "/backups/$1"/20*/backup_manifest 2>/dev/null | head -1)
    echo "${its:-unknown}"
}

# made_at SERIES/COPY: when it was made, in seconds, by the clock of the database.
made_at() {
    local at
    at=$(tar --zstd --occurrence=1 -xOf "/backups/$1/base.tar.zst" backup_label 2>/dev/null |
        sed -n 's/^START TIME: \([-0-9]* [:0-9]*\).*/\1/p')
    date -d "${at:-1970-01-01}" +%s
}

# Whether the time in the name of the copy leads to it: it is over, and the copy was made before it. That is not so when the
# clock was ahead then, whether or not the name was put right since.
is_dated_right() {
    local named
    named=$(date -d "$(time_of "$1")" +%s)
    [ "$(made_at "$1")" -le "$named" ] && [ "$named" -lt "$(date +%s)" ]
}

# The kept files in a folder as SIZE TIME NAME. Those that intake is still writing, and what it notes for itself and deletes
# again, have a name that begins with a dot.
list_files() {
    (cd "$1" && find . -type f ! -name '.*' ! -name '*.unfinished' -printf '%s %Ts %P\n') | LC_ALL=C sort
}

# has_room SERIES/COPY FOLDER PERCENT: whether the copy can be unpacked there and this part of the disk stays free.
has_room() {
    local needed whole free
    needed=$(grep -o '"Size": [0-9]*' "/backups/$1/backup_manifest" | awk '{ sum += $2 } END { print int(sum / 1048576) }')
    read -r whole free < <(df --block-size=1M --output=size,avail "$2" | tail -1)
    [ $((free - needed)) -ge $((whole * $3 / 100)) ] && return 0
    echo "there is no room: the database has $needed MB, and $free of $whole MB are free" > "$said"
    return 1
}

in_scratch() { psql -h "${scratch:?}" -U app_owner -d app -AtqX -v ON_ERROR_STOP=1 "$@"; }

# recover SERIES/COPY FOLDER [TIME]: unpacks a copy into a new folder and replays every change since, or those up to a
# time. The database then runs in FOLDER/data and can be asked with in_scratch, until stop_recovered.
recover() {
    local copy=/backups/$1 changes=/backups/${1%/*}/changes until=${3:-} last
    scratch=$2
    recovered=""
    # The name can be wrong when the clock was, and PostgreSQL does not always notice that a time is from before the copy.
    if [ -n "$until" ] && [ "$(made_at "$1")" -gt "$(date -d "$until" +%s)" ]; then
        echo "it was made after that time, and got its name from another clock" > "$said"
        return 1
    fi
    # The last whole file with changes. During the weekly test others come after it. A folder that cannot be read must not
    # count as one without changes.
    last=$(find "$changes" -regextype egrep -regex '.*/[0-9A-F]{24}(\.gz)?' -printf '%f\n' 2> "$said" | sort | tail -1) || return 1
    # nothing else notices every turned bit: a packed copy has no sum of its own
    quietly pg_verifybackup --no-parse-wal "$copy" || return 1
    { mkdir -m 700 "$scratch" && mkdir -m 700 "$scratch/data"; } > "$said" 2>&1 || return 1
    quietly tar --zstd -xf "$copy/base.tar.zst" -C "$scratch/data" || return 1
    quietly tar -xf "$copy/pg_wal.tar" -C "$scratch/data/pg_wal" || return 1
    touch "$scratch/data/recovery.signal"
    # nobody else can enter the folder of the socket
    echo "local all all trust" > "$scratch/hba.conf"
    if ! replay "$changes" "$until"; then
        # PostgreSQL says this when no change comes after the time. All of them together are then the nearest to it.
        [ -n "$until" ] && grep -q "before configured recovery target" "$said" && replay "$changes" "" || return 1
    fi
    has_reached "$changes" "$last" > "$said" 2>&1 || { stop_recovered; return 1; }
}

# Whether the database was brought to the time that was asked for, and not only to the end of the changes.
is_at_the_time() { grep -q "recovery stopping" "$scratch/log"; }

# The time of the last change that came back. There is none when nothing was changed after the copy was made.
last_change() { sed -n 's/.*last completed transaction was at log time //p' "$scratch/log" | tail -1; }

# The time of the first change that did not come back, when the database stopped at a time.
next_change() { sed -n 's/.*recovery stopping .*, time \(.*\)$/\1/p' "$scratch/log" | tail -1; }

# older_change CHANGES: PostgreSQL stops at the first change that is later than the time. When the clock was ahead for a
# while, that is one from then, and what was changed until the time stands behind it. Gives the time of the first change
# behind that place that is older than the one there. Those that are made at once can stand in another order, so a few
# seconds do not count. The files that cannot be read are named in $scratch/not-read.
older_change() {
    local high low its limit name found
    # where it stopped, with as many digits as in the names of the files
    IFS=/ read -r high low < <(sed -n 's|.*redo done at \([0-9A-F/]*\) .*|\1|p' "$scratch/log" | tail -1)
    its=$(printf '%08X%08X' "0x$high" "0x$low")
    limit=$(TZ=Asia/Kolkata date -d "@$(($(date -d "$(next_change)" +%s) - 5))" "+%Y-%m-%d %H:%M:%S")
    for name in $(find "$1" -type f -printf '%f\n' | cut -d. -f1 | grep -xE '[0-9A-F]{24}' | sort -u); do
        [[ ! ${name:8:16} < ${its:0:8}000000${its:8:2} ]] || continue
        # this takes nothing from what comes back
        if ! bash "$here/fetch-change.sh" "$1" "$name" "$scratch/$name" 2>/dev/null; then
            rm -f "$scratch/${name:?}"
            echo "$name" >> "$scratch/not-read"
            continue
        fi
        found=$(TZ=Asia/Kolkata pg_waldump --rmgr=Transaction "$scratch/$name" 2>/dev/null |
            sed -n 's|.* lsn: \([0-9A-F]*\)/\([0-9A-F]*\),.* COMMIT[A-Z_]* \([-0-9]* [0-9:]*\).*|\1 \2 \3|p' |
            awk -v its="$its" -v limit="$limit" '{
                place = sprintf("%8s%8s", $1, $2); gsub(" ", "0", place); at = $3 " " $4
                if (place >= its && at < limit) { print at; exit }
            }')
        rm -f "$scratch/${name:?}"
        if [ -n "$found" ]; then echo "$found"; return; fi
    done
}

# has_reached CHANGES FILE: whether the changes were taken to the end of this file, or to a time before. PostgreSQL takes a
# damaged place in them for their end, and says that only in its log.
has_reached() {
    local high low its file=${2%.gz}
    ! is_at_the_time || return 0
    IFS=/ read -r high low < <(sed -n 's|.*redo done at \([0-9A-F/]*\) .*|\1|p' "$scratch/log" | tail -1)
    its=$(printf '%08X%08X' "0x$high" $((0x$low >> 24)))
    [[ ! ${file:8:16} < $its ]] || return 0
    # the last change of all may stand in it, and then nothing in it is damaged
    if [ "${file:8:16}" = "$its" ]; then
        bash "$here/fetch-change.sh" "$1" "$file" "$scratch/$file" &&
            pg_waldump --quiet "$scratch/$file" 2>/dev/null && return 0
    fi
    echo "could not restore file \"${file:0:8}$its\" to its end"
    return 1
}

# replay CHANGES TIME: starts the unpacked database, which takes the changes that it does not have yet.
replay() {
    # it lets nobody in before it has them all
    local settings=(-c listen_addresses= -c "unix_socket_directories=$scratch" -c "hba_file=$scratch/hba.conf"
        -c "restore_command=bash $here/fetch-change.sh $1 %f %p" -c hot_standby=off -c shared_buffers=64MB
        -c timezone=Asia/Kolkata)
    # Otherwise it asks for a file long before it needs it, and one that is missing then stops it too early.
    settings+=(-c recovery_prefetch=off)
    [ -z "$2" ] || settings+=(-c "recovery_target_time=$2" -c recovery_target_action=promote)
    # A file of its own, because the database goes on writing while others use $said. A second try begins in the middle of the
    # changes, and only the first one has said then when the last of them was made.
    postgres -D "$scratch/data" "${settings[@]}" >> "$scratch/log" 2>&1 &
    recovered=$!
    while kill -0 "$recovered" 2>/dev/null; do
        if pg_isready -q -h "$scratch"; then
            in_scratch -c "SELECT" > "$said" 2>&1 && return 0
            # it has all changes and still cannot be asked, so waiting does not help
            stop_recovered
            return 1
        fi
        sleep 0.5 &
        wait $!
    done
    reason "$scratch/log" > "$said"
    return 1
}

stop_recovered() {
    [ -n "$recovered" ] || return 0
    kill -INT "$recovered" 2>/dev/null
    wait "$recovered"
}
