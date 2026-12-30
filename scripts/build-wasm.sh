#!/usr/bin/env bash
#
# Builds the contracts the one way the release, the deployment and the
# verification all agree on.
#
# Usage:  ./scripts/build-wasm.sh [output-dir]      (default: dist)
#
# Output: <output-dir>/sci_<contract>.wasm and <output-dir>/SHA256SUMS
#
# Reproducibility rules, in the order they matter:
#
#   1. Each contract is built on its own as a cdylib only, the way
#      `stellar contract build` does it (`cargo rustc --crate-type=cdylib`).
#      The crates also declare `rlib` so they can be imported by tests;
#      building both crate types at once defeats the release profile's LTO
#      and made sci_voucher.wasm a third larger. Building per package also
#      means each contract gets only the soroban-sdk features it asks for.
#   2. The toolchain is pinned in rust-toolchain.toml (1.96.0) and the
#      release profile is fixed in the workspace Cargo.toml.
#   3. The cargo registry path is remapped out of the artefact. The Soroban
#      SDK embeds the absolute path of its own source in panic messages, so
#      without this the wasm carries the builder's home directory and two
#      machines never agree on the hash.
#   4. Unused spec entries are shaken out by tools/spec-shake, the step
#      stellar-cli performs after `contract build`.
#   5. The result is optimised with wasm-opt -Oz, the same way the Stellar
#      toolchain optimises contracts. The binaryen version is pinned in
#      .github/workflows/release.yml.
#
# What breaks if this is wrong: the deployed contract stops matching the
# released one, and "the code on GitHub is the code on chain" stops being
# checkable.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/lib.sh
source "$ROOT/scripts/lib.sh"

TARGET="wasm32v1-none"
# Pinned in .github/workflows/release.yml. A different binaryen can produce
# different bytes, so the script warns when it sees another one.
WASM_OPT_VERSION="133"

usage() {
  cat <<'EOF'
Usage: ./scripts/build-wasm.sh [-h|--help] [output-dir]

Builds all contracts to output-dir (default: dist) using the pinned toolchain
and wasm-opt version so the result matches the released artefact.

Options:
  -h, --help    Show this message and exit.
  output-dir    Directory for .wasm files and SHA256SUMS (default: dist).
EOF
}

OUT_ARG=""
while [ $# -gt 0 ]; do
  case "$1" in
  -h | --help)
    usage
    exit 0
    ;;
  -*) die "unknown option: $1" ;;
  *)
    if [ -z "$OUT_ARG" ]; then OUT_ARG="$1"; else die "unexpected argument: $1"; fi
    shift
    continue
    ;;
  esac
  shift
done
OUT="${OUT_ARG:-$ROOT/dist}"

require_command cargo "Install Rust: https://rustup.rs"
require_command wasm-opt "Install binaryen ${WASM_OPT_VERSION} (https://github.com/WebAssembly/binaryen/releases) or 'cargo install wasm-opt'."

WASM_OPT_ACTUAL="$(wasm-opt --version 2>/dev/null | awk '{print $2}')"
if [ "$WASM_OPT_ACTUAL" != "$WASM_OPT_VERSION" ]; then
  printf 'warning: wasm-opt %s is installed, the release is built with %s. The optimised bytes may differ.\n' \
    "${WASM_OPT_ACTUAL:-unknown}" "$WASM_OPT_VERSION" >&2
fi

# The registry directory name carries a hash that depends on the cargo
# version, so it is discovered rather than hard-coded. Every registry the
# toolchain has unpacked is remapped to the same fixed prefix.
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
REMAP=""
# Use a fixed remapping for the entire cargo home to ensure reproducibility.
# The cargo home contains registry/index and registry/cache which may have
# non-deterministic timestamps. We remap the entire cargo home to a fixed prefix.
if [ -d "$CARGO_HOME_DIR" ]; then
  REMAP="--remap-path-prefix=$CARGO_HOME_DIR=cargo-home"
fi
[ -n "$REMAP" ] || printf 'warning: no cargo home found under %s; the build may embed local paths.\n' "$CARGO_HOME_DIR" >&2

say "Building contracts ($TARGET, release profile)"
(
  cd "$ROOT"
  # RUSTFLAGS changes the crate hash, so this is a separate build from a
  # plain `cargo build`.
  # soroban-sdk 29 refuses to build a contract unless the build system
  # declares it does its own spec shaking; stellar-cli 25.2+ sets this. We
  # build with plain cargo and wasm-opt, so set it here: the release, the
  # deployment and CI all go through this script and get the same bytes.
  for manifest in contracts/*/Cargo.toml; do
    grep -q '"cdylib"' "$manifest" || continue
    pkg="$(awk -F'"' '/^name = / {print $2; exit}' "$manifest")"
    SOROBAN_SDK_BUILD_SYSTEM_SUPPORTS_SPEC_SHAKING_V2=1 RUSTFLAGS="${RUSTFLAGS:-}$REMAP" \
      cargo rustc --package "$pkg" --crate-type=cdylib --target "$TARGET" --release --locked
  done
)

# The promise above has to be kept: drop the spec entries for types and
# events the contract never uses, as stellar-cli does after a build.
# Without it sci_voucher.wasm is over the 131,072-byte deploy limit.
say "Shaking contract specs"
SHAKE_TARGET="$ROOT/target/spec-shake"
(
  cd "$ROOT/tools/spec-shake"
  CARGO_TARGET_DIR="$SHAKE_TARGET" cargo build --release --locked --quiet
)
SHAKE="$SHAKE_TARGET/release/spec-shake"
SHAKEN="$ROOT/target/$TARGET/shaken"
mkdir -p "$SHAKEN"
rm -f "$SHAKEN"/*.wasm
for wasm in "$ROOT/target/$TARGET/release/"*.wasm; do
  [ -f "$wasm" ] || continue
  "$SHAKE" "$wasm" "$SHAKEN/$(basename "$wasm")" | sed 's|^.*/||; s|^|  |'
done

say "Optimising"
mkdir -p "$OUT"
rm -f "$OUT"/*.wasm "$OUT/SHA256SUMS"
for wasm in "$SHAKEN/"*.wasm; do
  [ -f "$wasm" ] || continue
  name="$(basename "$wasm")"
  wasm-opt -Oz "$wasm" -o "$OUT/$name"
  printf '  %s\n' "$name"
done

say "Checksums"
(cd "$OUT" && sha256sum ./*.wasm >SHA256SUMS && cat SHA256SUMS)

say "Built into $OUT"
