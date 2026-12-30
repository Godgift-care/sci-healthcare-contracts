<p align="center">
  <a href="https://github.com/Godgift-care/sci-healthcare-contracts/actions/workflows/ci.yml">
    <img src="https://github.com/Godgift-care/sci-healthcare-contracts/actions/workflows/ci.yml/badge.svg" alt="CI" />
  </a>
  <a href="https://github.com/Godgift-care/sci-healthcare-contracts/actions/workflows/ci.yml?query=job%3Acoverage">
    <img src="https://github.com/Godgift-care/sci-healthcare-contracts/actions/workflows/ci.yml/badge.svg?job=coverage" alt="coverage" />
  </a>
  <a href="https://scorecard.dev/viewer/?uri=github.com/Godgift-care/sci-healthcare-contracts">
    <img src="https://api.scorecard.dev/projects/github.com/Godgift-care/sci-healthcare-contracts/badge" alt="OpenSSF Scorecard" />
  </a>
  <img src="https://img.shields.io/badge/soroban--sdk-27.0.6-blue" alt="soroban-sdk 27.0.6" />
  <img src="https://img.shields.io/badge/rust-1.96-orange" alt="rust 1.96" />
  <img src="https://img.shields.io/badge/license-Apache--2.0-green" alt="Apache 2.0" />
  <img src="https://img.shields.io/badge/tests-195%20passing-brightgreen" alt="195 tests" />
</p>

# SCI Healthcare — Contracts | [Documentation](https://godgift-care.github.io/sci-healthcare-contracts/)

