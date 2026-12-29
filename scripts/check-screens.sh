#!/usr/bin/env bash
# The checks of the screens: licences, known faults of packages, types, lints, unused code, tests, build. Needs the Node
# version in ui/.node-version.
set -euo pipefail
cd "$(dirname "$0")/../ui"

npm ci --no-audit --no-fund
npm run licences
npm audit --audit-level=high

# they do not depend on each other
pids=()
for check in typecheck lint unused build; do
    npm run -s "$check" &
    pids+=($!)
done
# the tests read times as a person in India sees them
TZ=Asia/Kolkata npm run -s test &
pids+=($!)
for pid in "${pids[@]}"; do wait "$pid"; done
