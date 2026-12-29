#!/bin/sh
# Make a certificate for HTTPS, for the names and addresses that people type into the browser:
#   infra/certificate.sh risk.example 192.0.2.10
# Browsers warn about it until infra/https/certificate.pem is installed as trusted on each computer. If the office has its
# own certificate authority, put its two files there instead: certificate.pem with the chain, and key.pem.
set -eu
if [ $# -eq 0 ]; then
    echo "usage: $0 NAME_OR_ADDRESS..." >&2
    exit 2
fi
cd "$(dirname "$0")"

mkdir -p -m 755 https
if [ -e https/key.pem ] || [ -e https/certificate.pem ]; then
    echo "infra/https already has a certificate. Move it away first." >&2
    exit 1
fi
names=""
for name in "$@"; do
    case $name in
        *[!0-9.]*) kind=DNS ;;
        *) kind=IP ;;
    esac
    names="$names${names:+,}$kind:$name"
done
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 825 -subj "/CN=$1" \
    -addext "subjectAltName=$names" -addext "extendedKeyUsage=serverAuth" -addext "basicConstraints=critical,CA:FALSE" \
    -keyout https/key.pem -out https/certificate.pem 2>/dev/null
# the program in the container has a user of its own, which must be able to read the key
chmod 444 https/key.pem https/certificate.pem
echo "created infra/https/certificate.pem for $*. Set APP_WEB_ADDRESS in infra/.env, then: docker compose up -d web"
