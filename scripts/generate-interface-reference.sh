#!/usr/bin/env bash
#
# Generates the Markdown contract interface reference from the wasm interface
# specs, so integrators can read every function, type, error and event without
# opening the source or downloading a wasm.
#
# Usage:  ./scripts/generate-interface-reference.sh [spec-dir] [output-file]
#
#   spec-dir     Directory holding sci_<contract>.json specs (default: dist).
#                When it has no specs yet, the wasm there is built if needed
#                and export-specs.sh extracts the specs first.
#   output-file  Markdown file to write (default:
#                docs/developers/interface-reference.md).
#
# Environment:
#   INTERFACE_REFERENCE_VERSION  Version shown in the generated page. Defaults
#                                to the workspace crate version.
#
# What breaks if this is wrong: the published reference describes a different
# ABI than the released wasm, and generated client bindings call functions the
# contract does not expose.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="${1:-$ROOT/dist}"
OUTPUT="${2:-$ROOT/docs/developers/interface-reference.md}"

die() {
  printf 'error: %s\n' "$1" >&2
  exit 1
}

case "$DIST" in
/*) ;;
*) DIST="$PWD/$DIST" ;;
esac

command -v python3 >/dev/null || die "python3 is required to render the interface reference"

if ! compgen -G "$DIST/sci_*.json" >/dev/null; then
  if ! compgen -G "$DIST/sci_*.wasm" >/dev/null; then
    "$ROOT/scripts/build-wasm.sh" "$DIST" >/dev/null
  fi
  "$ROOT/scripts/export-specs.sh" "$DIST" >/dev/null
fi

VERSION="${INTERFACE_REFERENCE_VERSION:-$(awk -F'"' '/^version = / {print $2; exit}' "$ROOT/Cargo.toml")}"
[ -n "$VERSION" ] || die "could not read the workspace version from Cargo.toml"

case "$OUTPUT" in
/*) ;;
*) OUTPUT="$PWD/$OUTPUT" ;;
esac

printf '\n\033[1m==> %s\033[0m\n' "Rendering the contract interface reference"
python3 "$ROOT/scripts/interface-reference.py" \
  --specs-dir "$DIST" \
  --version "$VERSION" \
  --output "$OUTPUT"

printf '\nReference written to %s\n' "$OUTPUT"
