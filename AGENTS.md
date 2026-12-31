# AGENTS.md

How to build, test and demo this repository, for people and coding agents.

## The one command

```bash
./scripts/demo.sh
```

It deploys this commit's contracts to Stellar **testnet** with five fresh
Friendbot accounts (admin, USDC issuer, clinic, attester, funder) and runs
both outcomes of a care voucher on chain, printing a stellar.expert link for
every transaction. About seven minutes, most of it the first Rust build.
Output: `demo-out/<run>/receipt.json` and `demo-out/<run>/demo.log`. It exits
non-zero if any step fails or the books do not balance.

No environment variables and no secrets are needed. Optional:
`DEMO_WINDOW` (dispute window in seconds, default 20) and `DEMO_OUT`
(output directory).

## Prerequisites

| Tool | Version | Install |
| --- | --- | --- |
| Rust | 1.96.0 with `wasm32v1-none` (pinned in `rust-toolchain.toml`, rustup installs it on first use) | <https://rustup.rs> |
| Stellar CLI | 27 or newer (CI pins 27.1.0) | <https://developers.stellar.org/docs/tools/cli> |
| wasm-opt | binaryen 133 (other versions work but give different bytes) | <https://github.com/WebAssembly/binaryen/releases> or `cargo install wasm-opt` |
| curl, bash | any | Windows: Git Bash or WSL |

## Checks CI runs

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # ~900 tests
./scripts/build-wasm.sh dist                 # reproducible, size-checked wasm
./scripts/check-wasm-size.sh dist            # every contract under 131,072 bytes
```

## Layout

- `contracts/registry`: clinics, services, attesters, verification
- `contracts/voucher`: escrow and the voucher lifecycle
- `contracts/receipt`: non-transferable care receipts
- `contracts/sponsor`: optional matching funds for sponsors
- `contracts/faucet`: testnet-only USDC faucet
- `contracts/common`: shared helpers (errors, TTL, pause, retry)
- `tools/spec-shake`: host tool `build-wasm.sh` uses to drop unused spec entries
- `scripts/`: build, deploy, seed, verify and the demo
- `deployments/testnet.env`: the long-lived testnet deployment the hosted app uses

## Conventions

- Every user-visible change gets a line in `CHANGELOG.md` under Unreleased (CI checks).
- Contract test snapshots under `contracts/*/test_snapshots` are committed;
  regenerate them by running the tests, and refresh storage counts with
  `./scripts/refresh-storage-counts.sh` when a read/write count changes on purpose.
- Regenerate `docs/developers/interface-reference.md` with
  `./scripts/generate-interface-reference.sh dist` using Stellar CLI 27.1.0.
