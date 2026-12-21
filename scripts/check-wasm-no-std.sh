#!/usr/bin/env bash
set -euo pipefail

for manifest in contracts/*/Cargo.toml; do
  crate_dir="${manifest%/Cargo.toml}"
  if rg -q '^(#!\[no_std\]|#!\[cfg_attr\(.*no_std)' "$crate_dir/src"; then
    :
  elif [ -f "$crate_dir/src/lib.rs" ] && grep -q '#!\\[no_std\\]' "$crate_dir/src/lib.rs"; then
    :
  else
    echo "::error::${crate_dir} is missing #![no_std]"
    exit 1
  fi

  if grep -Eq 'extern[[:space:]]+crate[[:space:]]+std|use[[:space:]]+std::|std::|#!\[feature\(std' \
    "$manifest" "$crate_dir/src/lib.rs"; then
    echo "::error::${crate_dir} appears to enable or reference std"
    exit 1
  fi

done

SOROBAN_SDK_BUILD_SYSTEM_SUPPORTS_SPEC_SHAKING_V2=1 \
  RUSTFLAGS="-C panic=abort" cargo build --workspace \
  --target wasm32v1-none --release --locked
