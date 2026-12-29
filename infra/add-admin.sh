#!/bin/sh
# Make an administrator, or let one in again who forgot the password: infra/add-admin.sh NAME
# Every other user is made on the page Users and roles.
set -eu
if [ $# -ne 1 ]; then
    echo "usage: $0 NAME" >&2
    exit 2
fi
cd "$(dirname "$0")"

trap 'stty echo 2>/dev/null || true' EXIT
printf 'Password (8 characters, three of: small letters, capitals, digits, others): '
stty -echo
IFS= read -r password
printf '\nThe same again: '
IFS= read -r again
stty echo
echo
if [ "$password" != "$again" ]; then
    echo "The two are not the same." >&2
    exit 1
fi
printf '%s' "$password" | docker compose exec -T web app add-admin "$1"
