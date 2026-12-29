#!/bin/sh
# Prepare this folder for the first start: settings file, passwords, folders. Safe to run again: it never
# replaces anything that exists.
set -eu
cd "$(dirname "$0")"

if [ ! -e .env ]; then
    cp .env.example .env
    echo "created infra/.env: fill in the feeds and folders"
fi
mkdir -p shares/day-files settings/mcx https
# the backup has a user of its own and lets nobody else read what it writes there
[ -d backups ] || mkdir -m 1777 backups

# Only the owner can enter the folder. The files inside must be readable for the containers' own users.
mkdir -p -m 700 secrets
for name in db_owner_password db_app_password db_backup_password; do
    if [ ! -s "secrets/$name" ]; then
        od -An -N32 -tx1 /dev/urandom | tr -cd '0-9a-f' > "secrets/$name"
        chmod 444 "secrets/$name"
        echo "created infra/secrets/$name"
    fi
done
