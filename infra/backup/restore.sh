# Puts the database back from the copies: docker compose run --rm restore [TIME]
#   without a time   as it was when the last change was copied
#   TIME             as it was then, in India time, such as "2026-12-29 14:30"
#   TIME anyway      the same, after it has said that the clock of the server was wrong
# The present database is set aside, not deleted. The kept files that are missing here are put back too.
#   files            only the kept files, which can be done while everything runs
set -uo pipefail
. "$(dirname "$0")/common.sh"

readonly PLACE=/var/lib/postgresql/18
readonly DATA=$PLACE/docker
readonly WRITTEN_TIME='^20[0-9]{2}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})?$'

give_up() { echo "$1"; exit 1; }

# put_back FOLDER NAME: from the first moment on, the file and its folders belong to the user of the programs. One that
# intake has written in the meantime stays.
put_back() {
    gosu 10001:10001 mkdir -p "$(dirname "/files/$2")" && cp --preserve=timestamps "$1/$2" /files/one.unfinished &&
        chown 10001:10001 /files/one.unfinished && mv -n /files/one.unfinished "/files/$2" && [ -e "/files/$2" ]
}

# Also those that were deleted since the oldest copy was made, because its rows name them. The newest of each name comes
# first, and a file that is here already is left alone. One that cannot be read is named and holds up no other, and nothing
# older takes its place.
put_back_files() {
    local folder file listed problem=0
    local -A unreadable=()
    # the backup makes it at its first look, also when there is nothing to keep
    [ -d /backups/files ] || { echo "the folder of the copies has no kept files. Is its share connected?"; return 1; }
    chown 10001:10001 /files || return 1
    for folder in /backups/files $(printf '%s\n' /backups/files-before/20* | sort -r); do
        [ -d "$folder" ] || continue
        listed=yes
        list_files "$folder" > /tmp/kept || { listed=no; problem=1; }
        while read -r _ _ file; do
            [ ! -e "/files/$file" ] && [ -z "${unreadable[$file]:-}" ] || continue
            put_back "$folder" "$file" || { unreadable[$file]=yes; problem=1; }
        done < /tmp/kept
        # what is not in the list would come from an older folder, with an older content
        [ $listed = yes ] || break
    done
    rm -f /files/one.unfinished
    return $problem
}

# The database is restored as its own user. The kept files belong to the user of the programs.
if [ "$(id -u)" -eq 0 ]; then
    words=$*
    # It goes on when the connection to the server breaks, and a second one beside it would write the same files.
    exec 9< /files
    flock -n 9 || give_up "another restore is still running. \"docker ps\" shows it, and \"docker stop\" with its name ends it"
    if [ "$words" != files ]; then
        # what was left behind when somebody ended one in the middle
        rm -rf -- "$PLACE"/restored-20*
        # the image of the database leaves this folder to root
        mkdir -p $PLACE && chown postgres $PLACE || give_up "the folder of the database cannot be written"
        gosu postgres env FOR_THE_DATABASE=yes bash "$0" "$@" || exit 1
    fi
    put_back_files ||
        give_up "not all kept files could be put back: the lines above name those that are missing. The database is not \
affected. Try them again at any time with: docker compose run --rm restore files"
    if [ -n "$words" ] && [[ ${words:0:10} < $(date +%F) ]]; then
        echo "done. Next, the files of the trading days since then have to be in their folders, because a day cannot be \
loaded after a later one. The start itself loads the last three trading days. Before it, load every trading day before those \
with its date, the oldest first: docker compose run --rm intake load-day 2026-12-21
Then start everything: docker compose up -d"
    else
        echo "done. Start everything that does not run: docker compose up -d"
    fi
    exit 0
fi
[ -n "${FOR_THE_DATABASE:-}" ] || give_up "run this without --user"

# A database that is just starting refuses connections, and one that does not run gives no answer.
is_stopped() {
    pg_isready -q -h /var/run/postgresql
    [ $? -eq 2 ]
}

until=$*
anyway=""
if [[ $until == *" anyway" ]]; then
    anyway=yes
    until=${until% anyway}
fi
if [ -n "$until" ]; then
    # One form only: a day alone would mean its first moment, and 11/01 the first of November.
    { [[ $until =~ $WRITTEN_TIME ]] && until=$(date -d "$until" "+%Y-%m-%d %H:%M:%S%:z" 2>/dev/null); } ||
        give_up "\"$*\" is not a time, write it as \"2026-12-29 14:30\". For the kept files alone, write files"
    # It would bring back all changes, also the mistake before which somebody wants to go.
    [ "$(date -d "$until" +%s)" -le "$(date +%s)" ] ||
        give_up "\"$*\" is still to come. Give a time that is over, or none to get all changes"
