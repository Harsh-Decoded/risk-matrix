#!/usr/bin/env bash
# The code checks: format, lints, tests. The tests include the module rules (crates/architecture) and those that need a
# database: this script starts one in Docker for them, or uses the one in DATABASE_URL.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -z "${DATABASE_URL:-}" ]; then
    # in memory and without waiting for a disk, because nothing in it has to last
    database=$(docker run -d --rm --tmpfs /var/lib/postgresql -e POSTGRES_PASSWORD=test -p 127.0.0.1::5432 \
        postgres:18.7-trixie -c fsync=off -c full_page_writes=off)
    trap 'docker stop --time 1 "$database" >/dev/null' EXIT
    export DATABASE_URL="postgres://postgres:test@$(docker port "$database" 5432/tcp)/postgres"
fi

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
if [ -n "${database:-}" ]; then
    # asked over the network, which PostgreSQL opens only when it has finished setting itself up
    timeout 60 sh -c "until docker exec $database pg_isready -q -h 127.0.0.1; do sleep 0.5; done"
fi
cargo test --workspace --locked -- --include-ignored
