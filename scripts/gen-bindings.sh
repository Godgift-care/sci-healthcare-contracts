#!/usr/bin/env bash
set -e

echo "Building contracts in release mode..."
cargo build --target wasm32v1-none --release

mkdir -p bindings/registry bindings/voucher bindings/receipt

echo "Generating TypeScript bindings..."
stellar contract bindings typescript \
  --wasm target/wasm32v1-none/release/sci_registry.wasm \
  --output-dir bindings/registry

stellar contract bindings typescript \
  --wasm target/wasm32v1-none/release/sci_voucher.wasm \
  --output-dir bindings/voucher

stellar contract bindings typescript \
  --wasm target/wasm32v1-none/release/sci_receipt.wasm \
  --output-dir bindings/receipt

echo "Bindings generated successfully."