fi
is_stopped || give_up "the database is running or just starting. First: docker compose stop"
readonly WHEN_BROUGHT="When somebody has brought the copies here by hand, they belong to the wrong user. Run this in the folder \
of the copies: chown -R 999:999 ."
all=$(copies) || give_up "the folder of the copies cannot be read. $WHEN_BROUGHT"
# Those of these series or copies that began before the time that was asked for.
until_then() {
    local one
    for one in "$@"; do
        [ -n "$until" ] && [ "$(date -d "$(time_of "$one")" +%s)" -gt "$(date -d "$until" +%s)" ] || echo "$one"
    done
}
# shellcheck disable=SC2086
usable=$(until_then $all)
[ -n "$usable" ] || give_up "there is no copy${until:+ from before $until}"
newest=$(tail -1 <<< "$usable")
present=$(database_of "${newest%/*}")

# The command for a time, such as "2026-12-29 14:30:00 1 second ago".
command_for() { echo "    docker compose run --rm restore \"$(date -d "$1" "+%Y-%m-%d %H:%M:%S")\""; }
readonly COMMAND_FOR_ALL="    docker compose run --rm restore"
# The command that takes neither this copy nor a later one.
command_before() { command_for "$(time_of "$1") 1 second ago"; }

# Every database that has copies, with the command that brings it back as it was at its last change.
list_databases() {
    local its one of_it last next
    echo "An empty database that somebody started after a loss has few copies, all from after the loss. Choose the right one:"
    for its in $(for one in $all; do database_of "${one%/*}"; done | awk '!seen[$0]++'); do
        of_it=$(for one in $all; do [ "$(database_of "${one%/*}")" != "$its" ] || echo "$one"; done)
        last=$(tail -1 <<< "$of_it")
        next=$(for one in $(series); do
            [[ $one > ${last%/*} ]] && [ "$(database_of "$one")" != "$its" ] && echo "$one"
        done | head -1)
        echo "$(wc -l <<< "$of_it") copies, from $(time_of "$(head -1 <<< "$of_it")") to $(time_of "$last"):"
        if [ -n "$next" ]; then command_before "$next"; else command_for now; fi
    done
}

# After a loss somebody may have started everything without a restore, perhaps more than once. The newest copies are then
# those of an empty database, and others stand before them.
if [ -z "$until" ] && [ "$(database_of "$(head -1 <<< "$usable" | cut -d/ -f1)")" != "$present" ]; then
    echo "there are copies of more than one database, and nothing was changed."
    list_databases
    exit 1
fi
# Or the one that ran at the time that was asked for had no copy yet.
# shellcheck disable=SC2046
running=$(until_then $(series) | tail -1)
if [ -n "$until" ] && [ -n "$running" ] && [ "$(database_of "$running")" != "$present" ]; then
    echo "at that time another database was running than the one of the copies from before it. Its first full copy was not \
ready, and nothing was changed."
    list_databases
    exit 1
fi

# Databases that were set aside are often what takes the room.
give_up_for_room() {
    local one
    echo "$1. The present database is as it was"
    for one in "$PLACE"/set-aside-20*; do
        [ ! -d "$one" ] || echo "This one was set aside by an earlier restore. When nobody needs it: $(command_to_delete "$one")"
    done
    exit 1
}
command_to_delete() { echo "docker compose run --rm --entrypoint rm restore -r $1"; }

attempt=restored-$(name_now)
trial=$PLACE/$attempt
remove_trial() {
    stop_recovered
    rm -rf -- "/var/lib/postgresql/18/${attempt:?}"
}
recovered=""
trap remove_trial EXIT
# with the changes since, every copy of a series leads to the same, so a damaged one can be left out
copy=""
for one in $(grep "^${newest%/*}/" <<< "$usable" | tac); do
    has_room "$one" $PLACE 0 || give_up_for_room "$(cat "$said")"
    echo "restoring the copy of $(time_of "$one") and the changes since${until:+ until $until}"
    if recover "$one" "$trial" "$until"; then
        copy=$one
        break
    fi
    why=$(reason "$said")
    case $why in
        *"No space left on device"*) give_up_for_room "$why" ;;
        *"Permission denied"*) give_up "the copies cannot be read, and the present database is as it was: $why
$WHEN_BROUGHT" ;;
        *"could not restore file"*) give_up "a file with changes is missing or damaged, and the present database is as it \
was: $why
What was there before the changes in that file can still be restored: run this again with an earlier time" ;;
    esac
    echo "this copy cannot be used: $why"
    remove_trial
done
if [ -z "$copy" ]; then
    echo "it was not possible, and the present database is as it was"
    older=$(for one in $usable; do
        [ "${one%/*}" = "${newest%/*}" ] || [ "$(database_of "${one%/*}")" != "$present" ] || echo "$one"
    done | tail -1)
    [ -z "$older" ] || echo "An older state can still be tried, with copies up to $(time_of "$older"):
$(command_before "$(grep -x -A 1 "$older" <<< "$usable" | tail -1)")"
    exit 1
fi

# The changes of a series end where the next one of the same database begins, or before it. Whoever asks for a time after
# that gets something older, and has to know it. The second is for the command that is given here.
if ! is_at_the_time || [[ $running > ${copy%/*} ]]; then
    for next in $(series); do
        [[ $next > ${copy%/*} ]] && [ "$(database_of "$next")" = "$present" ] || continue
        end=$(last_change)
        end=$(date -d "${end:-$(time_of "$copy")}" "+%Y-%m-%d %H:%M:%S")
        # a copy gets its name after the changes that were made meanwhile, and no earlier time leads to it
        [[ ! $end < $(time_of "$copy") ]] || end=$(time_of "$copy")
        [ "$(date -d "${until:-now}" +%s)" -gt "$(date -d "$end 1 second" +%s)" ] || break
        echo "the copies do not have what happened after $end, and the present database is as it was. For the state of that time:"
        command_for "$end 1 second"
        first=$(for one in $all; do
            [[ ${one%/*} > ${copy%/*} ]] && [ "$(database_of "${one%/*}")" = "$present" ] && is_dated_right "$one" && echo "$one"
        done | head -1)
        if [ -n "$first" ]; then
            echo "They go on at $(time_of "$first"). For the state of then:"
            # it was ready within that second
            command_for "$(time_of "$first") 1 second"
        elif [ -n "$(copies_of "$next")" ]; then
            echo "The clock of the server was wrong when the full copy after that was made, so what came then can only be had \
together with everything since:
$COMMAND_FOR_ALL"
        else
            echo "What happened after $(time_of "$next") was being copied, but the first full copy for it was not ready"
        fi
        exit 1
    done
fi

# What the clock of the server said later than the first change that did not come back, and was earlier than that one.
# Nothing when it went on as it should: among the changes, at the start of the next series, and now.
earlier_again() {
    local one next
    older_change "/backups/${copy%/*}/changes" | grep . && return
    next=$(date -d "$(next_change)" +%Y-%m-%d_%H%M%S)
    for one in $(series); do
        [[ $one > ${copy%/*} && $one < $next ]] && [ "$(database_of "$one")" = "$present" ] && time_of "$one" && return
    done
    one=$(name_now)
    [[ ! $one < $next ]] || time_of "$one"
}
if [ -n "$until" ] && [ -z "$anyway" ] && is_at_the_time; then
    echo "reading the changes after that time, to see whether the clock of the server was right"
    again=$(earlier_again)
    if [ -n "$again" ]; then
        last=$(last_change)
        echo "the clock of the server was wrong at some time, and the present database is as it was. The last change in this \
state is from $(date -d "${last:-$(time_of "$copy")}" "+%Y-%m-%d %H:%M:%S"), and the first one after it says \
$(date -d "$(next_change)" "+%Y-%m-%d %H:%M:%S"). Later still, the clock said $again. If it was ahead at that first one, changes \
from before your moment are missing here too. When this is the state that you want:"
        echo "$(command_for "$until") anyway"
        echo "For everything until the last change:
$COMMAND_FOR_ALL"
        exit 1
    fi
    [ ! -s "$scratch/not-read" ] || echo "whether the clock of the server was right cannot be seen in all changes, because \
$(wc -l < "$scratch/not-read") files with changes after that time cannot be read, the first is $(head -1 "$scratch/not-read")"
fi

# The password of this installation counts, also when the copy comes from another one. psql reads it by itself, because
# everybody on the server can see with which words a command was started.
in_scratch <<'SQL' || give_up "the password could not be set, and the present database is as it was"
\set password `cat /run/secrets/db_owner_password`
ALTER ROLE app_owner PASSWORD :'password';
SQL
last=$(in_scratch -c "SELECT to_char(max(ended_at), 'YYYY-MM-DD HH24:MI:SS') FROM day_cycle.run")
stop_recovered || give_up "the restored database did not end cleanly, and the present one is as it was"

# somebody may have started it in the meantime, and it would go on in the folder that is set aside
is_stopped || give_up "the database was started in the meantime, and is as it was. First: docker compose stop"
if [ -d $DATA ]; then
    aside=$PLACE/set-aside-$(name_now)
    mv $DATA "$aside" || give_up "the present database could not be set aside"
    echo "the database from before is set aside. When all is well, delete it: $(command_to_delete "$aside")"
fi
mv "$trial/data" $DATA || give_up "the restored database could not be put in place"
echo "the database is back. The last job in it ended at ${last:-an unknown time}. The kept files come next"