> **Live:** [App](https://sci-healthcare.vercel.app) · [API](https://sci-healthcare-api.onrender.com/stats) · [Docs](https://godgift-care.github.io/sci-healthcare-contracts/) · [Contracts on testnet](https://stellar.expert/explorer/testnet/contract/CBPUQN6CNJCNGPKNEXB7UM4T7RINKQB7HQI5CXEOSQ5EFRHE4G4VKPSQ)
>
> The API runs on Render's free tier and sleeps after ~15 minutes idle; the first
> request may take 30–60 seconds to wake it.

Soroban contracts for prepaid, purpose-bound care vouchers on Stellar.



Someone funds a voucher for a specific clinic and a specific service. The money sits in escrow and is released only once an independent attester confirms the care was delivered. If it never happens, the funder gets it back. The funder does not have to be the patient: a relative sending money from abroad uses exactly the same path, which is the point: a remittance that can only be spent on the care it was sent for.

**No patient health information ever touches the ledger.** Vouchers carry a coarse service category and an opaque beneficiary reference, never a diagnosis, a result, or a name.

## For Stellar Hacks: Full Orbit judges

**What it is.** Care vouchers on Stellar: money sent for one service at one verified clinic, held in a Soroban escrow and released only after an independent attester confirms the care happened. If the care never happens, or the funder wins a dispute, the money goes back to the funder. The fee is split exactly between the attester and the protocol.

**Who it is for.** People abroad who send money home to pay for a relative's care, and want it spent on that care and nothing else. The demo uses a fictional clinic in Lagos, Nigeria, where most health spending is paid out of pocket. Also clinics that want to be paid upfront in USDC, and NGOs or sponsors who want to match care spending without handling cash.

**How to run it.** With Rust, the Stellar CLI (27+) and wasm-opt installed ([prerequisites](AGENTS.md#prerequisites)):

```bash
git clone https://github.com/Godgift-care/sci-healthcare-contracts && cd sci-healthcare-contracts
./scripts/demo.sh
```

No environment variables, no secrets, no hosted services. In about seven minutes it:

1. creates five testnet accounts with Friendbot (admin, USDC issuer, clinic, attester, funder),
2. builds this commit's five contracts and deploys them to testnet (`deploy.sh`), all under the 131,072-byte limit,
3. registers and verifies a clinic, lists two services and authorises an attester,
4. **story 1:** the funder escrows 3 USDC; the clinic claims; the attester confirms. A settle inside the dispute window is **refused by the contract**. After the window it settles: clinic 2.97, attester 0.015, protocol 0.015, and the receipt book mints a care receipt,
5. **story 2:** a second voucher is claimed and attested, the funder disputes, and the resolution returns the full 1 USDC to the funder,
6. checks that `escrow_summary` is back to zero, prints a stellar.expert link for every transaction, and writes `demo-out/<run>/receipt.json`. It fails loudly if any amount is off.

**On-chain evidence from a reference run** (commit `a90f86ca`, 2026-12-30; full record in [docs/demo/reference-run.json](docs/demo/reference-run.json)):

| What | On testnet |
| --- | --- |
| registry contract | [`CADYZPBUTLL3CHMZN2PBXD5L6DAV3GSU6JB7RZNZC4TSMLJWUZYMYRPE`](https://stellar.expert/explorer/testnet/contract/CADYZPBUTLL3CHMZN2PBXD5L6DAV3GSU6JB7RZNZC4TSMLJWUZYMYRPE) |
| voucher contract | [`CBDDBO4TZQ4ZY6PYJIF7BZ4HO45IWNJPNFSKYHSTTLJGHALHG72XYFUV`](https://stellar.expert/explorer/testnet/contract/CBDDBO4TZQ4ZY6PYJIF7BZ4HO45IWNJPNFSKYHSTTLJGHALHG72XYFUV) |
| receipt contract | [`CCEHONV2VS6DNEWI5SH4BSE4QKP3ZE6XLYAM7D4S2WZ7O3LQOUOL4PBG`](https://stellar.expert/explorer/testnet/contract/CCEHONV2VS6DNEWI5SH4BSE4QKP3ZE6XLYAM7D4S2WZ7O3LQOUOL4PBG) |
| sponsor contract | [`CAT2DXRX6W7MQT3DTXEQ6JXJYDQQ7BUIO6KEY254TTSAHF2HPOOYAXIE`](https://stellar.expert/explorer/testnet/contract/CAT2DXRX6W7MQT3DTXEQ6JXJYDQQ7BUIO6KEY254TTSAHF2HPOOYAXIE) |
| usdc contract | [`CD3NBW4AYBTA3EJXO63EFCKRVU3COILXWC4Q4AXINFXWIH5D5I6RQYFU`](https://stellar.expert/explorer/testnet/contract/CD3NBW4AYBTA3EJXO63EFCKRVU3COILXWC4Q4AXINFXWIH5D5I6RQYFU) |
| issuer mints 10 USDC to the funder | [`164bbeff945c86cc…`](https://stellar.expert/explorer/testnet/tx/164bbeff945c86cc6a69de971cb19cbc06ef3564a14edc9a300fb55a88253f93) |
| clinic registers (pending) | [`3e87f2565cc27c01…`](https://stellar.expert/explorer/testnet/tx/3e87f2565cc27c01f9fc1805c8a4d2290f75db47fc497a55d2e048cf26bf62a2) |
| admin verifies the clinic (active) | [`a7d6f6f297b3391a…`](https://stellar.expert/explorer/testnet/tx/a7d6f6f297b3391a6289ec9fd1bb65e6582d38c021bb1106c7310fad50f6030f) |
| clinic lists service 101 at 3 USDC | [`108fe40557f2ed29…`](https://stellar.expert/explorer/testnet/tx/108fe40557f2ed29c0ec61153b05c66a85c7b567f62ae35ef933bc2a3486744a) |
| clinic lists service 202 at 1 USDC | [`e54ba352d1a633f6…`](https://stellar.expert/explorer/testnet/tx/e54ba352d1a633f62e22cf18592e6e81e87afcf31d9e7b2e3fc47d734b7c9345) |
| admin authorises an independent attester | [`7f049b05fa9592d6…`](https://stellar.expert/explorer/testnet/tx/7f049b05fa9592d649a41ae3c16c4b128cb0f1b489a426d398278f2fc40d9827) |
| funder escrows 3 USDC for service 101 | [`3f16c86bb882241d…`](https://stellar.expert/explorer/testnet/tx/3f16c86bb882241d3d5c4f8b63b71e309529c81363ec83ebe65db87fdd3c24ee) |
| clinic claims voucher #1 | [`1299f71c53720000…`](https://stellar.expert/explorer/testnet/tx/1299f71c53720000686716d8992ee3959334382da1953183f972b0385827a5f2) |
| attester confirms the consult happened | [`23a503a641f370e4…`](https://stellar.expert/explorer/testnet/tx/23a503a641f370e451d8743ef4d33f7f9f4d444cc0667b5c48dd49bae0d9d80d) |
| anyone settles voucher #1 | [`6595331c8c8f3068…`](https://stellar.expert/explorer/testnet/tx/6595331c8c8f3068bc91b116e3c1dc041b4ab61034c002e77f6db2d02089b0f7) |
| funder escrows 1 USDC for service 202 | [`8309fce96d0e9955…`](https://stellar.expert/explorer/testnet/tx/8309fce96d0e99550d35b4c3c3c5e50734f2874cb3efb4c1252e6e24900cb0cb) |
| clinic claims voucher #2 | [`4164d14780da7dc6…`](https://stellar.expert/explorer/testnet/tx/4164d14780da7dc695ccca20725b278f0d306694c3f75dafd2bc242a4b9272c6) |
| attester attests voucher #2 | [`405b432c742e1fab…`](https://stellar.expert/explorer/testnet/tx/405b432c742e1fab40c6fd2af275de2cf983b972a756ae69f517dd473c60ba04) |
| funder disputes inside the window | [`aef97f8146cc9693…`](https://stellar.expert/explorer/testnet/tx/aef97f8146cc96931e7a822794bfda4531d65dd25f7a1d2ae57a16a8422ea851) |
| admin upholds it: escrow back to funder | [`3a38177f2444931e…`](https://stellar.expert/explorer/testnet/tx/3a38177f2444931e8c92119f929cf7a6615328e274d09a35e20be4802e6938c2) |

**Checks.** `cargo test --workspace` runs ~900 tests (unit, property-based lifecycle, a randomized solvency invariant, migration and auth-matrix tests); region coverage is 95.75%. CI also checks fmt, clippy, reproducible wasm builds, wasm size, interface drift, typos and scripts. See [What CI checks](#what-ci-checks).

**What is real, and what is not yet.**

- Real: all escrow, payout, dispute and receipt logic runs in the Soroban contracts above. Nothing is simulated off-chain in the demo.
- Test money: USDC here is a test asset issued by the demo's own issuer account (or, in the hosted app, by the faucet contract).
- Trusted roles, stated plainly: the registry admin verifies clinics and authorises attesters, and resolves disputes. The admin can only send escrowed money to the funder or the clinic, never anywhere else (see [Trust model](#trust-model-stated-plainly)).
- The long-lived deployment the hosted app uses ([below](#deployed-on-stellar-testnet)) runs an older build of these contracts. `demo.sh` deploys the current code fresh so you can verify exactly what is in this repository.
- The hosted API ([sci-healthcare-backend](https://github.com/Godgift-care/sci-healthcare-backend)) runs on Render's free tier and may be asleep or unavailable. The demo does not use it. For the UI without a backend, run the [frontend](https://github.com/Godgift-care/sci-healthcare-frontend) with `npm run dev:mock`, which uses mock data, not the chain.

## Try it in five minutes

Everything runs on Stellar testnet with free test funds.

1. **Wallet.** Install [Freighter](https://freighter.app), switch it to **Testnet**, and press *Fund with Friendbot* to get test XLM.
2. **Trust the test USDC.** In Freighter: *Manage assets → Add an asset*, code `USDC`, issuer `GCKX5KAFVF7GLFZ3JWQGJ4F62RYYZU67PI3TACBGKVPJ73JELMI3L4KR`.
3. **Get test USDC.** Open the [app](https://sci-healthcare.vercel.app/my), connect, and press **Get 50 test USDC** (once a day per wallet, from the [faucet contract](contracts/faucet)).
4. **Fund care.** Open [Ikeja General Clinic](https://sci-healthcare.vercel.app/clinics/GBWBYKGC5OCRELVP5WHAKEMBSZMNUY3HOKVSYBQGLFNWWQHNH2SD53FZ), pick a service, enter any patient reference, press **Generate** for the key, check the fee quote, and sign. You land on your voucher's own page.
5. **Follow the lifecycle.** [Voucher #1](https://sci-healthcare.vercel.app/vouchers/1) is a seeded voucher the clinic has claimed and an attester has confirmed; its page shows each step with on-chain timestamps. Under **My vouchers** you can dispute a claimed voucher or refund an expired one.

Clinics and attesters must be verified by the registry admin, so those roles are played by seeded demo accounts. To try the clinic side, register a wallet under **Clinic desk** and open an issue asking for verification.

## Maintainers

<table align="center">
  <tr>
    <td align="center">
      <img src="https://github.com/adelekevat.png" width="140" alt="Maintainer" />
      <br /><br />
      <strong>Adeleke | Protocol &amp; Contracts</strong>
      <br /><br />
      <a href="https://github.com/adelekevat">adelekevat</a>
    </td>
  </tr>
</table>

## Deployed on Stellar Testnet

| Contract | Address |
| --- | --- |
| Registry | [`CAMU635NRFEHATJ6MTY5SI43IAZ43KHPFXAQDQAST2AHKCHLSGWHVE4V`](https://stellar.expert/explorer/testnet/contract/CAMU635NRFEHATJ6MTY5SI43IAZ43KHPFXAQDQAST2AHKCHLSGWHVE4V) |
| Voucher escrow | [`CBPUQN6CNJCNGPKNEXB7UM4T7RINKQB7HQI5CXEOSQ5EFRHE4G4VKPSQ`](https://stellar.expert/explorer/testnet/contract/CBPUQN6CNJCNGPKNEXB7UM4T7RINKQB7HQI5CXEOSQ5EFRHE4G4VKPSQ) |
| Care receipts | [`CBCJRI2BCZBMZNX77WWDC2NGSV4ZNAN5Q23XHYNBH6UTOQMPJHZGX5C7`](https://stellar.expert/explorer/testnet/contract/CBCJRI2BCZBMZNX77WWDC2NGSV4ZNAN5Q23XHYNBH6UTOQMPJHZGX5C7) |
| Test USDC (SAC) | [`CCRLJ7FEIKTR3GBT3VQQPSIJGRBO2WPNMVFKJDP6AYGJQWECOR4QVE5M`](https://stellar.expert/explorer/testnet/contract/CCRLJ7FEIKTR3GBT3VQQPSIJGRBO2WPNMVFKJDP6AYGJQWECOR4QVE5M) |
| Test USDC faucet (testnet only) | [`CCB25WG7DQ2CSNXPTOHZO2PDZ324FQPZLH3LSNCCLWYM3FEH52GEXC47`](https://stellar.expert/explorer/testnet/contract/CCB25WG7DQ2CSNXPTOHZO2PDZ324FQPZLH3LSNCCLWYM3FEH52GEXC47) |

### Are those contracts really this source?

Every release attaches the exact wasm that was built, with a `SHA256SUMS` file, and `./scripts/verify-deployments.sh` checks the contracts on chain against a local build:

```bash
./scripts/verify-deployments.sh testnet
```

It fetches each deployed wasm with `stellar contract fetch` and compares it with the build in two ways: the SHA-256 of the whole file, and the contract interface (functions, errors and events) as the Stellar host reads it.

**Result on testnet, checked on 2026-10-19 against `main`:**

| Contract | Same bytes | Same interface |
| --- | --- | --- |
| Registry | no | yes |
| Voucher escrow | no | **no** |
| Care receipts | no | yes |
| Test USDC faucet | no | yes |

Two separate things are going on, and only one of them is a problem:

- **The bytes differ everywhere, and that is expected.** The contracts on testnet were deployed from an older commit, built on a Windows machine with an unpinned pipeline. The Soroban SDK embeds the absolute path of its own source in its panic messages, so those artefacts carry that machine's paths and a different internal layout. [`scripts/build-wasm.sh`](scripts/build-wasm.sh) now pins the toolchain, takes the local path out of the artefact and optimises with the same `wasm-opt` the release uses, so a build made with it is byte-identical for every builder that uses the same toolchain and the same platform. The contracts on testnet predate that.
- **The voucher is genuinely older than this repository.** Its lifecycle events do not carry `service_code` and `amount` yet; that change is in the source but was never deployed. Redeploying the voucher with `./scripts/deploy.sh testnet --force` makes it match.

The full recipe, and what "byte-identical" does and does not cover, is in [docs/developers/contracts.md](docs/developers/contracts.md).

## Architecture

Three core contracts, one responsibility each: `registry` says who may bill, for what, and who may attest; `voucher` holds the escrow and runs the lifecycle; the receipt book keeps a non-transferable record of care that was paid for. The sponsorship desk (`sponsor`) and the testnet faucet sit on top and are optional.

```mermaid
flowchart LR
    funder([Funder])
    clinic([Clinic])
    attester([Attester])
    admin([Registry / voucher admin])
    anyone([Anyone, e.g. a keeper])
    org([Sponsor organisation])

    registry["registry<br/>providers, services, attesters"]
    voucher["voucher<br/>escrow and lifecycle"]
    receipt["receipt book<br/>non-transferable care records"]
    sponsor["sponsor<br/>sponsorship desk"]
    faucet["faucet<br/>testnet only"]
    token[("USDC<br/>SEP-41 token")]

    funder -. "create_voucher, redirect,<br/>reduce_amount, dispute" .-> voucher
    clinic -. "claim, claim_with_proof,<br/>decline" .-> voucher
    attester -. "attest" .-> voucher
    anyone -. "settle, refund" .-> voucher
    admin -. "resolve_dispute, resolve_split" .-> voucher
    clinic -. "register_provider, upsert_service,<br/>set_capacity, retire" .-> registry
    admin -. "set_provider_status,<br/>add_attester" .-> registry
    org -. "deposit, set_rules,<br/>match_voucher, withdraw" .-> sponsor
    funder -. "drip" .-> faucet

    voucher == "is_active_provider, get_service_price,<br/>is_service_available, get_capacity,<br/>is_attester" ==> registry
    voucher == "mint_with_created_at" ==> receipt
    voucher == "transfer, balance" ==> token
    sponsor == "create_voucher,<br/>voucher_summary" ==> voucher
    sponsor == "get_provider_country" ==> registry
    sponsor == "transfer, balance" ==> token
    faucet == "mint, set_admin" ==> token
```

Thick arrows are cross-contract calls, declared in [`contracts/voucher/src/interfaces.rs`](contracts/voucher/src/interfaces.rs) and [`contracts/sponsor/src/interfaces.rs`](contracts/sponsor/src/interfaces.rs), plus the standard token interface. Dotted arrows are calls a person or app signs; each is labelled with its main functions, and admin settings such as caps and handovers are left out. Only the voucher contract can `mint` a receipt: the receipt book names it as minter at initialisation.

`registry` and `receipt` hold no references and deploy first. `voucher` points at both and deploys last.

### Voucher lifecycle

```
                 claim              attest             settle
  Funded ──────────────> Claimed ───────────> Attested ────────> Settled
    │                       │                     │
    │ refund                │ dispute             │ dispute
    │ (expired or           ▼                     ▼
    │  clinic inactive)  Disputed <───────────────┘
    ▼                       │
 Refunded  <──── resolve ────┴──── resolve ────> Settled
    ▲
    └── refund (claimed, never attested, 7 days past expiry)
```

`settle` and `refund` are **permissionless** — a clinic never depends on the funder or an operator to get paid. For step-by-step cross-contract call flows across funding, claiming, attesting, settling, and disputing, see [Multi-contract sequence diagrams](docs/protocol/sequence-diagrams.md).

## Trust model, stated plainly

This is trust-*minimised*, not trustless. Whether care actually happened is an off-chain fact. The protocol narrows the room to cheat; it does not eliminate it.

- The contract **refuses an attestation from the provider being paid**, even if that provider holds an attester role. Separating who gets paid from who confirms delivery is the main check here.
- The funder gets a dispute window after attestation, before any money moves.
- Dispute resolution is a trusted human decision, scoped as narrowly as possible: the admin can only route already-escrowed funds to one of the two parties, never divert them elsewhere.

The reasoning behind these choices — why the provider cannot attest its own payment, why `settle` and `refund` are permissionless, why beneficiary references are HMACs rather than plain hashes, and why the contract has no general balance — is recorded in the [architecture decision records](docs/adr/). Read those before simplifying one of them away.

## Quick start

### Install Rust and the Stellar CLI

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add wasm32v1-none
cargo install --locked stellar-cli
```

`wasm-opt` (binaryen) is needed for the release build and for deploying; the
pinned release is [binaryen 133](https://github.com/WebAssembly/binaryen/releases/tag/version_133):

```bash
cargo install --locked wasm-opt   # or download the binaryen release above
```

### Build and test

```bash
git clone https://github.com/Godgift-care/sci-healthcare-contracts
cd sci-healthcare-contracts
cargo test                                    # 195 tests
cargo build --target wasm32v1-none --release  # three .wasm artifacts
./scripts/build-wasm.sh                       # the release build: optimised wasm + SHA256SUMS
```

`scripts/build-wasm.sh` is the build the release workflow and the deployment
use, so the wasm you build is the wasm that is released and deployed. See
[docs/developers/contracts.md](docs/developers/contracts.md) for the rules it
follows.

### Deploy to testnet

```bash
stellar keys generate --network testnet --fund sci-admin
stellar keys generate --network testnet --fund sci-issuer
./scripts/deploy.sh testnet --dry-run   # preview every command; sends nothing
./scripts/deploy.sh testnet             # deploys in dependency order and wires them up
./scripts/seed.sh testnet               # demo clinic, services, attester, vouchers
./scripts/deploy-faucet.sh              # testnet only: lets anyone get test USDC
```

`deploy.sh` writes every address to `deployments/testnet.env` and prints a copy-pasteable block for the app's environment. It refuses to overwrite an existing env file unless you pass `--force`, because replacing live addresses breaks the app and indexer. `scripts/test-deploy.sh` tests the refusal, `--force` and `--dry-run` paths.

## What CI checks

| Check | What it catches |
| --- | --- |
| `cargo fmt --all -- --check` | formatting drift |
| `cargo clippy --all-targets --all-features -- -D warnings` | lint warnings |
| `cargo test --all` | broken behaviour (195 tests) |
| `cargo llvm-cov` | contract lines the tests never reach |
| `cargo deny check` | dependencies with a known advisory or an incompatible licence |
| `./scripts/build-wasm.sh` | a contract that no longer compiles to wasm |
| `./scripts/check-wasm-size.sh` | a contract over the Soroban size limit or more than 5% larger than on main |
| `./scripts/test-deploy.sh` | deploy-script overwrite, `--force` and `--dry-run` regressions |
| [`changelog.yml`](.github/workflows/changelog.yml) | a pull request that changes `contracts/` without a `CHANGELOG.md` entry (maintainers can waive it with the `skip-changelog` label) |
| [`docs-site.yml`](.github/workflows/docs-site.yml) | a docs change that breaks the site build; on `main` and on release tags it publishes the versioned docs |
| [`scorecard.yml`](.github/workflows/scorecard.yml) | supply-chain posture as [OpenSSF Scorecard](https://scorecard.dev/viewer/?uri=github.com/Godgift-care/sci-healthcare-contracts) scores it (branch protection, pinned actions, token permissions, dangerous workflow patterns); weekly, on pushes to `main` and on demand, with each failed check listed under **Security → Code scanning** and the score behind the badge above |

**Coverage.** The `coverage` job prints the coverage table in the job output
and fails when the contract sources drop below the threshold. Today the
contracts are at **98.35% of lines** and **97.29% of regions**; the thresholds
in CI sit just under those numbers, at 98% and 95%. Test files are excluded:
the number that matters is how much of the contract code the tests reach.
Raise the threshold in the same pull request that adds the tests.

**Dependencies.** `cargo deny check` runs the RustSec advisory database, the
licence allow list, the duplicate and wildcard bans and the source allow list.
The policy lives in [`deny.toml`](deny.toml); there are no exceptions in it
today, and any future one has to carry a reason.

**Releases.** Pushing a `v*` tag builds the contracts, optimises them with
`wasm-opt -Oz` and attaches them to the GitHub release together with each
contract's JSON interface spec, a `SHA256SUMS` file and notes that explain how
to compare the hash with a deployed contract.

**Versioned docs.** The [docs site](https://godgift-care.github.io/sci-healthcare-contracts/) serves `main` at its root and a frozen copy for every release under `/<tag>/`, for example [`/v0.2.0/`](https://godgift-care.github.io/sci-healthcare-contracts/v0.2.0/), with [`/latest/`](https://godgift-care.github.io/sci-healthcare-contracts/latest/) pointing at the newest release. Each page carries a banner that says which version it describes, so someone integrating the deployed release does not read about functions that are only on `main`. Pushing a tag publishes its snapshot, and the release notes link to it. [`scripts/build-docs-site.sh`](scripts/build-docs-site.sh) builds the same site locally.

### Try it by hand in Stellar Lab

[Trying it by hand in Stellar Lab](docs/developers/stellar-lab.md) walks one voucher through fund, claim, attest and settle on testnet from a browser, one form per call, with nothing installed. It suits workshops: a facilitator deploys a copy from a GitHub Codespace and plays the admin, and everyone else uses only [Stellar Lab](https://lab.stellar.org).

### Run the lifecycle in TypeScript

[`examples/lifecycle.ts`](examples/lifecycle.ts) is the same journey as `seed.sh` — fund, claim, attest, settle — written with [`@stellar/stellar-sdk`](https://github.com/stellar/js-stellar-sdk) and local keys instead of the CLI, and it finishes the story: it waits out the dispute window, calls `settle`, and prints the receipt the contract minted.

```bash
# from the repository root — a short window lets one run reach settle
DISPUTE_WINDOW=60 ./scripts/deploy.sh testnet
cd examples && npm install
export ADMIN_SECRET=…                            # the seed of your deployment's admin
npm run lifecycle                                # fund → claim → attest → settle
npm run lifecycle -- settle <voucher-id>         # finish a voucher later, if the window is long
```

- Contract ids come from `deployments/testnet.env` (written by `deploy.sh`); `REGISTRY_CONTRACT_ID` and friends override it.
- `CLINIC_SECRET`, `ATTESTER_SECRET` and `FUNDER_SECRET` are optional — a missing one is generated, printed and friendbotted, so only `ADMIN_SECRET` is required. `ISSUER_SECRET` is needed only when the deployment has no faucet.
- Activation and attestation are admin-gated, so a full run needs a deployment you control; the shared ids in the table above belong to the maintainer's deployment.
- Node 18+ is required; the script polyfills the Web Crypto global that older Node versions hide from `tsx`.
- CI type-checks both examples and runs the keeper's unit tests, so they stay working.

### Run the settlement keeper

[`examples/keeper.ts`](examples/keeper.ts) asks the backend API which vouchers are due, reads each one from the chain, simulates `settle` or `refund`, and only then submits it. `settle` and `refund` are permissionless, so the keeper does not need a USDC trustline. Its account pays only in XLM: the transaction fee, plus the rent for the care receipt that each `settle` mints. A failed simulation, a status change or an open dispute window means the voucher is skipped, never sent. [Running a settlement keeper](docs/developers/keepers.md) lists every permissionless call and why it is safe, how to find due vouchers, what a keeper costs, and a minimal loop.

```bash
cd examples && npm install

# Print the plan without a key: no signature, no transaction.
npm run keeper -- --dry-run

# Submit from a funded account, once, or keep running every 30 seconds.
KEEPER_SECRET=<funded account seed> npm run keeper
KEEPER_SECRET=<funded account seed> npm run keeper -- --watch
```

- `KEEPER_API_URL` defaults to `http://localhost:8080`; `KEEPER_RPC_URL` and `KEEPER_NETWORK_PASSPHRASE` default to testnet.
- `VOUCHER_CONTRACT_ID` comes from `deployments/testnet.env`, with the published testnet id as the fallback.
- With `KEEPER_SECRET` set, `--dry-run` also simulates each call, so a preflight failure is reported without sending anything.
- `npm test` covers the time parsing, API filters, due rules and CLI parsing; there is no network access in the tests.

## Contract reference

### `registry`

| Function | Auth | Purpose |
| --- | --- | --- |
| `initialize(admin)` | once | Sets the administrator |
| `register_provider(owner, name, country, category)` | owner | Self-registers a clinic as `Pending` |
| `set_provider_status(caller, provider, status, reason_code)` | admin or verifier | `Pending` → `Active` → `Suspended`, with a non-zero reason |
| `record_provider_outcome(caller, provider, outcome)` | admin or verifier | Records an attestation/dispute and recomputes the Bronze/Silver/Gold tier |
| `get_provider_verification_tier(provider)` | view | The provider's verification tier |
| `get_provider_verification_stats(provider)` | view | Attestation/dispute counts behind the tier |
| `upsert_service(provider, code, label, price)` | provider | Lists a billable service or lowers its price; requires `Active` |
| `schedule_service_price(provider, code, price, effective_at, confirm_large_change)` | provider | Schedules a price change at least 24 h ahead; a 5× rise needs `confirm_large_change = true` |
| `remove_service(provider, code)` | provider | Delists a service |
| `set_service_available(provider, code, available)` | provider | Pauses or resumes a service without delisting it |
| `add_attester(admin, attester)` | admin | Grants attester rights |
| `remove_attester(admin, attester)` | admin | Revokes them |
| `add_verifier(admin, verifier)` | admin | Grants verifier rights |
| `remove_verifier(admin, verifier)` | admin | Revokes them |
| `propose_admin(admin, new_admin)` | admin | Nominates a new admin |
| `accept_admin(new_admin)` | nominee | Completes the two-step handover |
| `is_active_provider(provider)` | view | The check `voucher` relies on |
| `get_service_price(provider, code)` | view | Price, or 0 if absent/inactive |
| `is_service_available(provider, code)` | view | Listed, active and not paused |
| `get_upcoming_price(provider, code)` | view | Scheduled price and when it applies, or `(0, 0)` |
| `is_attester(addr)` | view | Attester check |
| `is_verifier(addr)` | view | Verifier check |
| `get_provider_tags(provider)` | view | Normalized specialisation tags for a provider |
| `providers_by_tag(tag, start, limit)` | view | Paginated `Active` providers matching a tag |

### `voucher`

| Function | Auth | Purpose |
| --- | --- | --- |
| `initialize(admin, registry, receipt_book, token, dispute_window, fee_bps, attester_share_bps, fee_account)` | once | Fixes protocol config; fee capped at 10%, attester share at the fee |
| `create_voucher(funder, beneficiary_ref, provider, service_code, amount, expires_at)` | funder | Escrows funds against one service at one active provider |
| `create_voucher_at_price(funder, beneficiary_ref, provider, service_code, amount, expires_at, expected_price)` | funder | Same, but fails with `PriceChanged` if the registry price moved since the quote |
| `reduce_amount(funder, voucher_id, new_amount)` | funder | Returns an overpayment to the funder while the voucher is still `Funded` |
| `claim(provider, voucher_id)` | provider | Marks the patient as presented |
| `release_claim(provider, voucher_id)` | provider | Returns a claimed voucher to `Funded` |
| `set_presence_threshold(admin, threshold)` | admin | Requires a presence commitment above the threshold; 0 disables it |
| `attest(attester, voucher_id)` | attester | Confirms delivery; opens the dispute window |
| `dispute(funder, voucher_id, reason_code)` | funder | Contests before the window closes |
| `settle(voucher_id)` | none | Releases escrow once the window closes |
| `refund(voucher_id)` | none | Returns escrow once an unclaimed voucher expires or its clinic is no longer active, or 7 days after expiry if claimed but never attested |
| `set_attestation_cap(admin, cap)` | admin | Caps attestations per attester per UTC day (default 100) |
| `refundable_at(voucher_id)` | view | When `refund` will succeed |
| `propose_admin` / `accept_admin` | admin / nominee | Two-step admin handover |
| `resolve_dispute(admin, voucher_id, refund_funder)` | admin | Routes escrow to one of the two parties |
| `resolve_split(admin, voucher_id, to_provider)` | admin | Splits escrow between the clinic, the fee account and the funder |
| `quote(amount)` | view | `(fee, net)` so a clinic sees exactly what lands |

### `receipt`

| Function | Auth | Purpose |
| --- | --- | --- |
| `initialize(admin, minter)` | once | Sets admin and minter |
| `propose_minter(admin, new_minter)` | admin | Nominates a new voucher contract |
| `accept_minter(new_minter)` | new_minter | Completes the handover |
| `mint(minter, voucher_id, beneficiary_ref, provider, service_code, amount, fee, net)` | minter | Records a settled episode and extends the proof hash chain |
| `get_receipt_proof(voucher_id)` | view | Downloadable hash-chain proof for offline verification |
| `get_receipt_chain_head()` | view | Current proof-chain head, the offline trust anchor |
| `verify_receipt_proof(proof)` | view | Recomputes a proof's hash and split |
| `totals()` | view | Protocol-wide receipt count and total amount paid |
| `bump(ids)` | none | Extends up to 50 receipt TTLs; anyone can call |
| `count_for(beneficiary_ref)` | view | Settled episodes for a beneficiary |
| `provider_stats(provider)` | view | A clinic's receipt count and total paid |
| `receipts_of_provider(provider, start, limit)` | view | A clinic's receipts in mint order, capped at 50 per page |

There is deliberately no transfer function on receipts.

## Mainnet readiness

The contracts are **unaudited** and the only deployment is on testnet. Before
mainnet, every gate in the [mainnet launch checklist](docs/developers/mainnet-checklist.md)
must be signed off with an owner and evidence: audit, code freeze, key custody,
fee and dispute parameters, monitoring, incident contacts and rollback.

The admin should be a 2-of-3 Stellar multisig account, not one key. The
[multisig admin guide](docs/developers/multisig-admin.md) creates it, hands all
three contracts to it through the two-step `propose_admin` / `accept_admin`
handover, and shows how to submit an admin call with two signatures.

An organisation funding many vouchers should use a separate 2-of-3 **funder**
multisig. [Funding from an organisation wallet](docs/guides/organisation-funders.md)
covers setup, every funder action and its signatures, refunds back to the shared
account, and per-voucher record keeping.

Wallets and remittance apps can add care vouchers without this UI. The
[integration guide](docs/developers/integration.md) covers deriving a
beneficiary reference without leaking identity, quoting fees, funding, reading
status and reading receipts with the JavaScript SDK.

## Related repositories

| Repo | Purpose |
| --- | --- |
| [sci-healthcare-contracts](https://github.com/Godgift-care/sci-healthcare-contracts) | Soroban contracts (this repo) |
| [sci-healthcare-backend](https://github.com/Godgift-care/sci-healthcare-backend) | Event indexer and read API |
| [sci-healthcare-frontend](https://github.com/Godgift-care/sci-healthcare-frontend) | Web app for funders, clinics and attesters |

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Issues labelled `good first issue` are scoped for newcomers. Security reports go through [SECURITY.md](SECURITY.md) — please do not open a public issue for a vulnerability.

## Contributors

<a href="https://github.com/Godgift-care/sci-healthcare-contracts/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=Godgift-care/sci-healthcare-contracts" />
</a>


## License

Apache-2.0. See [LICENSE](LICENSE).

> **Unaudited.** These contracts have not been through a third-party security audit. Do not use them with real funds.


