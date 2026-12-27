---
title: Storage key collision analysis
nav_order: 22
---

# Storage key collision analysis

This is the audit record for issue #490: whether two contracts in this
workspace can share a storage entry through overlapping `DataKey` variants and
corrupt each other's state.

## Conclusion

**No two contracts can collide.** Each contract's storage is a separate
namespace keyed by its own contract address, and within each contract every
`DataKey` variant has a distinct XDR encoding. No key is shared, and the shared
helper crate `sci-common` does not define storage keys of its own.

## How Soroban scopes contract storage

Soroban contract data is stored under a ledger key made of:

1. the **contract address** (contract id),
2. the **durability** (instance, persistent or temporary), and
3. the **data key** value written by the contract.

The contract address is part of the host's storage key. Contract A calling
contract B, or both contracts being deployed by the same admin or initialised
in the same transaction, does not merge their storage. A contract can only
read or write its own address's storage through `env.storage()`; another
contract's entries are reached only through that contract's public functions.
Tests that register several contracts in one `Env` show the same isolation:
each address has its own storage map.

## Key encodings inside a contract

A `#[contracttype]` enum key is encoded as an XDR vector whose first element is
the variant name symbol, followed by its fields. For example `Key::Voucher(7)`
starts with the symbol `Voucher`, while `Key::Options(7)` starts with `Options`.
Two variants with different names can therefore never collide, even when their
payload types and values are identical. Two values of the same variant with
different payloads are distinct XDR vectors too.

## Per-contract `DataKey` inventory

### registry — `contracts/registry/src/types.rs`

| Variant | Key shape | Storage space |
| --- | --- | --- |
| `Admin` | unit | instance |
| `Provider(Address)` | address | persistent |
| `Service(Address, u32)` | address, code | persistent |
| `Attester(Address)` | address | persistent |
| `AttesterCount` | unit | persistent |
| `AttesterAt(u32)` | index | persistent |
| `ProviderCount` | unit | persistent |
| `ProviderAt(u32)` | index | persistent |
| `PendingAdmin` | unit | instance |
| `Capacity(Address)` | address | persistent |
| `CountryCount(String)` | country | persistent |
| `CountryAt(String, u32)` | country, index | persistent |
| `StatusCount(ProviderStatus)` | status | persistent |
| `RegistrationDepositConfig` | unit | persistent |
| `RegistrationDeposit(Address)` | address | persistent |
| `Verifier(Address)` | address | persistent |
| `StorageVersion` | unit | instance |
| `ExpiryWarningWindow` | unit | instance |
| `VoucherContract` | unit | instance |
| `AttesterStats(Address)` | address | persistent |
| `ProviderRegion(Address)` | address | persistent |

Registry also defines a separate `CategoryKey` enum for the service category
catalogue: `Gate` and `Item(u32)`. It is a distinct Rust type used in the same
contract storage, so its XDR variant symbols (`Gate`, `Item`) are compared with
the `DataKey` variant symbols above. Neither matches any `DataKey` variant name,
so there is no overlap. Keeping category keys in their own enum also keeps the
two key families visibly separate.

### voucher — `contracts/voucher/src/types.rs`

| Variant | Key shape | Storage space |
| --- | --- | --- |
| `Config` | unit | instance |
| `NextId` | unit | instance |
| `Voucher(u64)` | voucher id | persistent |
| `PendingAdmin` | unit | instance |
| `PendingMaxAmount` | unit | instance |
| `AttestationCap` | unit | instance |
| `Attestations(Address, u64)` | attester, UTC day | temporary |
| `Options(u64)` | voucher id | persistent |
| `DisputeWindowBounds` | unit | instance |
| `OpenEscrow` | unit | instance |
| `Exposure(Address)` | provider | persistent |
| `EscrowCap` | unit | instance |
| `PresenceThreshold` | unit | instance |
| `StorageVersion` | unit | instance |
| `DisputeBondBps` | unit | instance |
| `DisputeBond(u64)` | voucher id | persistent |
| `ExpiryWarningIntervals` | unit | instance |
| `ExpiryWarned(u64)` | voucher id | persistent |

