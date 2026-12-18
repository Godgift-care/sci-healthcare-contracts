#!/usr/bin/env bash
#
# Writes a CycloneDX SBOM for every contract: the crates, versions, licences
# and checksums that go into its wasm.
#
# Usage:  ./scripts/generate-sbom.sh [dist-dir]      (default: dist)
#
# Output: <dist-dir>/sci_<contract>.cdx.json, and <dist-dir>/SHA256SUMS
#         rewritten to cover every file when the directory already has one
#
# Resolved from Cargo.lock for the wasm target, without dev-dependencies, so it
# lists what is compiled for the contract and not what its tests use. Build
# dependencies and proc macros are included: they run while the wasm is built.
#
# The cargo-cyclonedx version is pinned in .github/workflows/ci.yml and
# .github/workflows/release.yml (0.5.10).
#
# What breaks if this is wrong: someone checking whether a release is affected
# by an advisory gets the wrong answer.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/lib.sh
source "$ROOT/scripts/lib.sh"

DIST="${1:-$ROOT/dist}"

require_command cargo-cyclonedx "Install it: cargo install --locked cargo-cyclonedx --version 0.5.10"
require_command jq "Install jq: https://jqlang.github.io/jq/"

mkdir -p "$DIST"
DIST="$(cd "$DIST" && pwd)"

# The tool writes next to each Cargo.toml; nothing is left behind on failure.
cleanup() { rm -f "${ROOT:?}"/contracts/*/*.cdx.json; }
trap cleanup EXIT

say "Generating the SBOMs"
(
  cd "$ROOT"
  # Fails if Cargo.lock is out of date, rather than describing other versions.
  cargo metadata --locked --format-version 1 >/dev/null
  cargo cyclonedx --format json --spec-version 1.5 --all --target wasm32v1-none
)

for manifest in "$ROOT"/contracts/*/Cargo.toml; do
  # Only crates that build a wasm are released; the shared ones are components.
  grep -q '"cdylib"' "$manifest" || continue
  contract="$(basename "$(dirname "$manifest")")"
  sbom="$DIST/sci_$contract.cdx.json"
  mv -f "$ROOT/contracts/$contract/sci-$contract.cdx.json" "$sbom"
  jq -e '.bomFormat == "CycloneDX" and any(.components[]; .name == "soroban-sdk")' \
    "$sbom" >/dev/null || die "$sbom does not list the contract's dependencies"
  printf '  %s (%s components)\n' "$(basename "$sbom")" "$(jq '.components | length' "$sbom")"
done

if [ -f "$DIST/SHA256SUMS" ]; then
  say "Checksums"
  (
    cd "$DIST"
    shopt -s nullglob
    sums="$(sha256sum ./*.wasm ./*.json)"
    printf '%s\n' "$sums" >SHA256SUMS
    cat SHA256SUMS
  )
fi

say "SBOMs written to $DIST"
