# Puts the database back from the copies: docker compose run --rm restore [TIME]
#   without a time   as it was when the last change was copied
#   TIME             as it was then, in India time, such as "2026-12-29 14:30"
# The present database is set aside, not deleted. The kept files that are missing here are put back too.
#   files            only the kept files, which can be done while everything runs
set -uo pipefail
. "$(dirname "$0")/common.sh"

readonly PLACE=/var/lib/postgresql/18
readonly DATA=$PLACE/docker
readonly WRITTEN_TIME='^20[0-9]{2}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}(:[0-9]{2})?$'

give_up() { echo "$1"; exit 1; }

# Also those that were deleted since the oldest copy was made, because its rows name them. The newest of each name comes
# first, and a file that is here already is left alone. One that cannot be read is named and holds up no other, and nothing
# older takes its place.
put_back_files() {
    local folder file listed problem=0
    local -A unreadable=()
    for folder in /backups/files $(printf '%s\n' /backups/files-before/20* | sort -r); do
        [ -d "$folder" ] || continue
        listed=yes
        list_files "$folder" > /tmp/kept || { listed=no; problem=1; }
        while read -r _ _ file; do
            [ ! -e "/files/$file" ] && [ -z "${unreadable[$file]:-}" ] || continue
            bring "$folder" /files "$file" || { unreadable[$file]=yes; problem=1; }
        done < /tmp/kept
        # what is not in the list would come from an older folder, with an older content
        [ $listed = yes ] || break
    done
    # also after a fault, or intake could not write beside what came back
    chown -R 10001:10001 /files || problem=1
    return $problem
}

# The database is restored as its own user. The kept files belong to the user of the programs.
if [ "$(id -u)" -eq 0 ]; then
    if [ "$*" != files ]; then
        # the image of the database leaves this folder to root
        mkdir -p $PLACE && chown postgres $PLACE || give_up "the folder of the database cannot be written"
        gosu postgres bash "$0" "$@" || exit 1
    fi
    put_back_files ||
        give_up "not all kept files could be put back: the lines above name those that are missing. The database is not \
affected. Try them again at any time with: docker compose run --rm restore files"
    echo "done. Start everything that does not run: docker compose up -d"
    exit 0
fi

# A database that is just starting refuses connections, and one that does not run gives no answer.
is_stopped() {
    pg_isready -q -h /var/run/postgresql
    [ $? -eq 2 ]
}

until=$*
is_stopped || give_up "the database is running or just starting. First: docker compose stop"
if [ -n "$until" ]; then
    # One form only: a day alone would mean its first moment, and 11/01 the first of November.
    { [[ $until =~ $WRITTEN_TIME ]] && until=$(date -d "$until" "+%Y-%m-%d %H:%M:%S%:z" 2>/dev/null); } ||
        give_up "\"$*\" is not a time, write it as \"2026-12-29 14:30\""
    # It would bring back all changes, also the mistake before which somebody wants to go.
    [ "$(date -d "$until" +%s)" -le "$(date +%s)" ] ||
        give_up "\"$*\" is still to come. Give a time that is over, or none to get all changes"
fi
all=$(copies) || give_up "the folder of the copies cannot be read"
usable=$(for one in $all; do
    [ -n "$until" ] && [ "$(date -d "$(time_of "$one")" +%s)" -gt "$(date -d "$until" +%s)" ] || echo "$one"
done)
[ -n "$usable" ] || give_up "there is no copy${until:+ from before $until}"
newest=$(tail -1 <<< "$usable")
present=$(database_of "${newest%/*}")

# The command that takes neither this copy nor a later one.
command_before() {
    echo "docker compose run --rm restore \"$(date -d "$(time_of "$1") 1 second ago" "+%Y-%m-%d %H:%M:%S")\""
}

# After a loss somebody may have started everything without a restore. The newest copy is then one of an empty database,
# and it has only copies of another one before it.
if [ -z "$until" ] && [ -n "$present" ]; then
    before=""
    for one in $usable; do
        [ "$(database_of "${one%/*}")" != "$present" ] || break
        before=$one
    done
    [ -z "$before" ] || give_up "there are copies of two databases, and nothing was changed. Choose one of them:
the older one as it was at its last change, with copies up to $(time_of "$before"):
    $(command_before "$one")
the newer one, with copies since $(time_of "$one"):
    docker compose run --rm restore \"$(date "+%Y-%m-%d %H:%M:%S")\""
fi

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
    has_room "$one" $PLACE 0 || give_up "$(cat "$said"), and the present database is as it was"
    echo "restoring the copy of $(time_of "$one") and the changes since${until:+ until $until}"
    if recover "$one" "$trial" "$until"; then
        copy=$one
        break
    fi
    ! grep -q "could not restore file" "$said" || give_up "a file with changes is missing or damaged, and the present \
database is as it was: $(tail -1 "$said")
What was there before the changes in that file can still be restored: run this again with an earlier time"
    echo "this copy cannot be used: $(tail -1 "$said")"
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
    echo "the database from before is in $aside: delete it when all is well"
fi
mv "$trial/data" $DATA || give_up "the restored database could not be put in place"
echo "the database is back. The last job in it ended at ${last:-an unknown time}. The kept files come next"
