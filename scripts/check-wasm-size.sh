#!/usr/bin/env bash
#
# Checks every compiled contract against the Soroban deployment size limit and,
# when a baseline is given, against its size on main.
#
# Usage:  ./scripts/check-wasm-size.sh <dist-dir> [baseline-file]
#
#   dist-dir       directory from ./scripts/build-wasm.sh (holds *.wasm)
#   baseline-file  `name bytes` lines from a main build; omit to check only
#                  the deployment limit
#
# Environment:
#   MAX_WASM_BYTES      Soroban contract_max_size_bytes (default 131072)
#   MAX_GROWTH_PCT      allowed growth over main, percent (default 5)
#
# The script exits non-zero if any contract is over the deployment limit,
# or is more than MAX_GROWTH_PCT larger than its size in the baseline.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/lib.sh
source "$ROOT/scripts/lib.sh"

usage() {
  cat <<'EOF'
Usage: ./scripts/check-wasm-size.sh <dist-dir> [baseline-file]

Checks each compiled .wasm against the Soroban deployment limit (131072 bytes)
and, when a baseline file is given, against the contract sizes on main.
Fails if any contract exceeds the limit or grows more than 5% over main.

baseline-file lines have the form:  sci_registry.wasm 56676
EOF
}

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  usage
  exit 0
fi

DIST="${1:-}"
[ -n "$DIST" ] || {
  usage >&2
  exit 2
}
[ -d "$DIST" ] || die "dist directory not found: $DIST"

BASELINE="${2:-}"
if [ -n "$BASELINE" ] && [ ! -f "$BASELINE" ]; then
  die "baseline file not found: $BASELINE"
fi

MAX_WASM_BYTES="${MAX_WASM_BYTES:-131072}"
MAX_GROWTH_PCT="${MAX_GROWTH_PCT:-5}"

declare -A BASELINE_SIZE=()
if [ -n "$BASELINE" ]; then
  while read -r name size _; do
    [ -n "${name:-}" ] || continue
    case "$size" in
    '' | *[!0-9]*)
      die "bad baseline line for $name: $size"
      ;;
    esac
    BASELINE_SIZE["$name"]="$size"
  done <"$BASELINE"
fi

found=0
failed=0
printf '%-24s %10s %10s %10s %8s %s\n' "Contract" "Bytes" "Limit" "Main" "Growth" "Status"
for wasm in "$DIST"/*.wasm; do
  [ -f "$wasm" ] || continue
  found=$((found + 1))
  name="$(basename "$wasm")"
  size="$(wc -c <"$wasm" | tr -d ' ')"
  main="${BASELINE_SIZE[$name]:-}"
  status="ok"
  growth="n/a"
  if [ "$size" -gt "$MAX_WASM_BYTES" ]; then
    status="OVER LIMIT"
    failed=1
  fi
  if [ -n "$main" ] && [ "$main" -gt 0 ]; then
    if [ "$size" -gt "$main" ]; then
      excess=$((size - main))
      if [ $((excess * 100)) -gt $((main * MAX_GROWTH_PCT)) ]; then
        status="GROWTH >${MAX_GROWTH_PCT}%"
        failed=1
      fi
      # Bash has no floating point; show two decimal places from basis points.
      delta_bp=$((excess * 10000 / main))
      growth="+$((delta_bp / 100)).$(printf '%02d' $((delta_bp % 100)))%"
    else
      growth="0.0%"
    fi
  elif [ -z "$main" ]; then
    growth="new"
  fi
  main_display="${main:-—}"
  printf '%-24s %10d %10d %10s %8s %s\n' "$name" "$size" "$MAX_WASM_BYTES" "$main_display" "$growth" "$status"
done

[ "$found" -gt 0 ] || die "no .wasm files found in $DIST"

if [ "$failed" -ne 0 ]; then
  printf '\n::error::contract size check failed: a contract exceeds %d bytes or grew more than %d%% over main\n' \
    "$MAX_WASM_BYTES" "$MAX_GROWTH_PCT" >&2
  exit 1
fi
printf '\nAll %d contracts pass the %d-byte limit and the %d%% growth check.\n' \
  "$found" "$MAX_WASM_BYTES" "$MAX_GROWTH_PCT"
