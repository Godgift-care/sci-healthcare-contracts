#!/usr/bin/env bash
# Regenerate contracts/<crate>/fixtures/event_xdr/*.hex from the events each
# crate's test suite actually publishes.
#
# Run this only after reviewing that a changed event's XDR is an intentional
# shape change, not a regression — these are golden files.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

crates=(registry voucher receipt sponsor faucet)

for crate in "${crates[@]}"; do
    echo "refreshing contracts/${crate}/fixtures/event_xdr"
    UPDATE_EVENT_XDR_FIXTURES=1 cargo test -p "sci-${crate}" --lib
done