### receipt — `contracts/receipt/src/lib.rs`

| Variant | Key shape | Storage space |
| --- | --- | --- |
| `Admin` | unit | instance |
| `Minter` | unit | instance |
| `Receipt(u64)` | voucher id | persistent |
| `Count(BytesN<32>)` | beneficiary ref | persistent |
| `PendingAdmin` | unit | instance |
| `PendingMinter` | unit | instance |
| `ProviderCount(Address)` | provider | persistent |
| `ProviderReceipt(Address, u32)` | provider, index | persistent |
| `ProviderTotal(Address)` | provider | persistent |
| `ProviderDuration(Address)` | provider | persistent |
| `TotalCount` | unit | persistent |
| `TotalAmount` | unit | persistent |
| `StorageVersion` | unit | instance |

### sponsor — `contracts/sponsor/src/types.rs`

| Variant | Key shape | Storage space |
| --- | --- | --- |
| `Config` | unit | instance |
| `PendingAdmin` | unit | instance |
| `Sponsor(Address)` | sponsor | persistent |
| `Match(u64)` | original voucher id | persistent |
| `OriginalOf(u64)` | matched voucher id | persistent |
| `Totals` | unit | instance |
| `GeoRules(Address)` | sponsor | persistent |
| `EpochConfig` | unit | instance |
| `CommitmentCount` | unit | instance |
| `Commitment(u64)` | commitment id | persistent |
| `SponsorCommitments(Address)` | sponsor | persistent |
| `Reserved(Address)` | sponsor | persistent |
| `ReservedTotal` | unit | instance |
| `CommitmentLedgerCount(Address)` | sponsor | persistent |
| `CommitmentLedger(Address, u32)` | sponsor, index | persistent |
| `EpochStats(u32, Address)` | epoch, sponsor | persistent |
| `EpochBeneficiary(u32, Address, BytesN<32>)` | epoch, sponsor, beneficiary | persistent |
| `EpochRanking(u32)` | epoch | persistent |

### faucet — `contracts/faucet/src/lib.rs`

| Variant | Key shape | Storage space |
| --- | --- | --- |
| `Config` | unit | instance |
| `LastDrip(Address)` | address | temporary |
| `DailyCap` | unit | instance |
| `LifetimeDripped(Address)` | address | persistent |

## Cross-contract overlaps are harmless

Several variant names repeat across contracts: `Config` (voucher, sponsor,
faucet), `Admin` (registry, receipt), `PendingAdmin` (registry, voucher,
receipt, sponsor), `StorageVersion` (registry, voucher, receipt) and `Totals`
(sponsor). These are separate Rust enums compiled into separate contracts. They
live in different contract-address storage namespaces, so equal names, equal
variant positions and equal payloads cannot address the same ledger entry.

The shared crate `sci-common` stores values only through a `key` supplied by
the calling contract (`propose_admin`, `read_admin`, `take_pending_admin`). It
never defines a concrete storage key and never writes to a fixed key of its
own. Each contract passes its own `DataKey::PendingAdmin` or `DataKey::Admin`,
so even the helper's instance-storage writes stay in that contract's namespace.

## What would break this

- A contract writing to a storage key that is not its own `DataKey` (for
  example a hard-coded key shared through a library crate).
- Two different key enums in the same contract acquiring the same variant
  symbol name (for example adding `DataKey::Gate` next to `CategoryKey::Gate`).
  The registry's `CategoryKey` uses names absent from registry's `DataKey`.
- Relying on two contracts sharing one storage instance. Soroban does not
  provide that; if a future design tried it, the repeated variant names above
  would need to be renamed apart first.

When adding a key, append the variant to the contract's own `DataKey` enum and
check it does not reuse a variant symbol already used by another key enum in
the same contract.
