# fetch-change.sh FOLDER NAME TARGET: gives a recovering database one file with changes. Not finding it means that there are
# no more, so that is no error worth a line.
file=$1/$2
if [ -f "$file" ]; then
    exec cp "$file" "$3"
elif [ -f "$file.gz" ]; then
    exec gzip -dc "$file.gz" > "$3"
elif [ -f "$file.partial" ]; then
    # the one that is being written: what is in it already counts
    exec cp "$file.partial" "$3"
fi
exit 1
