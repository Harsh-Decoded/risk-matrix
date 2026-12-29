# Puts the database back from the copies: docker compose run --rm restore [TIME]
#   without a time   as it was when the last change was copied
#   TIME             as it was then, in India time, such as "2026-12-29 14:30"
# The present database is set aside, not deleted.
set -uo pipefail
. "$(dirname "$0")/common.sh"

readonly PLACE=/var/lib/postgresql/18
readonly DATA=$PLACE/docker

give_up() { echo "$1"; exit 1; }

# The database is restored as its own user. The kept margin files belong to the user of the programs.
if [ "$(id -u)" -eq 0 ]; then
    # the image of the database leaves this folder to root
    mkdir -p $PLACE && chown postgres $PLACE || give_up "the folder of the database cannot be written"
    gosu postgres bash "$0" "$@" || exit 1
    [ ! -d /backups/files ] || { cp -ru --preserve=timestamps /backups/files/. /files/ && chown -R 10001:10001 /files; } ||
        give_up "the kept margin files could not be put back"
    exit 0
fi

until=${1:-}
! pg_isready -q -h /var/run/postgresql || give_up "the database is running. First: docker compose stop"
if [ -n "$until" ]; then
    until=$(date -d "$until" "+%Y-%m-%d %H:%M:%S%:z" 2>/dev/null) || give_up "\"$1\" is not a time, write it as \"2026-12-29 14:30\""
fi
copy=$(copies | while read -r one; do
    [ -n "$until" ] && [ "$(date -d "$(time_of "$one")" +%s)" -gt "$(date -d "$until" +%s)" ] || echo "$one"
done | tail -1)
[ -n "$copy" ] || give_up "there is no copy${until:+ from before $until}"

echo "restoring the copy of $(time_of "$copy") and the changes since${until:+ until $until}"
attempt=restored-$(name_now)
trial=$PLACE/$attempt
trap 'stop_recovered; rm -rf -- "/var/lib/postgresql/18/${attempt:?}"' EXIT
recover "$copy" "$trial" "$until" ||
    give_up "it was not possible, and the present database is as it was: $(tail -1 "$said")"
# the password of this installation counts, also when the copy comes from another one
in_scratch -v password="$(cat /run/secrets/db_owner_password)" <<< "ALTER ROLE app_owner PASSWORD :'password';" ||
    give_up "the password could not be set, and the present database is as it was"
last=$(in_scratch -c "SELECT to_char(max(ended_at), 'YYYY-MM-DD HH24:MI:SS') FROM day_cycle.run")
stop_recovered || give_up "the restored database did not end cleanly, and the present one is as it was"

if [ -d $DATA ]; then
    aside=$PLACE/set-aside-$(name_now)
    mv $DATA "$aside" || give_up "the present database could not be set aside"
    echo "the database from before is in $aside: delete it when all is well"
fi
mv "$trial/data" $DATA || give_up "the restored database could not be put in place"
echo "done. The last job in it ended at ${last:-an unknown time}. Start everything: docker compose up -d"
