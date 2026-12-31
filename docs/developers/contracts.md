# Developing Contracts & TypeScript Bindings

## Overview
This repository contains the Soroban smart contracts for SCI Healthcare (registry, voucher, and receipt).

## Generating TypeScript Bindings
To ensure interface parity between the smart contracts and frontend consumption, typed TypeScript bindings are generated from the compiled WASM files.

Run the generation script locally:
```bash
./scripts/gen-bindings.sh
```

The output will be updated in the `bindings/` directory. CI checks that committed bindings match the latest compiled contract specifications.
