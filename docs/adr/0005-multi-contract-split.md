---
title: "0005 — The protocol is three core contracts, not one"
parent: Architecture decision records
nav_order: 5
---

# 0005 — The protocol is three core contracts, not one

- **Status:** Accepted
- **Date:** 2026-12-23
- **Decision area:** contracts

## Context

The protocol has three jobs: deciding who may bill and for what, holding a
voucher's money through its lifecycle, and keeping a permanent record of care
that was paid for. A single contract could do all three, and for a small
protocol that is often the right shape. It would also put the registry's list
of providers and services in the same upgrade unit as the escrow and the
receipt book.

That coupling matters because the three pieces change for different reasons
and carry different risks. Registry data is administrative and can grow with
the number of clinics. The voucher contract moves funds and is the code an
auditor spends most time on. The receipt book is an append-only record with a
deliberately tiny interface: only the voucher contract may mint, and nobody may
transfer a receipt. Combining them means a registry change redeploys the escrow
code, and a mistake in the receipt book can reach the code that holds money.

## Decision

The core is split into three contracts, each with one responsibility:

- **`registry`** says who may bill, lists services and prices, and tracks
  attesters, verifiers and capacity. It owns no funds.
- **`voucher`** holds the escrow and runs the lifecycle. It points at the
  registry and the receipt book.
- **`receipt`** keeps non-transferable care records. It names the voucher
  contract as its minter at initialisation and has no transfer function.

The contracts do not share Rust types. Each side declares only the slice of the
other contract it calls, using primitives:

```text
contracts/voucher/src/interfaces.rs  — RegistryInterface, ReceiptInterface
contracts/sponsor/src/interfaces.rs  — RegistryInterface, VoucherInterface
```

Deployment follows the dependency graph: `registry` and `receipt` own no
references and deploy first, `voucher` points at both, and the optional
`sponsor` desk depends on both. `scripts/deploy.sh` initialises them in that
order and writes the addresses to `deployments/testnet.env`.

A cross-contract failure is handled according to what the caller can afford to
lose. Minting the receipt is part of settlement and rolls the payout back with
`ReceiptMintFailed`; registry statistics are best effort and never block an
attestation or refund. When a best-effort call fails for a host or resource
reason, the voucher publishes a `retry_hint` event (see `sci-common`'s
`retry` module) instead of failing the outer call.

## Consequences

- Registry and receipt changes can be deployed without touching escrow code,
  and each contract can be upgraded independently.
- Every cross-contract call costs resources and can fail. The caller has to
  state which failures are fatal and which are best effort, and tests pin that
  choice.
- Interfaces are duplicated as traits rather than imported from one shared
  crate. A change to a called function has to be made in the callee and in
  each declared interface; the source of truth is the contract that actually
  implements it.
- The voucher contract needs the registry and receipt addresses at
  initialisation. Changing either later is a separate migration, not a config
  edit.
- Addresses are public configuration: an integration must read all of them
  from the deployment file, not assume one contract id.

## Alternatives rejected

- **One contract for registry, escrow and receipts.** Smaller to deploy and
  avoids cross-contract calls, but couples the escrow to administrative data
  growth and puts every future registry change through an escrow upgrade and
  audit.
- **A shared Rust crate for all contract types.** Saves a little duplication
  in interfaces, but ties upgrades together: changing a type in the shared
  crate can change the serialized interface of more than one contract, so a
  deployment can no longer move one contract at a time.
- **A separate escrow contract per provider or per voucher.** Isolates risk
  further but multiplies deployments, addresses and deployment steps, and
  turns every voucher lifecycle call into another layer of routing without
  changing who can spend the funds.
- **Fold the receipt book into the voucher contract.** Removes one dependency
  and one call, but the receipt is meant to outlive individual voucher
  deployments and to be readable by other tools without the escrow's code or
  storage layout. Keeping it separate is what lets it stay append-only.
