# fetch-change.sh FOLDER NAME TARGET: gives a recovering database one file with changes. Not finding it means that there are
# no more, so that is no error worth a line. One that is damaged, or missing before a later one, ends the recovery: the
# database would take it for the end otherwise, and nobody would know that everything after it is missing.
folder=$1
name=$2
target=$3
file=$folder/$name

# Whether there are later changes. The first eight digits stay the same within one history of a database.
is_followed() {
    local one
    [ ${#name} -eq 24 ] || return 1
    for one in "$folder/${name:0:8}"????????????????*; do
        [[ ! ${one##*/} > $name ]] || return 0
    done
    return 1
}

# The second look is for a file that was finished during the first one.
for _ in 1 2; do
    if [ -f "$file" ]; then
        cp "$file" "$target" && exit 0
    elif [ -f "$file.gz" ]; then
        gzip -dc "$file.gz" > "$target" && exit 0
    elif [ -f "$file.partial" ]; then
        # the one that is being written: what is in it already counts
        cp "$file.partial" "$target" && exit 0
    elif [ -f "pg_wal/$name" ] || ! is_followed; then
        exit 1
    fi
done
# more than 125 is what PostgreSQL does not take for the end
exit 200
