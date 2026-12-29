---
title: Contract reference
nav_order: 10
---

# Contract reference

Looking up an `Error(Contract, #N)`? Every code, with its meaning and what to do, is in the [error code reference](errors.md). The [contract interface reference](interface-reference.md) is generated from the wasm specs and lists every function signature, type, error and event the Stellar host exposes.

Three contracts. `registry` and `receipt` hold no references and deploy first; `voucher` points at both and deploys last.

All amounts are `i128` in the token's smallest unit. All timestamps are `u64` seconds since epoch.

`contracts/common` (`sci-common`) is an internal `rlib` shared by all five contracts: the TTL constants, the persistent-entry extension helper, the two-step admin handover (`propose_admin` / `take_pending_admin` / `require_admin`) and the contract version/feature storage (`contract_info`). It defines no contract entry points; each contract keeps its own `DataKey`, errors and events, so the public interface and the numbers callers see are unchanged. Faucet keeps its own shorter drip TTLs.

The decisions that look surprising on a first read — a provider cannot attest its own voucher, `settle` and `refund` take no signature, beneficiary references are HMACs, and there is no general balance — are recorded with their reasoning and rejected alternatives in the [architecture decision records](../adr/README.md).

Protocol terminology used across the docs is defined in [docs/glossary.md](../glossary.md). Clinic questions (payment timing, disputes, fees) are answered in [docs/guides/clinics-faq.md](../guides/clinics-faq.md), and French versions of the funder, clinic and attester guides live under [docs/fr/](../fr/).

---

## Who calls whom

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

    funder -. "create_voucher, redirect, reassign,<br/>reduce_amount, dispute" .-> voucher
    clinic -. "claim, claim_with_proof,<br/>decline" .-> voucher
    attester -. "attest" .-> voucher
    anyone -. "settle, refund" .-> voucher
    admin -. "resolve_dispute, resolve_split" .-> voucher
    clinic -. "register_provider, upsert_service,<br/>set_capacity, retire" .-> registry
    admin -. "set_provider_status,<br/>add_attester" .-> registry
    org -. "deposit, set_rules,<br/>match_voucher, withdraw" .-> sponsor
    funder -. "drip" .-> faucet

    voucher == "is_active_provider, get_service_price,<br/>is_service_available, get_capacity,<br/>is_attester" ==> registry
    voucher == "mint" ==> receipt
    voucher == "transfer, balance" ==> token
    sponsor == "create_voucher,<br/>voucher_summary" ==> voucher
    sponsor == "get_provider_country" ==> registry
    sponsor == "transfer, balance" ==> token
    faucet == "mint, set_admin" ==> token
```

Thick arrows are cross-contract calls, declared in [`contracts/voucher/src/interfaces.rs`](https://github.com/Godgift-care/sci-healthcare-contracts/blob/main/contracts/voucher/src/interfaces.rs) and [`contracts/sponsor/src/interfaces.rs`](https://github.com/Godgift-care/sci-healthcare-contracts/blob/main/contracts/sponsor/src/interfaces.rs), plus the standard token interface. Dotted arrows are calls a person or app signs; each is labelled with its main functions, and admin settings such as caps and handovers are left out. Only the voucher contract can `mint` a receipt: the receipt book names it as minter at initialisation.

## registry

Answers one question: who is allowed to do what.

### Types

```rust
pub enum ProviderStatus { Pending = 0, Active = 1, Suspended = 2, Retired = 3 }

pub enum ProviderCategory { Clinic = 0, Pharmacy = 1, Laboratory = 2, Maternity = 3, Other = 4 }

pub struct Provider {
    pub owner: Address,       // receives settlement
    pub name: String,
    pub country: String,      // ISO 3166-1 alpha-2, two ASCII uppercase letters
    pub status: ProviderStatus,
    pub registered_at: u64,
    pub reason_code: u32,     // why the last status change happened, 0 before any
    pub category: ProviderCategory,
    pub verification_evidence: Option<BytesN<32>>,
    pub region: Option<String>,  // geohash prefix, coarser than exact coordinates
}

pub enum ProviderVerificationTier { Bronze = 0, Silver = 1, Gold = 2 }

pub enum ProviderOutcome { Attested = 0, Disputed = 1 }

pub struct ProviderVerificationStats {
    pub attestation_count: u32,
    pub dispute_count: u32,
    pub tier: ProviderVerificationTier,
    pub updated_at: u64,       // 0 before any outcome is recorded
}

pub struct ProviderRegistration {   // one entry in register_providers_batch
    pub owner: Address,
    pub name: String,
    pub country: String,
    pub category: ProviderCategory,
}

pub struct ServiceItem {
    pub code: u32,            // coarse category, never a diagnosis
    pub label: String,
    pub price: i128,
    pub active: bool,
    pub available: bool,      // false while the clinic has paused it
    pub pending_price: i128,  // scheduled price, 0 if none
    pub effective_at: u64,    // when pending_price applies, 0 if none
}
```

### Functions

| Function | Parameters | Returns | Auth | Errors |
| --- | --- | --- | --- | --- |
| `initialize` | `admin: Address` | `()` | once | `AlreadyInitialized` |
| `register_provider` | `owner, name, country` | `()` | `owner` | `EmptyName`, `InvalidCountry`, `ProviderExists` |
| `update_provider_category` | `provider_addr, category` | `()` | `provider_addr` | `ProviderNotFound` |
| `set_provider_status` | `caller, provider_addr, status` | `()` | `caller` | `NotAuthorized`, `ProviderNotFound` |
| `set_verification_evidence` | `admin, provider_addr, evidence_hash` | `()` | `admin` | `NotAuthorized`, `ProviderNotFound` |
| `retire` | `owner, reason_code` | `()` | `owner` | `NotAuthorized`, `ProviderNotFound` |
| `upsert_service` | `provider_addr, code, label, price` | `()` | `provider_addr` | `InvalidPrice`, `EmptyName`, `ProviderNotActive`, `PriceIncreaseNeedsNotice` |
| `schedule_service_price` | `provider_addr, code, price, effective_at, confirm_large_change: bool` | `()` | `provider_addr` | `InvalidPrice`, `ProviderNotActive`, `ServiceNotFound`, `PriceNoticeTooShort`, `LargePriceJumpNeedsConfirmation` |
| `remove_service` | `provider_addr, code` | `()` | `provider_addr` | `ServiceNotFound` |
| `set_service_available` | `provider_addr, code, available: bool` | `()` | `provider_addr` | `ServiceNotFound` |
| `set_capacity` | `provider_addr, max_outstanding: u32` | `()` | `provider_addr` | `ProviderNotFound` |
| `set_service_capacity` | `provider_addr, code: u32, max_active: u32` | `()` | `provider_addr` | `ProviderNotFound`, `ServiceNotFound` |
| `add_attester` | `admin, attester` | `()` | `admin` | `NotAuthorized` |
| `remove_attester` | `admin, attester` | `()` | `admin` | `NotAuthorized` |
| `add_verifier` | `admin, verifier` | `()` | `admin` | `NotAuthorized` |
| `remove_verifier` | `admin, verifier` | `()` | `admin` | `NotAuthorized` |
| `set_voucher_contract` | `admin, voucher` | `()` | `admin` | `NotAuthorized` |
| `record_attestation` | `voucher, attester, voucher_id: u64` | `()` | `voucher` | `NotAuthorized` |
| `record_dispute_upheld` | `voucher, attester, voucher_id: u64` | `()` | `voucher` | `NotAuthorized` |
| `delegate_operator` | `provider, operator` | `()` | `provider` | `InvalidOperator` |
| `revoke_operator` | `provider` | `()` | `provider` | `NotAuthorized` |
| `propose_admin` | `admin, new_admin` | `()` | `admin` | `NotAuthorized` |
| `accept_admin` | `new_admin` | `()` | `new_admin` | `NoPendingAdmin`, `NotAuthorized` |
| `get_pending_admin` | — | `Option<Address>` | view | — |
| `get_provider` | `provider_addr` | `Provider` | view | `ProviderNotFound` |
| `get_provider_region` | `provider_addr` | `String` (empty when none) | view | — |
| `list_providers` | `start, limit: u32` | `Vec<Provider>` | view | — |
| `provider_counts` | — | `(u32, u32, u32)` | view | — |
| `providers_in` | `country: String, start, limit: u32` | `Vec<Provider>` | view | — |
| `set_region` | `owner, region: Option<String>` | `()` | `owner` | `ProviderNotFound`, `InvalidRegion` |
| `get_region` | `provider_addr` | `Option<String>` | view | — |
| `providers_in_region` | `country, region_prefix: String, start, limit: u32` | `Vec<Provider>` | view | — |
| `is_active_provider` | `provider_addr` | `bool` | view | — |
| `get_provider_country` | `provider_addr` | `String` | view | — |
| `get_category` | `code` | `Option<Category>` | view | — |
| `is_category_active` | `code` | `bool` | view | — |
| `get_provider_verification_stats` | `provider_addr` | `ProviderVerificationStats` | view | `ProviderNotFound` |
| `get_provider_verification_tier` | `provider_addr` | `ProviderVerificationTier` | view | `ProviderNotFound` |
| `get_service` | `provider_addr, code` | `ServiceItem` | view | `ServiceNotFound` |
| `get_services` | `provider_addr, codes: Vec<u32>` | `Vec<ServiceItem>` | view | — |
| `get_service_price` | `provider_addr, code` | `i128` | view | — |
| `get_upcoming_price` | `provider_addr, code` | `(i128, u64)` | view | `ServiceNotFound` |
| `is_service_available` | `provider_addr, code` | `bool` | view | — |
| `is_attester` | `addr` | `bool` | view | — |
| `list_attesters` | `start, limit: u32` | `Vec<Address>` | view | — |
| `attester_stats` | `attester` | `AttesterStats` | view | — |
| `provider_rating` | `provider_addr` | `ProviderRating` | view | — |
| `get_voucher_contract` | — | `Option<Address>` | view | — |
| `get_capacity` | `provider_addr` | `u32` | view | — |
| `get_service_capacity` | `provider_addr, code` | `u32` | view | — |
| `is_verifier` | `addr` | `bool` | view | — |
| `get_admin` | — | `Address` | view | `NotInitialized` |
| `get_operator` | `provider_addr` | `Option<Address>` | view | — |
| `is_operator` | `provider_addr, operator` | `bool` | view | — |
| `version` | — | `String` | view | — |
| `contract_info` | — | `ContractInfo` | view | — |

### Delegated operators

A provider may delegate one secondary address with `delegate_operator(provider, operator)`; the provider owner signs the delegation, the operator must differ from the provider (`InvalidOperator`), and setting a new operator replaces the old one. The delegated operator can then call the voucher contract's provider actions (`claim`, `claim_with_proof`, `release_claim`, `decline`, `respond_to_dispute`) and `attest` on the provider's behalf. The delegation is recorded on-chain, readable with `get_operator` / `is_operator`, and revoked with `revoke_operator(provider)`. It emits `operator_delegated` and `operator_revoked`.

### Attester track record

`attester_stats(attester)` returns `AttesterStats { attestations: u32, disputes_upheld: u32 }`, so anyone choosing or auditing an attester can read their record without an indexer. An address with no record reads as zero, and the record stays after the attester is removed.

| Counter | Goes up when |
| --- | --- |
| `attestations` | the voucher contract accepts an `attest` |
| `disputes_upheld` | the admin refunds the funder in full, by `resolve_dispute(.., true)` or `resolve_split(.., 0)`, on a voucher this attester had attested |

A rejected dispute, a split that pays the clinic anything, and a dispute refunded because nobody resolved it in 30 days are not counted as upheld: none of them is a finding that the attestation was wrong.

Only the voucher contract writes the counters. The admin names it once with `set_voucher_contract(admin, voucher)` (`scripts/deploy.sh` does this), and `record_attestation` and `record_dispute_upheld` refuse everyone else. Nothing is counted before that call. The voucher contract treats recording as best effort, so a registry that refuses never blocks an attestation or a refund.

Each change emits `attestation_recorded` or `dispute_upheld_recorded` with the voucher id and the **new total**. The record can therefore be rebuilt from events by counting them, and checked against the latest total.

### Provider ratings

`provider_rating(provider_addr)` returns `ProviderRating { total: u64, count: u32 }`, a running sum of the 1-to-5 scores attesters submit through the voucher contract's `attest_with_rating`. The average score is `total / count`; a provider with no scores reads as zero.

Only the named voucher contract may call `record_rating`, and only for a registered provider. It rejects a score outside 1 to 5 (`InvalidRating`) and an unknown provider (`ProviderNotFound`). Each accepted score adds to `total` and increments `count`, then emits `rating_recorded` with the attester, voucher id, score and new aggregates so the average can be rebuilt from events.

### Service categories

Provider-chosen service codes are free-form `u32`s, so the same code can mean different things at different clinics. The registry holds an admin-managed catalogue of coarse categories so codes are comparable across clinics.

| Function | Auth | Purpose |
| --- | --- | --- |
| `add_category(admin, code, label)` | admin | Adds an active category; fails with `CategoryExists` if the code is taken |
| `deprecate_category(admin, code)` | admin | Marks a category inactive; new services can no longer use it |
| `set_category_gate(admin, enabled)` | admin | Turns enforcement on or off (default: off) |
| `get_category(code)` / `is_category_active(code)` | view | Read a category |

When the gate is on, `upsert_service` rejects a **new** service whose code is unknown (`UnknownCategory`) or deprecated (`CategoryDeprecated`). Services listed before the gate was enabled, and price updates on them, are unaffected.

Seeded categories (`scripts/seed.sh`): 1 Consultation, 2 Laboratory, 3 Imaging, 4 Medication, 5 Procedure, 6 Dental, 7 Vision. They are intentionally coarse and never name a condition or test result; see [privacy](../protocol/privacy.md).

A delegated operator is also allowed to claim and attest on the clinic's behalf; see [Delegated operators](#delegated-operators).

`get_service_price` returns `0` when the service is absent or inactive. It exists so `voucher` can validate pricing over an interface of primitives only, without the two contracts sharing types.

`register_provider` accepts a country only in the shape of an ISO 3166-1 alpha-2 code: exactly two ASCII uppercase letters. `ng`, `N1`, two spaces and multi-byte characters are all refused with `InvalidCountry`, so the app and the indexer can never see one country registered as two, or junk codes break the country filter. Checking the code against the full ISO list is an off-chain concern.

`list_providers(start, limit)` returns providers in registration order, paged by `start` with `limit` capped at `MAX_PROVIDERS_PAGE` (50). Page by calling again with `start += returned.len()`. It is the on-chain discovery any app or auditor can use instead of trusting an indexer, and it needs no signature.

`providers_in(country, start, limit)` returns the `Active` providers registered in `country` (ISO 3166-1 alpha-2), paged the same way. Only clinics the admin has moved to `Active` appear; pending and suspended clinics stay out. The per-country index is maintained on every `set_provider_status` call that crosses the `Active` boundary, so a partner app can show local clinics without running an indexer. `limit` is capped at `MAX_PROVIDERS_PAGE`.

A clinic that temporarily cannot deliver a service (out of test kits, say) calls `set_service_available(provider_addr, code, false)` instead of delisting it. The service keeps its catalogue entry and its price, `is_service_available` returns `false`, and `voucher` refuses to fund it with `ServiceUnavailable`. Vouchers already funded against it are unaffected. `upsert_service` keeps a paused service paused; only `set_service_available(…, true)` puts it back on sale. New services are listed as available.

Price changes are scheduled, not sprung. `schedule_service_price(provider_addr, code, price, effective_at, confirm_large_change)` records a new price that takes effect at `effective_at`, which must be at least `MIN_PRICE_NOTICE_SECS` (24 hours) away or the call fails with `PriceNoticeTooShort`. A price of `MAX_PRICE_JUMP` (5) times the current price or more is rejected with `LargePriceJumpNeedsConfirmation` unless `confirm_large_change` is `true`: a fat-fingered zero would otherwise overcharge every funder that day. Until `effective_at`, `get_service_price` returns the current price and `get_upcoming_price` returns `(price, effective_at)` so apps can warn funders; from `effective_at` on, every read returns the new price — no keeper has to call in. Scheduling again replaces the earlier schedule, and scheduling the current price calls a change off. `upsert_service` still lists a new service, or lowers an existing price, at once, but rejects a rise with `PriceIncreaseNeedsNotice`; prices rise only through `schedule_service_price`, which is where the large-jump check lives. A service that is removed and listed again starts fresh, at whatever price it is listed with.

A clinic declares how many vouchers it can serve at once with `set_capacity(provider_addr, max_outstanding)`; `0` — the default — means unlimited. `voucher` counts each clinic's outstanding vouchers (funded, claimed, attested or disputed) and refuses a new one at capacity with `ProviderAtCapacity`; the count drops when a voucher settles or refunds. Lowering the capacity never affects vouchers already funded. The change emits `capacity_changed` (topic `provider`; data `max_outstanding`).

A clinic can also limit one service at a time with `set_service_capacity(provider_addr, code, max_active)`; `0` — the default — means unlimited. `voucher` checks this limit when the voucher is **claimed**, not when it is funded, and refuses with `ServiceAtCapacity` once the clinic has `max_active` claimed, attested or disputed vouchers for that service. A slot frees when one of those vouchers settles, refunds, or is released with `release_claim`. The change emits `service_capacity_changed` (topics `provider`, `code`; data `max_active`); `get_service_capacity(provider_addr, code)` reads it.

Every contract — registry, voucher, receipt and faucet — has a `version()` view returning the crate version it was built from (`CARGO_PKG_VERSION`, the workspace version, currently `0.2.0`). Use it to tell which build a deployment runs before relying on a newer function.

### Status lifecycle

A provider's status only moves where the move carries information. `set_provider_status` accepts exactly these transitions and refuses everything else with `InvalidTransition` — including setting the same status twice and the backwards `Active → Pending`, either of which would emit an event that misleads the indexer:

| From \ To | `Pending` | `Active` | `Suspended` | `Retired` |
| --- | --- | --- | --- | --- |
| `Pending` | ✗ | ✓ | ✓ | ✗ |
| `Active` | ✗ | ✗ | ✓ | ✗ |
| `Suspended` | ✗ | ✓ | ✗ | ✗ |
| `Retired` | ✗ | ✗ | ✗ | ✗ |

Every change carries a `reason_code: u32` — stored on the provider as its last reason, and published in `provider_status_changed` — so a suspended clinic knows why it was suspended and funders can tell a fraud suspension from paperwork. The codes are documented in [the trust model](../protocol/trust.md#reason-codes) and are added, never renumbered; registration records `0` before any change has happened. Because `0` means "no change yet", `set_provider_status` refuses it with `MissingReasonCode` (#16): every change an admin makes has to say why.

**Reinstatement** (`Suspended → Active`) re-opens a clinic to funding, so it gets no special path: like every other change it needs the stored admin's own signature and a non-zero reason code. The clinic itself, an attester, another clinic, a nominated admin who has not yet called `accept_admin`, and a previous admin after a handover are all refused with `NotAuthorized`. Authorisation is checked before the reason code, so a caller who is not the admin learns nothing about the provider. Each of these callers has its own test in `contracts/registry/src/test.rs` (`provider_cannot_reinstate_itself`, `attester_cannot_reinstate_a_provider`, `pending_admin_cannot_reinstate_before_accepting`, `previous_admin_cannot_reinstate_after_handover`, `reinstating_with_reason_zero_is_rejected` and the rest of the `#302` block). There is no separate verifier role yet. If one is added, it should be added to this rule and to those tests.

**Retirement** is the one status the admin cannot assign. A clinic that closes calls `retire(owner, reason_code)` — its own signature only — which sets the terminal `Retired` status. A retired clinic is not an active provider, so `voucher` refuses to fund it any new vouchers; vouchers already funded against it refund as they always could (immediately, before expiry), and a voucher claimed while the clinic was active still attests and settles as care delivered. Nothing can move a retired clinic back — not the admin, not the owner — so the way back is to register again; retiring an already-retired clinic is refused with `InvalidTransition`.

**Ownership transfer** moves a clinic to a new address without touching its verification. The current owner calls `propose_owner(owner, new_owner)`; the nominee then calls `accept_owner(new_owner)` and signs for it. Nothing moves on the proposal: a nomination to a different address replaces the pending one, and only the latest nominee can complete it. `accept_owner` refuses an address that already has a provider or was itself a provider that has since been transferred (`ProviderExists`), and refuses a retired clinic (`InvalidTransition`).

On acceptance the registry moves the provider record, every service entry, the capacity, the registration deposit (if one is held), and the country index entry from the old address to the new one, then deletes the old entries. `status`, `registered_at`, `reason_code`, `category` and `verification_evidence` move with the record, so a verified clinic stays verified; nothing is re-checked. An owner-to-be must register from scratch only if the new address was never associated with the clinic.

```text
propose_owner(old, new)     accept_owner(new)
        │                          │
        ▼                          ▼
  pending_owner[old] = new   provider[new]  = provider[old] (owner = new)
  pending_owner_of[new] = old services[new] = services[old]
                             capacity[new] = capacity[old]
                             provider[old] removed, services[old] removed
                             alias[old] = new   ← permanent
```

The alias is the compatibility guarantee. `resolve_provider(addr)` returns `addr` when it is a current provider or was never a provider, and follows aliases otherwise, so an old address keeps resolving to whoever owns the clinic now. Chains are followed, so after two transfers the original address resolves to the latest owner. The voucher contract calls it before claiming, declining, releasing, responding and paying out, and stores the resolved owner when a voucher is funded through an old address. The practical consequences:

- The **new owner** can claim, decline, release and respond for vouchers funded before the transfer, and settlement pays the new address. Vouchers funded to the old address after the transfer record the new owner immediately.
- The **old owner** cannot. Claims compare the caller against the resolved owner, not the stored address, so handing over the clinic hands over its open vouchers too. This is deliberate: the clinic's staff and its address change together.
- Receipts minted after a transfer name the new owner, since the receipt records who was paid.
- **Capacity and escrow-cap accounting stay per stored address.** A voucher funded before the transfer keeps counting against the old address's exposure, because that is where its escrow was recorded; vouchers funded afterwards count against the new address. The two totals are not merged, so a clinic that transfers while it has open vouchers can hold up to twice its configured cap until those vouchers settle or refund. Alias chains are followed up to `MAX_ALIAS_HOPS` (8) links, far more transfers than a clinic needs.

There is no admin-forced transfer: only the current owner can propose and only the nominee can accept. Losing the owner key is handled like any other lost key — the admin can suspend or retire the provider, but cannot move it.

### Authorisation matrix

Every public function, with the exact signer it demands — no signature that is missing, and none that is extra. The table is rendered from the `AUTH_MATRIX` list in `contracts/registry/src/test.rs`; `authorisation_matrix_matches_every_public_function` calls each row and asserts `env.auths()` holds precisely that address, and `authorisation_table_in_the_docs_matches_the_matrix` fails if this table and that list disagree.

| Function | Signer required |
| --- | --- |
| `initialize` | none (one-shot) |
| `set_registration_deposit` | `admin` |
| `registration_deposit` | none (view) |
| `register_provider` | `owner` |
| `register_providers_batch` | `admin` |
| `update_provider` | `owner` |
| `update_provider_category` | `provider_addr` |
| `set_provider_status` | `caller` |
| `set_verification_evidence` | `admin` |
| `set_provider_region` | `provider_addr` |
| `retire` | `owner` |
| `propose_owner` | `owner` |
| `accept_owner` | `new_owner` |
| `resolve_provider` | none (view) |
| `upsert_service` | `provider_addr` |
| `remove_service` | `provider_addr` |
| `schedule_service_price` | `provider_addr` |
| `set_service_available` | `provider_addr` |
| `set_capacity` | `provider_addr` |
| `set_service_capacity` | `provider_addr` |
| `add_attester` | `admin` |
| `remove_attester` | `admin` |
| `propose_admin` | `admin` |
| `accept_admin` | `new_admin` |
| `add_category` | `admin` |
| `deprecate_category` | `admin` |
| `set_category_gate` | `admin` |
| `record_provider_outcome` | `caller` |
| `providers_in` | none (view) |
| `get_provider_tags` | none (view) |
| `providers_by_tag` | none (view) |
| `set_provider_tags` | `provider_addr` |
| `deactivation_grace_until` | none (view) |
| `get_admin` | none (view) |
| `get_pending_admin` | none (view) |
| `get_provider` | none (view) |
| `get_provider_region` | none (view) |
| `list_providers` | none (view) |
| `provider_counts` | none (view) |
| `set_region` | `owner` |
| `get_region` | none (view) |
| `providers_in_region` | none (view) |
| `is_active_provider` | none (view) |
| `get_provider_country` | none (view) |
| `get_category` | none (view) |
| `is_category_active` | none (view) |
| `get_provider_verification_stats` | none (view) |
| `get_provider_verification_tier` | none (view) |
| `get_service` | none (view) |
| `get_services` | none (view) |
| `get_service_price` | none (view) |
| `get_upcoming_price` | none (view) |
| `is_service_available` | none (view) |
| `is_attester` | none (view) |
| `list_attesters` | none (view) |
| `get_capacity` | none (view) |
| `get_service_capacity` | none (view) |
| `add_verifier` | `admin` |
| `remove_verifier` | `admin` |
| `is_verifier` | none (view) |
| `set_voucher_contract` | `admin` |
| `get_voucher_contract` | none (view) |
| `record_attestation` | `voucher` |
| `record_dispute_upheld` | `voucher` |
| `record_rating` | `voucher` |
| `attester_stats` | none (view) |
| `provider_rating` | none (view) |
| `get_storage_version` | none (view) |
| `upgrade` | `admin` |
| `migrate` | `admin` |
| `version` | none (view) |
| `contract_info` | none (view) |

A signer is not the same as a role: `admin` must be the stored admin **and** sign, and the two checks are ordered so a wrong `admin` argument fails before any signature is requested.

### Errors

| # | Variant |
| --- | --- |
| 1 | `AlreadyInitialized` |
| 2 | `NotInitialized` |
| 3 | `NotAuthorized` |
| 4 | `ProviderNotFound` |
| 5 | `ProviderExists` |
| 6 | `ProviderNotActive` |
| 7 | `ServiceNotFound` |
| 8 | `InvalidPrice` |
| 9 | `InvalidCountry` |
| 10 | `EmptyName` |
| 11 | `NoPendingAdmin` |
| 12 | `PriceNoticeTooShort` |
| 13 | `PriceIncreaseNeedsNotice` |
| 14 | `InvalidTransition` |
| 15 | `LargePriceJumpNeedsConfirmation` |
| 16 | `MissingReasonCode` |
| 17 | `InvalidDepositAmount` |
| 18 | `TokenTransferFailed` |
| 19 | `TokenAmountMismatch` |
| 20 | `ValueTooLong` |
| 21 | `InvalidOperator` |
| 90 | `UnknownCategory` |
| 91 | `CategoryDeprecated` |
| 92 | `CategoryExists` |
| 93 | `InvalidExpiryWarningWindow` |
| 94 | `InvalidRating` |

### Events

| Event | Topics | Data |
| --- | --- | --- |
| `initialized` | — | `admin` |
| `provider_registered` | `provider` | `name`, `country`, `registered_at`, `category` |
| `provider_updated` | `owner` | `name`, `country` |
| `provider_region_set` | `provider` | `region` |
| `provider_category_changed` | `provider` | `category` |
| `provider_status_changed` | `provider` | `status`, `reason_code` |
| `deactivation_grace_started` | `provider` | `deactivated_at`, `grace_until` |
| `verification_evidence_set` | `provider` | `evidence_hash` |
| `verification_expiry_set` | `provider` | `expires_at` |
| `verification_expiring_soon` | `provider` | `expires_at`, `now` |
| `provider_tier_changed` | `provider`, `caller` | `outcome`, `attestation_count`, `dispute_count`, `tier` |
| `service_upserted` | `provider`, `code` | `label`, `price`, `metadata_uri` |
| `service_removed` | `provider` | `code` |
| `service_price_scheduled` | `provider`, `code` | `price`, `effective_at` |
| `service_availability_changed` | `provider`, `code` | `available` |
| `attester_added` | `attester` | — |
| `capacity_changed` | `provider` | `max_outstanding` |
| `service_capacity_changed` | `provider`, `code` | `max_active` |
| `attester_removed` | `attester` | — |
| `voucher_contract_set` | `admin` | `voucher` |
| `attestation_recorded` | `attester` | `voucher_id`, `attestations` |
| `dispute_upheld_recorded` | `attester` | `voucher_id`, `disputes_upheld` |
| `rating_recorded` | `provider` | `attester`, `voucher_id`, `rating`, `total`, `count` |
| `verifier_added` | `verifier` | — |
| `verifier_removed` | `verifier` | — |
| `operator_delegated` | `provider` | `operator` |
| `operator_revoked` | `provider` | — |
| `region_changed` | `provider` | `region` |
| `owner_proposed` | `owner` | `new_owner` |
| `owner_changed` | `owner` | `new_owner` |
| `provider_tags_updated` | `provider` | `tags` |

`admin_proposed` and `admin_changed` are defined once in `sci-common` and emitted by every contract that uses the two-step admin handover. See the [shared events](#shared-events-sci-common) table below.

> Fields listed under **Topics** are published in the event's topic list, **not** in its data map. The table is checked against the `#[contractevent]` structs in `contracts/registry/src/events.rs` by `event_table_in_the_docs_matches_the_source`; adding, renaming or moving a field fails that test until the table is updated in the same change.

The full schema — every topic, data field, type and the function that emits it — is in [Reading contract events](events.md).
`register_providers_batch` emits `provider_registered` once per entry.

---

## voucher

Escrow and the voucher state machine.

### Types

```rust
pub enum VoucherStatus {
    Funded = 0, Claimed = 1, Attested = 2,
    Settled = 3, Disputed = 4, Refunded = 5,
}

pub struct Voucher {
    pub id: u64,
    pub funder: Address,
    pub beneficiary_ref: BytesN<32>,   // opaque, no PHI
    pub provider: Address,
    pub service_code: u32,
    pub amount: i128,
    pub status: VoucherStatus,
    pub created_at: u64,
    pub expires_at: u64,
    pub claimed_at: u64,
    pub attested_at: u64,
    pub dispute_deadline: u64,
    pub disputed_at: u64,              // zero until disputed
    pub attester: Option<Address>,     // set by `attest`, paid at settlement
    pub updated_ledger: u32,           // ledger of the last write, 0 if pre-field
    pub response_code: u32,            // clinic's dispute response; 0 = none
    pub outcome_code: u32,             // attester's outcome; 0 = unspecified
    pub co_funder: Option<Address>,    // second funder, set while Funded
    pub co_funder_share: i128,         // the co-funder's part of `amount`
    pub fee_bps: u32,                  // fee snapshotted at funding; UNKNOWN_FEE_BPS if pre-field
}

pub struct Config {
    pub admin: Address,
    pub registry: Address,
    pub receipt_book: Address,
    pub token: Address,
    pub max_amount: i128,              // maximum single voucher, in token base units
    pub dispute_window: u64,
    pub fee_bps: u32,
    pub attester_share_bps: u32,       // part of fee_bps, never more
    pub fee_account: Address,
}

pub struct PendingConfig {
    pub fee_bps: u32,
    pub dispute_window: u64,
    pub fee_account: Address,
    pub effective_at: u64,            // earliest `apply_config` time
}

pub struct VoucherOptions {                       // create_voucher_with_options
    pub presence_commitment: Option<BytesN<32>>,  // sha256 of the patient's secret
    pub dispute_window: Option<u64>,              // per-voucher window, within the bounds
    pub purpose_tag: Option<String>,              // funder's accounting tag, <= MAX_PURPOSE_TAG_LEN bytes
}

pub struct Exposure {            // a clinic's open vouchers
    pub vouchers: u32,           // funded and not yet settled or refunded
    pub value: i128,             // what they escrow in total
}

pub struct Aggregate {           // one internal status bucket
    pub count: u32,
    pub total: i128,
}

pub struct StatusAggregate {     // one row of status_aggregates / clinic_aggregates
    pub status: VoucherStatus,
    pub count: u32,
    pub total: i128,
}
```

`Voucher` is what every function takes and returns. In storage it is kept positionally — an XDR vec of its values, without the id, which is already in the key — rather than as a map carrying every field name; for an attested voucher that is 276 bytes instead of 552, exactly half, and rent is charged on entry size (`stored_voucher_is_smaller_than_the_named_layout` prints both). Appending `updated_ledger` added 8 bytes to the stored entry (268 → 276); a voucher written before the field existed still decodes and reports `updated_ledger = 0`, meaning the ledger is unknown. `VoucherOptions` lives in its own entry, written only for a voucher that sets one. `purpose_tag` is a funder-set accounting tag — a program code or grant reference — bounded to `MAX_PURPOSE_TAG_LEN` (64) bytes (`PurposeTagTooLong` otherwise) and echoed verbatim in `voucher_created` and `voucher_settled` so downstream accounting can group vouchers without an off-chain lookup. It carries no protocol meaning: the contract never reads it to make a decision.

### Functions

| Function | Parameters | Returns | Auth |
| --- | --- | --- | --- |
| `initialize` | `admin, registry, receipt_book, token, max_amount, dispute_window, fee_bps, attester_share_bps, fee_account` | `()` | once |
| `create_voucher` | `funder, beneficiary_ref, provider, service_code, amount, expires_at` | `u64` | `funder` |
| `create_voucher_with_options` | `funder, beneficiary_ref, provider, service_code, amount, expires_at, options: VoucherOptions` | `u64` | `funder` |
| `create_voucher_at_price` | `funder, beneficiary_ref, provider, service_code, amount, expires_at, expected_price` | `u64` | `funder` |
| `add_co_funder` | `co_funder, voucher_id, amount` | `()` | `co_funder` |
| `reduce_amount` | `funder, voucher_id, new_amount` | `()` | `funder` |
| `redirect` | `funder, voucher_id, new_provider` | `()` | `funder` |
| `reassign` | `funder, voucher_id, new_ref` | `()` | `funder` |
| `transfer_voucher` / `transfer_beneficiary` | `funder, voucher_id, new_beneficiary_ref: BytesN<32>` | `()` | `funder` |
| `claim` | `provider, voucher_id` | `()` | `provider` (or delegated operator) |
| `claim_with_proof` | `provider, voucher_id, secret: Bytes` | `()` | `provider` (or delegated operator) |
| `release_claim` | `provider, voucher_id` | `()` | `provider` (or delegated operator) |
| `decline` | `provider, voucher_id, reason_code` | `()` | `provider` (or delegated operator) |
| `attest` | `attester, voucher_id` | `()` | `attester` |
| `attest_with_rating` | `attester, voucher_id, rating: u32` | `()` | `attester` |
| `dispute` | `funder, voucher_id, reason_code` | `()` | `funder` |
| `respond_to_dispute` | `provider, voucher_id, response_code` | `()` | `provider` |
| `release_claim` | `provider, voucher_id` | `()` | `provider` |
| `settle` | `voucher_id` | `()` | **none** |
| `settle_batch` | `voucher_ids: Vec<u64>` | `Vec<u64>` | **none** |
| `refund` | `voucher_id` | `()` | **none** |
| `cancel` | `funder, voucher_id` | `()` | `funder` |
| `resolve_dispute` | `admin, voucher_id, refund_funder: bool` | `()` | `admin` |
| `resolve_split` | `admin, voucher_id, to_provider: i128` | `()` | `admin` |
| `resolve_stale_disputes` | `admin, voucher_ids: Vec<u64>` | `u32` | `admin` |
| `set_attestation_cap` | `admin, cap: u32` | `()` | `admin` |
| `set_dispute_window_bounds` | `admin, min: u64, max: u64` | `()` | `admin` |
| `set_max_escrow_per_provider` | `admin, max: i128` | `()` | `admin` |
| `set_dispute_bond_bps` | `admin, bps: u32` | `()` | `admin` |
| `set_expiry_warning_intervals` | `admin, intervals: Vec<u64>` | `()` | `admin` |
| `get_expiry_warning_intervals` | — | `Vec<u64>` | view |
| `check_voucher_expiry` | `voucher_id` | `bool` | **none** |
| `set_escrow_cap_warn_bps` | `admin, bps: u32` | `()` | `admin` |
| `set_transfer_enabled` | `admin, enabled: bool` | `()` | `admin` |
| `schedule_max_amount` | `admin, max_amount: i128, effective_at: u64` | `()` | `admin` |
| `activate_max_amount` | — | `()` | **none** |
| `propose_config` | `admin, fee_bps, dispute_window, fee_account` | `()` | `admin` |
| `apply_config` | `admin` | `()` | `admin` |
| `propose_admin` | `admin, new_admin` | `()` | `admin` |
| `accept_admin` | `new_admin` | `()` | `new_admin` |
| `get_voucher` | `voucher_id` | `Voucher` | view |
| `get_voucher_options` | `voucher_id` | `VoucherOptions` | view |
| `get_dispute_window_bounds` | — | `(u64, u64)` | view |
| `refundable_at` | `voucher_id` | `u64` | view |
| `statuses` | `ids: Vec<u64>` | `Vec<(u64, VoucherStatus)>` | view |
| `get_max_escrow_per_provider` | — | `i128` | view |
| `get_escrow_cap_warn_bps` | — | `u32` | view |
| `get_fee_bounds` | — | `(u32, u32)` | view |
| `get_presence_threshold` | — | `i128` | view |
| `get_rounding_policy` | — | `RoundingPolicy` | view |
| `get_dispute_bond_bps` | — | `u32` | view |
| `get_dispute_bond` | `voucher_id` | `i128` | view |
| `get_settlement_delay` | — | `u64` | view |
| `dispute_priority` | `voucher_id` | `i128` | view |
| `status_aggregates` | — | `Vec<StatusAggregate>` | view |
| `clinic_aggregates` | `provider` | `Vec<StatusAggregate>` | view |
| `get_exposure` | `provider` | `Exposure` | view |
| `voucher_totals_by_status` | `status: VoucherStatus` | `StatusTotals` | view |
| `get_attestation_cap` | — | `u32` | view |
| `attestations_left` | `attester` | `u32` | view |
| `get_pending_admin` | — | `Option<Address>` | view |
| `get_pending_max_amount` | — | `Option<(i128, u64)>` | view |
| `get_transfer_enabled` | — | `bool` | view |
| `get_config` | — | `Config` | view |
| `next_voucher_id` | — | `u64` | view |
| `quote` | `amount` | `(i128, i128)` | view |
| `escrow_summary` | — | `(i128, i128)` | view |
| `version` | — | `String` | view |
| `contract_info` | — | `ContractInfo` | view |

`set_claim_grace_period` bounds the claimed-but-unattested grace window from one hour to thirty days; it defaults to seven days and affects the refund deadline for later calls. `set_address_screening` is off by default. When enabled, `set_sanctioned_address` rejects funding and payouts involving blocked addresses with `AddressSanctioned` and never changes an already escrowed voucher when the flag is only set after funding. `create_recurring_voucher` creates a template that materialises due instalments as ordinary vouchers; `cancel_recurring_voucher` stops future instalments while completed vouchers keep their normal lifecycle.

`max_amount` is the positive maximum amount for one voucher in the settlement token's smallest unit. The deployment default is 1,000,000,000 stroops (100 USDC at seven decimals). `create_voucher` accepts the cap itself and rejects larger amounts (`AmountExceedsMax`, #37). To change it, an admin calls `schedule_max_amount` with an `effective_at` at least 24 hours in the future; scheduling another value replaces the pending change and restarts the notice period. `activate_max_amount` is permissionless but succeeds only at or after that time. Until activation, the existing cap remains active. `get_pending_max_amount` returns the scheduled `(amount, effective_at)`, or `None`.

`fee_bps` is capped at 1000 (10%). `attester_share_bps` is the part of the voucher amount paid to the attester who confirmed delivery, and must be **no greater than `fee_bps`** (`InvalidAttesterShare`, #21). It is carved out of the fee, so the clinic's net is unchanged and the payouts sum exactly to the voucher amount. Zero keeps the pre-attester-share behaviour: the fee account receives the whole fee.

**The fee is set when a voucher is funded.** `Voucher.fee_bps` copies `Config.fee_bps` at `create_voucher`, and `settle` uses that stored value, so a later configuration change cannot alter the terms a funder was quoted. `quote` still reads the live configuration, because it prices new vouchers. Changing the fee, the default dispute window or the fee account is a two-step, delayed operation: `propose_config` announces it and `apply_config` activates it after `CONFIG_CHANGE_DELAY_SECS` (72 hours). The proposal and the activation each emit an event, so the change is visible to funders before it can affect them. Existing vouchers keep their snapshotted fee either way; see [Economics](../protocol/economics.md#fee-snapshots-and-delayed-configuration). A voucher written before the field existed decodes with `UNKNOWN_FEE_BPS` and settles at the fee in force at settlement, exactly as it did before.

`settle` and `refund` take no authorisation deliberately: a clinic that has delivered attested care must never depend on the funder or an operator to be paid. `settle_batch` is permissionless for the same reason and settles up to `MAX_SETTLE_BATCH` eligible vouchers in one call. [Running a settlement keeper](keepers.md) explains how to call them for everyone.

**Dispute bond.** `set_dispute_bond_bps(admin, bps)` makes a funder post a refundable bond with `dispute`: `bps` of the voucher amount, rounded down. It is `0` (off) by default and at most `MAX_DISPUTE_BOND_BPS` (1,000, or 10%); more fails with `InvalidDisputeBond`. `get_dispute_bond(voucher_id)` is the bond held now, and `escrow_summary` counts it as open escrow. Who gets it back is in [economics](../protocol/economics.md#the-dispute-bond).

### Authorisation matrix

Every public function, with the exact signer it demands. `AUTH_MATRIX` in `contracts/voucher/src/test.rs` drives both `authorisation_matrix_matches_every_public_function` — which calls each row and asserts `env.auths()` holds exactly that address — and this table, through `authorisation_table_in_the_docs_matches_the_matrix`.

| Function | Signer required |
| --- | --- |
| `initialize` | none (one-shot) |
| `create_voucher` | `funder` |
| `create_voucher_with_memo` | `funder` |
| `set_memo` | `funder` |
| `create_voucher_at_price` | `funder` |
| `create_voucher_with_options` | `funder` |
| `add_co_funder` | `co_funder` |
| `redirect` | `funder` |
| `reassign` | `funder` |
| `transfer_voucher` | `funder` |
| `transfer_beneficiary` | `funder` |
| `reduce_amount` | `funder` |
| `claim` | `provider` |
| `claim_with_proof` | `provider` |
| `decline` | `provider` |
| `release_claim` | `provider` |
| `set_presence_threshold` | `admin` |
| `set_claim_grace_period` | `admin` |
| `get_claim_grace_period` | none (view) |
| `set_address_screening` | `admin` |
| `set_sanctioned_address` | `admin` |
| `is_address_sanctioned` | none (view) |
| `is_address_screening_enabled` | none (view) |
| `create_recurring_voucher` | `funder` |
| `create_recurring_template` | `funder` |
| `cancel_recurring_voucher` | `funder` |
| `materialize_recurring_voucher` | `funder` |
| `get_recurring_voucher` | none (view) |
| `attest` | `attester` |
| `attest_with_outcome` | `attester` |
| `attest_with_rating` | `attester` |
| `dispute` | `funder` |
| `respond_to_dispute` | `provider` |
| `settle` | none (permissionless) |
| `refund` | none (permissionless) |
| `resolve_dispute` | `admin` |
| `resolve_split` | `admin` |
| `resolve_stale_disputes` | `admin` |
| `set_settlement_delay` | `admin` |
| `get_settlement_delay` | none (view) |
| `dispute_priority` | none (view) |
| `status_aggregates` | none (view) |
| `clinic_aggregates` | none (view) |
| `propose_admin` | `admin` |
| `accept_admin` | `new_admin` |
| `set_attestation_cap` | `admin` |
| `set_dispute_window_bounds` | `admin` |
| `set_expiry_warning_intervals` | `admin` |
| `get_expiry_warning_intervals` | none (view) |
| `check_voucher_expiry` | none (permissionless) |
| `set_max_escrow_per_provider` | `admin` |
| `set_escrow_cap_warn_bps` | `admin` |
| `set_dispute_bond_bps` | `admin` |
| `set_transfer_enabled` | `admin` |
| `schedule_max_amount` | `admin` |
| `activate_max_amount` | none (permissionless) |
| `get_dispute_window_bounds` | none (view) |
| `get_voucher_options` | none (view) |
| `get_max_escrow_per_provider` | none (view) |
| `get_escrow_cap_warn_bps` | none (view) |
| `get_presence_threshold` | none (view) |
| `extend_expiry` | `funder` |
| `get_fee_bounds` | none (view) |
| `get_dispute_bond_bps` | none (view) |
| `get_dispute_bond` | none (view) |
| `get_transfer_enabled` | none (view) |
| `get_exposure` | none (view) |
| `voucher_totals_by_status` | none (view) |
| `get_attestation_cap` | none (view) |
| `attestations_left` | none (view) |
| `get_pending_admin` | none (view) |
| `get_pending_max_amount` | none (view) |
| `refundable_at` | none (view) |
| `get_voucher` | none (view) |
| `statuses` | none (view) |
| `voucher_summary` | none (view) |
| `get_config` | none (view) |
| `next_voucher_id` | none (view) |
| `quote` | none (view) |
| `escrow_summary` | none (view) |
| `get_storage_version` | none (view) |
| `upgrade` | `admin` |
| `migrate` | `admin` |
| `version` | none (view) |
| `contract_info` | none (view) |
| `settle_batch` | none (permissionless) |
| `cancel` | `funder` |
| `propose_config` | `admin` |
| `apply_config` | `admin` |
| `get_pending_config` | none (view) |

`settle` and `refund` are the two permissionless rows, and that is the point:
anyone may trigger them, so a provider is never dependent on the funder or an
operator to be paid. `attest` demands an attester — and the contract separately
rejects the voucher's own provider even if it holds that role.

### What each function checks

**`create_voucher`** — amount > 0; expiry in the future; provider is `Active`; the service exists and is active; amount is between the listed price and 20% above it (`AmountBelowPrice` / `AmountAboveMaxPrice`, checked arithmetic, so `MathOverflow` is possible); the service is not paused (`ServiceUnavailable`); the clinic is below the capacity it declared in the registry (`ProviderAtCapacity`); the clinic's escrow plus this amount stays within the per-clinic cap (`EscrowCapReached`). Transfers the token *before* writing the voucher, so a failed transfer reverts everything.

**`set_max_escrow_per_provider`** — caller is admin; `max` ≥ 0 (`InvalidEscrowCap`). `0`, the default, is unlimited. The cap limits what one clinic can hold in escrow across all its open vouchers, so a verified clinic that turns out to be fraudulent is exposed to at most this much. `get_exposure(provider)` returns the clinic's open voucher count and escrowed value; both fall when a voucher settles or refunds, including through `resolve_dispute` and `resolve_split`, and the value falls by the refunded difference when `reduce_amount` lowers a voucher. Lowering the cap only affects new vouchers.

**`create_voucher_at_price`** — the same checks, plus the registry price must equal `expected_price` at execution (`PriceChanged`). Use it when the funder was shown a quote before signing: if the clinic changed the price in between, in either direction, nothing is escrowed and the client can re-quote. The old `create_voucher` entry point is unchanged and still reads the current price; it remains suitable for callers that do not show a price first.

**`reduce_amount`** — caller is the funder of this voucher (`NotAuthorized`); status is `Funded` (`InvalidStatus`); `new_amount` > 0 (`InvalidAmount`) and strictly below the escrowed amount (`AmountNotReduced`); the service is still listed (`ServiceNotOffered`); and `new_amount` ≥ the price the registry lists **at call time** (`AmountBelowPrice`). The difference goes straight back to the funder and the escrow keeps the rest; no fee is taken on money that never became care, and the `open_escrow` total follows the difference down. The price at call time is the floor, not the price at funding time: a clinic that has raised its price cannot have a funded voucher reduced below that price, and a clinic that has lowered it frees the funder to reduce further. A voucher whose service has been delisted cannot be reduced at all — there is no floor to reduce towards — and is refunded at expiry instead. Once the clinic has claimed the voucher the amount is what the clinic expects to be paid, so the reduction is closed.

**`create_voucher_with_options`** — everything `create_voucher` checks, plus: a `dispute_window`, when set, lies within `get_dispute_window_bounds()` (`InvalidDisputeWindow`). A voucher whose amount is above the presence threshold must set `presence_commitment` (`PresenceCommitmentRequired`). A `purpose_tag`, when set, is at most `MAX_PURPOSE_TAG_LEN` (64) bytes (`PurposeTagTooLong` otherwise); it carries no protocol meaning and is only ever echoed back in `voucher_created` and `voucher_settled` for downstream accounting. With every option unset and the threshold at 0 it is exactly `create_voucher`.

**`claim`** — caller is the named provider; provider is still `Active` in the registry; status is `Funded`; not expired; the voucher has no presence commitment (`PresenceProofRequired`); the clinic has not reached the per-service capacity it declared in the registry (`ServiceAtCapacity`).

**`claim_with_proof`** — the same checks as `claim`, for a voucher funded with a `presence_commitment`: `sha256(secret)` must equal it (`InvalidPresenceProof`), and a voucher without one is `NoPresenceCommitment`. The funder gives the secret to the patient, so a claim shows the clinic had the patient in front of it rather than only saying so. The secret becomes public with the claim; it was only ever good for that voucher.

**`decline`** — caller is the named provider; status is `Funded`. Returns the full escrow to the funder immediately, with no fee, and records the clinic's `reason_code` in `voucher_declined`. The existing `voucher_refunded` event is also emitted for the refund. The indexer needs `voucher_declined: ['provider']` in `TOPIC_FIELDS` in `sci-healthcare-backend/src/stellar/events.ts`.

**`attest`** — caller is a registry attester; caller is **not** the provider; status is `Claimed`; the attester has attestations left today. Stores the attester on the voucher and sets `dispute_deadline = now + dispute_window`.

**`attest`** — caller is a registry attester; caller is **not** the provider; status is `Claimed`; the attester has attestations left today. Stores the attester on the voucher and sets `dispute_deadline = now + window`, where `window` is the voucher's own `dispute_window` if it was funded with one and `Config.dispute_window` otherwise.

**`attest_with_rating`** — the same checks as `attest`, plus `rating` must be between 1 and 5 (`InvalidRating`). After attesting, the score is forwarded to the registry's `record_rating` on a best-effort basis: a registry refusal never blocks the attestation.

**`set_dispute_window_bounds`** — caller is admin; `1 ≤ min ≤ max` (`InvalidDisputeWindow`). The range a funder's per-voucher window must fall in; `DEFAULT_DISPUTE_WINDOW_BOUNDS` is one day to thirty. Applies to vouchers funded afterwards. Emits `dispute_window_bounds_changed`.

**`set_presence_threshold`** — caller is admin; `threshold` ≥ 0 (`InvalidPresenceThreshold`). Above the threshold, a new voucher must carry a `presence_commitment`; `0`, the default, disables the protocol-level requirement, and vouchers already funded are unaffected. Emits `presence_threshold_changed { admin, threshold }`; `get_presence_threshold` reads it.

**`set_rounding_policy`** — caller is admin. Decides who keeps the fraction when a basis-point share does not divide evenly: `Down` (the default, and what the contract did before the policy existed) leaves it with the clinic, `Nearest` rounds to the closest stroop with ties to the protocol, and `Up` always gives it to the protocol. Applies to the protocol fee and the attester share from the next call on; vouchers already settled are unaffected. Emits `rounding_policy_changed { admin, policy }`; `get_rounding_policy` reads it.

**`statuses`** — returns the current status of up to `MAX_STATUSES_PER_CALL` (50) vouchers, in the order the ids were given. Unknown ids are omitted and ids beyond the cap are ignored, so a larger wallet list is paged. It is a view and deliberately does **not** extend any voucher's TTL, unlike `get_voucher`.

**`set_attestation_cap`** — caller is admin; `cap` ≥ 1 (`InvalidAttestationCap`). Each attester may attest at most `cap` vouchers per UTC day (`timestamp / 86400`); the next is rejected with `AttestationCapReached` until midnight UTC, when the counter resets. The default is `DEFAULT_MAX_ATTESTATIONS_PER_DAY` (100). Counters live in temporary storage keyed by `(attester, day)`. The cap bounds what a stolen attester key can confirm before the admin removes it from the registry; `attestations_left(attester)` and the `remaining_today` field of `voucher_attested` show how close an attester is.

**`schedule_max_amount` / `activate_max_amount`** — only the admin may schedule a positive amount (`InvalidMaxAmount`), and the effective time must be at least `MAX_AMOUNT_CHANGE_DELAY_SECS` (24 hours) ahead (`MaxAmountNoticeTooShort`). A pending proposal can be replaced, which starts a fresh delay. Activation is permissionless; it fails before `effective_at` (`MaxAmountChangeNotReady`) or when no proposal exists (`NoPendingMaxAmount`). The cap applies to new vouchers only; existing vouchers remain valid if a later cap is lower.

**`dispute`** — caller is the funder; status is `Claimed`, or `Attested` and before the deadline.

**`settle`** — status is `Attested`; now ≥ `dispute_deadline`; now ≥ `dispute_deadline + get_settlement_delay()` (otherwise `SettlementDelayActive`); the contract still holds the voucher's amount (`EscrowShortfall` if the token issuer clawed escrow back); the token accepts the transfers (`TokenTransferFailed` if the issuer froze the escrow, the clinic or the attester). Pays the clinic `amount - fee`, the attester its share (`amount * attester_share_bps / 10_000`), and the fee account the remaining fee, then mints a receipt. The three payouts sum to `amount` exactly. If no attester is recorded — a dispute resolved for the provider without an attestation — the fee account receives the whole fee.

**`settle_batch`** — permissionless, and each id goes through the same eligibility check as `settle`. Unknown, already settled or refunded, still-claimed, and still-inside-the-window vouchers are skipped; the call returns only the ids it settled, in the order given. Each settlement keeps its own receipt and `voucher_settled` event, and transfers are not grouped across vouchers. More than `MAX_SETTLE_BATCH` (10) ids fail the whole call with `BatchTooLarge`. The limit is measured, not guessed: a full batch of ten settles at about 20.3M instructions, 45 ledger reads and 40 writes in the test environment, well inside the network's 100M instruction, 400-entry and 200-write caps; `a_batch_at_the_limit_settles_and_measures_resources` asserts those numbers.

**`cancel`** — caller is the voucher's funder (`NotAuthorized`); status is `Funded` (`InvalidStatus`). Returns the full amount to the funder through the same path as `refund` — no fee, escrow total and clinic exposure adjusted, TTL extended — and leaves the voucher `Refunded`. It is refused once the clinic has claimed the voucher, because a claim means care may already have happened; `decline`, `release_claim` and `refund` cover those cases. Cancelling twice is refused by the same status check. Emits `voucher_refunded` and then `voucher_cancelled` (topic `funder`; data `voucher_id`, `amount`), so an indexer that only understands refunds still sees the voucher close.

**`propose_config` / `apply_config`** — only the admin may propose or apply. A proposal carries a new `fee_bps`, `dispute_window` and `fee_account` and becomes usable only after `CONFIG_CHANGE_DELAY_SECS` (72 hours). The fee must be at most 1000 bps (`InvalidFee`) and at least `attester_share_bps` (`InvalidAttesterShare`); the dispute window must lie within `get_dispute_window_bounds()` (`InvalidDisputeWindow`). Proposing again replaces the pending change and restarts the delay. Applying before `effective_at` fails with `ConfigChangeNotReady`, and applying with nothing pending fails with `NoPendingConfig`. The token, registry, receipt book, maximum amount, attester share and admin are not part of a configuration change.

**`redeem`** — partial redemption in instalments. Status is `Attested` and now ≥ `dispute_deadline`; `amount` is positive (`InvalidAmount`) and no larger than the remaining balance (`InvalidAmount`). Pays the clinic `amount - fee`, the fee account the fee, then mints a receipt for `amount`. The voucher's `amount` becomes the remaining balance; once it reaches zero the voucher is `Settled` and a final `voucher_settled` is emitted. Emits `voucher_redeemed` with the instalment, its `net` and `fee`, and the `remaining` balance. Permissionless, like `settle`; the `redeem_by` / `claim_*` variants require the provider's signature and the provider must be the voucher's clinic. Aliases: `redeem_partial`, `partial_redeem`, `redeem_amount`, `redeem_installment`, `redeem_instalment`.

**`refund`** — status is `Funded` and either now ≥ `expires_at` or the provider is no longer active in the registry (so a suspended clinic's voucher is refundable immediately, before expiry), status is `Claimed` and now ≥ `expires_at + CLAIM_GRACE_SECS` (7 days), or status is `Disputed` and now ≥ `disputed_at + DISPUTE_RESOLUTION_SECS` (30 days). Suspension does not shorten the claim grace: care may already have been given. A stale dispute returns the full amount to the funder; no fee is taken. `refundable_at` returns the exact time, which is the current ledger time when a funded voucher's provider is inactive. It has the same `EscrowShortfall` and `TokenTransferFailed` checks as `settle`, and so do `resolve_dispute`, `resolve_split` and the refund in `reduce_amount`, which pay through the same paths. Either error reverts the whole call, so the voucher keeps its status; see [the settlement token's issuer](../protocol/trust.md#the-settlement-tokens-issuer).

**`redirect`** — caller is the funder; status is `Funded`. The replacement clinic must be active, offer the voucher's service, have it available, and list it at no more than the escrowed amount. Changes only the provider: amount, expiry and escrow are unchanged. Emits `voucher_redirected` with `funder` and `new_provider` topics and the previous provider, voucher id and service code in its data.

**`reassign`** — caller is the funder (`NotAuthorized`); status is `Funded` (`InvalidStatus`). Replaces `beneficiary_ref` with `new_ref` and changes nothing else: provider, service, amount, expiry and escrow are unchanged. Both references are opaque 32-byte values. Emits `voucher_reassigned` with the `funder` topic and the voucher id, old reference and new reference in its data. Once the clinic has claimed the voucher, the reference is closed.

**`propose_admin` / `accept_admin`** — two-step handover, identical in all three contracts. Proposing again replaces the nominee; nothing changes until the nominee signs `accept_admin`. On mainnet, hand admin to a 2-of-3 Stellar multisig account rather than a single key; see [Using a multisig admin](multisig-admin.md).

**`resolve_dispute`** — caller is admin; status is `Disputed`. Routes to funder or provider; no third destination exists.

**`resolve_stale_disputes`** — caller is admin; `voucher_ids` must hold 1 to `MAX_BATCH_RESOLVE` (20) ids (`EmptyBatch` #56, `BatchTooLarge` #57). Every listed voucher must be `Disputed` and at or past `disputed_at + DISPUTE_RESOLUTION_SECS` (30 days), or the whole call reverts (`InvalidStatus`, `NotYetExpired`, `VoucherNotFound`). Each voucher is refunded to the funder under the default rule, emits its own `dispute_resolved` and `voucher_refunded` events, and releases its escrow. Returns how many vouchers were resolved.

**`escrow_summary`** — a read-only solvency check returning `(open_escrow, token_balance)`. `open_escrow` is a running instance-storage total of every funded voucher that has not yet settled or refunded; it is increased by `create_voucher` and decreased by `settle`, `refund` and both outcomes of `resolve_dispute`, and by `reduce_amount` for the part that goes back to the funder. `token_balance` is the contract's real balance of the settlement token. The two are equal when the accounting is correct, so anyone can check the contract without scanning every voucher. No authorisation is required.

**`set_settlement_delay`** — caller is admin. Sets the hold period, in seconds, added after `dispute_deadline` before `settle` may release funds. `0`, the default, means no extra hold. During the hold `settle` fails with `SettlementDelayActive`, giving the admin time to review an attestation. The delay is read when `settle` runs, so a change applies to every attested voucher not yet settled. Emits `settlement_delay_changed { admin, delay }`; `get_settlement_delay` reads it.

**`dispute_priority`** — a read-only urgency score for the admin UI, available only while the voucher is `Disputed` (`InvalidStatus` otherwise). The score is `amount * (age_seconds + 1)`, where `age_seconds = now - disputed_at`; a larger voucher or an older dispute scores higher. The value saturates at `i128::MAX` instead of overflowing. Unknown ids return `VoucherNotFound`.

**Aggregate views (indexer reconciliation)** — `status_aggregates()` returns the global count and total amount of vouchers in each status; `clinic_aggregates(provider)` returns the same six rows scoped to one clinic. Rows are always in `VoucherStatus` order and include empty buckets. Both are read-only and are maintained on every voucher write: funding adds to `Funded`, each transition moves the count and amount to the new bucket, `add_co_funder` and `reduce_amount` adjust `amount` totals, `redirect` moves a voucher between clinic buckets, and `reassign` changes no totals. They are reconciliation sources for the indexer: the counts and totals derived from `voucher_created` and the lifecycle events must match these views, so an indexer can cross-check its projections with one cheap read instead of rescanning events. A voucher that was written by an older deployment before these views existed is reflected on its next write.

### Errors

| # | Variant |
| --- | --- |
| 1 | `AlreadyInitialized` |
| 2 | `NotInitialized` |
| 3 | `NotAuthorized` |
| 4 | `VoucherNotFound` |
| 5 | `ProviderNotActive` |
| 6 | `ServiceNotOffered` |
| 7 | `AmountBelowPrice` |
| 8 | `InvalidAmount` |
| 9 | `InvalidExpiry` |
| 10 | `InvalidStatus` |
| 11 | `VoucherExpired` |
| 12 | `NotYetExpired` |
| 13 | `DisputeWindowOpen` |
| 14 | `DisputeWindowClosed` |
| 15 | `InvalidFee` |
| 16 | `MathOverflow` |
| 17 | `NoPendingAdmin` |
| 18 | `ServiceUnavailable` |
| 19 | `AttestationCapReached` |
| 20 | `InvalidAttestationCap` |
| 21 | `InvalidAttesterShare` |
| 22 | `AmountNotReduced` |
| 23 | `EscrowShortfall` |
| 24 | `TokenTransferFailed` |
| 25 | `ProviderAtCapacity` |
| 26 | `EscrowCapReached` |
| 27 | `InvalidEscrowCap` |
| 28 | `PresenceProofRequired` |
| 29 | `InvalidPresenceProof` |
| 30 | `NoPresenceCommitment` |
| 31 | `InvalidDisputeWindow` |
| 35 | `AmountAboveMaxPrice` |
| 36 | `InvalidMaxAmount` |
| 37 | `MaxAmountNoticeTooShort` |
| 38 | `NoPendingMaxAmount` |
| 39 | `MaxAmountChangeNotReady` |
| 40 | `DisputeAlreadyResponded` |
| 41 | `InvalidResponseCode` |
| 42 | `SelfFunded` |
| 43 | `PresenceCommitmentRequired` |
| 44 | `AmountExceedsMax` |
| 45 | `PriceChanged` |
| 46 | `TokenAmountMismatch` |
| 47 | `InvalidPresenceThreshold` |
| 48 | `InvalidOutcomeCode` |
| 49 | `CoFunderAlreadySet` |
| 50 | `InvalidCoFunderAmount` |
| 51 | `InvalidCoFunder` |
| 52 | `ReceiptMintFailed` |
| 53 | `InvalidDisputeBond` |
| 54 | `InvalidExpiryWarningInterval` |
| 56 | `TransfersDisabled` |

### Events

| Event | Topics | Data |
| --- | --- | --- |
| `initialized` | — | `admin` |
| `voucher_created` | `funder`, `provider`, `beneficiary_ref` | `voucher_id`, `service_code`, `amount`, `created_at`, `expires_at`, `purpose_tag` |
| `voucher_claimed` | `provider` | `voucher_id`, `claimed_at`, `service_code`, `amount` |
| `voucher_redeemed_in_grace` | `provider` | `voucher_id`, `grace_until` |
| `voucher_declined` | `provider` | `voucher_id`, `reason_code`, `service_code`, `amount` |
| `voucher_attested` | `attester` | `voucher_id`, `attested_at`, `dispute_deadline`, `service_code`, `amount`, `remaining_today` |
| `voucher_disputed` | `funder` | `voucher_id`, `reason_code`, `service_code`, `amount` |
| `dispute_responded` | `provider` | `voucher_id`, `response_code` |
| `voucher_settled` | `provider` | `voucher_id`, `net`, `fee`, `service_code`, `amount`, `attester_share` |
| `voucher_redeemed` | `provider` | `voucher_id`, `amount`, `net`, `fee`, `remaining` |
| `voucher_refunded` | `funder` | `voucher_id`, `amount`, `service_code` |
| `voucher_cancelled` | `funder` | `voucher_id`, `amount` |
| `voucher_co_funded` | `co_funder` | `voucher_id`, `amount`, `total_amount` |
| `co_funder_refunded` | `co_funder` | `voucher_id`, `amount` |
| `voucher_amount_reduced` | `funder` | `voucher_id`, `service_code`, `previous_amount`, `amount`, `refunded` |
| `voucher_redirected` | `funder`, `new_provider` | `voucher_id`, `previous_provider`, `service_code` |
| `voucher_reassigned` | `funder` | `voucher_id`, `old_ref`, `new_ref` |
| `dispute_resolved` | `admin` | `voucher_id`, `refunded_funder`, `to_provider`, `fee`, `to_funder` |
| `attestation_cap_changed` | `admin` | `cap` |
| `dispute_window_bounds_changed` | `admin` | `min`, `max` |
| `escrow_cap_changed` | `admin` | `max` |
| `config_proposed` | `admin` | `fee_bps`, `dispute_window`, `fee_account`, `effective_at` |
| `config_changed` | `admin` | `fee_bps`, `dispute_window`, `fee_account` |
| `claim_released` | `provider` | `voucher_id` |
| `presence_threshold_changed` | `admin` | `threshold` |
| `voucher_contributed` | `funder` | `voucher_id`, `amount`, `total` |
| `voucher_series_created` | `funder` | `series_id`, `original_voucher_id`, `interval_secs` |
| `voucher_series_issued` | `funder` | `series_id`, `voucher_id`, `issued_count` |
| `voucher_memo_set` | `funder` | `voucher_id` |
| `dispute_bond_changed` | `admin` | `bps` |
| `dispute_bond_posted` | `funder` | `voucher_id`, `amount` |
| `dispute_bond_released` | `funder`, `provider` | `voucher_id`, `returned`, `forfeited` |
| `presence_threshold_changed` | `admin` | `threshold` |
| `voucher_expiring_soon` | `funder` | `voucher_id`, `provider`, `service_code`, `amount`, `expires_at`, `interval_secs`, `now` |
| `escrow_cap_warn_bps_changed` | `admin` | `bps` |
| `escrow_cap_warning` | `provider` | `exposure`, `cap`, `bps` |
| `voucher_transferred` | `funder` | `voucher_id`, `old_ref`, `new_ref` |
| `transfer_gate_changed` | `admin` | `enabled` |
`admin_proposed` and `admin_changed` are shared from `sci-common`; see the [shared events](#shared-events-sci-common) table below.

> The table is checked against the `#[contractevent]` structs in `contracts/voucher/src/events.rs` by `event_table_in_the_docs_matches_the_source`; adding, renaming or moving a field fails that test until the table is updated in the same change.
>
> Fields listed under **Topics** are published in the event's topic list, **not** in its data map. An indexer reading them off the data map gets `undefined`.
>
> The complete per-event reference, with decoded JS examples, is in [Reading contract events](events.md).
>
> Every event in this table has a snapshot test that reads the decoded XDR and asserts the exact topic list and data map — `*_event_snapshot` in each contract's `src/test.rs`. Changing a field name, moving a field between topic and data, or adding a field fails that test with a message naming `TOPIC_FIELDS` in `sci-healthcare-backend/src/stellar/events.ts`.
>
> Every lifecycle event now carries `service_code` and `amount`, appended **after** the fields each event already had, so one event says what was paid for without a storage lookup. The data map is keyed by field name (an XDR `ScMap`), and existing fields keep their positions: decoders that read by name — including `sci-healthcare-backend` — pick the new fields up without a breaking change. `voucher_refunded` already carried `amount`; it gains `service_code` only.
>
> `voucher_amount_reduced` is new, so it needs one line in the indexer: `voucher_amount_reduced: ['funder']` in `TOPIC_FIELDS` in `sci-healthcare-backend/src/stellar/events.ts`. Without it the event still decodes — the decoder falls back to no topic names — but the `funder` topic reads as `undefined`. Its data fields are read by name and need no decoder change.
>
> `dispute_responded` also needs `dispute_responded: ['provider']` in the indexer's `TOPIC_FIELDS` in `sci-healthcare-backend/src/stellar/events.ts`; this backend repository is maintained separately.

---

## receipt

A non-transferable record that a care episode was funded and settled. There is deliberately no transfer function.

### Types

```rust
pub struct Receipt {
    pub voucher_id: u64,
    pub beneficiary_ref: BytesN<32>,
    pub provider: Address,
    pub service_code: u32,
    pub amount: i128,
    pub fee: i128,
    pub net: i128,
    pub external_ref: Option<String>,
    pub settled_at: u64,
    pub created_at: u64,   // when the voucher was funded; 0 means unknown
}
```

`amount` is the gross value of the vouchers, `fee` the protocol fee taken from it at settlement and `net` what the clinic received: always `net + fee == amount`. A receipt minted before these two fields existed still decodes, with `fee = 0` and `net = amount` — the gross amount was all that layout recorded.

`external_ref` is an optional opaque pointer to an off-chain electronic health record identifier. It carries no patient health information. A receipt written before this field existed (the 8-field positional layout) still decodes with `external_ref = None`.

### Functions

| Function | Parameters | Returns | Auth |
| --- | --- | --- | --- |
| `initialize` | `admin, minter` | `()` | once |
| `propose_minter` | `admin, new_minter` | `()` | `admin` |
| `accept_minter` | `new_minter` | `()` | `new_minter` |
| `mint` | `minter, voucher_id, beneficiary_ref, provider, service_code, amount, fee, net` | `()` | `minter` |
| `mint_with_created_at` | `mint` arguments plus `created_at: u64` | `()` | `minter` |
| `provider_settlement_stats` | `provider` | `ProviderStats` | view |
| `bump` | `ids: Vec<u64>` | `()` | **none** |
| `get_receipt` | `voucher_id` | `Receipt` | view |
| `get_receipts` | `ids` | `Vec<Receipt>` | view |
| `bump` | `ids` | `()` | none (permissionless) |
| `get_receipt_proof` | `voucher_id` | `ReceiptProof` | view |
| `get_receipt_chain_head` | — | `BytesN<32>` | view |
| `verify_receipt_proof` | `proof` | `bool` | view |
| `count_for` | `beneficiary_ref` | `u32` | view |
| `provider_stats` | `provider` | `(u32, i128)` | view |
| `totals` | — | `(u32, i128)` | view |
| `receipts_of_provider` | `provider, start, limit` | `Vec<Receipt>` | view |
| `name` | — | `String` | none (view) |
| `symbol` | — | `String` | none (view) |
| `receipt_uri` | `voucher_id` | `String` | none (view) |
| `get_minter` | — | `Address` | view |
| `get_pending_minter` | — | `Option<Address>` | view |
| `get_admin` | — | `Address` | view |
| `get_storage_version` | — | `u32` | view |
| `version` | — | `String` | view |
| `contract_info` | — | `ContractInfo` | view |

Only the minter — the voucher contract — may mint. Contract instances are deployed before either is initialised, so the receipt book can name the voucher contract as minter in `initialize`. Changing the minter later is a two-step handover: `propose_minter` then `accept_minter`.

Both the admin and the minter are handed over in two steps. `propose_minter(admin, new_minter)` only records a nomination and emits `minter_proposed`; `accept_minter(new_minter)` is what changes `get_minter()`. A typo in the proposed address therefore cannot hand minting rights to the wrong contract, and cannot stop receipts, because the old minter keeps working until the nominee accepts. `get_pending_minter()` shows an outstanding nomination.

Receipts are soulbound: there is deliberately no transfer function, so a receipt stays bound to the beneficiary reference it was minted against. `name`, `symbol` and `receipt_uri` are read-only wallet metadata. `receipt_uri(voucher_id)` returns `https://receipts.sci.health/v1/receipt/<voucher_id>` — the voucher id only, no patient or beneficiary data — so explorers can display the receipt without exposing any PHI.

`mint` records the settlement split as well as the gross amount: `fee` is the protocol fee and `net` is what the clinic received, so a clinic's accounts can reconcile a receipt without pairing it with the settlement event. The voucher contract passes the same three numbers it paid out, and a split that does not add up is refused with `AmountSplitMismatch` (#10).

`get_receipts(ids)` reads several receipts in one call, in the order the ids were given. Unknown ids are skipped rather than failing the whole call, and at most `MAX_RECEIPTS_PER_CALL` (50) ids are read; the rest are ignored exactly like unknown ids. A care summary therefore reads a patient's history in one simulation instead of one per receipt.

`mint` also appends the voucher id to a per-provider index, so a clinic can prove its track record to a funder or auditor without an indexer. `receipts_of_provider(provider, start, limit)` returns that clinic's receipts in mint order, newest last. `limit` is capped at `MAX_RECEIPTS_PAGE` (50); page with `start += returned.len()`. The index is keyed by provider address, so two clinics' receipts never mix, and a provider with no receipts gets an empty vector rather than an error.

**`provider_stats`** — a clinic's on-chain track record in one call: `(count, total_amount)`, the receipts minted for that provider and the sum of their amounts, read straight from `ProviderCount(provider)` and `ProviderTotal(provider)`. Exact and read-only: no signature, no indexer, and a provider with no receipts gets `(0, 0)` rather than an error. Both entries are extended on read like every other persistent entry. `mint` keeps both with **checked arithmetic** (`checked_add`): a count or total that would overflow is refused with `MathOverflow` (#9) instead of wrapping, so a clinic's record can never understate what it was paid.

**`totals`** returns the protocol-wide `(receipt_count, total_amount)` and is updated atomically by every successful `mint`. Both counters use checked arithmetic and refuse an overflowing mint with `MathOverflow` (#9). On an already-deployed instance, the aggregate starts at zero and counts mints after this change; it does not reconstruct older receipts.

**Settlement duration.** `mint_with_created_at` also takes the ledger time the voucher was funded, which the voucher contract passes as `voucher.created_at`. `settled_at - created_at` is then the real elapsed time from funding to settlement, added to `ProviderDuration(provider)` as a sum and a count with checked arithmetic. `provider_settlement_stats(provider)` reports `ProviderStats { total_receipts, total_settled_amount, average_settlement_secs, timed_receipts, untimed_receipts }`. The average is only over receipts whose creation time is known: receipts written before the field existed read `created_at = 0` and are reported in `untimed_receipts`, **never counted as zero seconds**, because that would claim instant settlement nobody measured. A creation time after `settled_at` is stored as unknown for the same reason. When no timed receipt exists, `average_settlement_secs` is 0 and `timed_receipts` says there is nothing to average. The receipt entry grows by one value (the positional layout is append-only) and an older eight-value receipt is rewritten in the current layout the first time it is read. A voucher contract that predates `mint_with_created_at` still works: `mint` remains, and the receipt is stored with an unknown duration.

**`bump(ids)`** is permissionless and extends the persistent TTL of existing receipts without changing their fields. Reading each id restores an archived entry before its TTL is extended. It accepts at most `MAX_RECEIPTS_PER_BUMP` (50) ids; larger batches fail with `BatchTooLarge` (#11), and missing ids are ignored. Split larger lists into separate calls.

### Authorisation matrix

Every public function, with the exact signer it demands. `AUTH_MATRIX` in `contracts/receipt/src/test.rs` drives both `authorisation_matrix_matches_every_public_function` and this table.

| Function | Signer required |
| --- | --- |
| `initialize` | none (one-shot) |
| `propose_minter` | `admin` |
| `accept_minter` | `new_minter` |
| `mint` | `minter` |
| `mint_with_created_at` | `minter` |
| `provider_settlement_stats` | none (view) |
| `propose_admin` | `admin` |
| `accept_admin` | `new_admin` |
| `get_pending_admin` | none (view) |
| `get_pending_minter` | none (view) |
| `get_receipt` | none (view) |
| `get_receipts` | none (view) |
| `bump` | none (permissionless) |
| `get_receipt_proof` | none (view) |
| `get_receipt_chain_head` | none (view) |
| `verify_receipt_proof` | none (view) |
| `count_for` | none (view) |
| `provider_stats` | none (view) |
| `totals` | none (view) |
| `receipts_of_provider` | none (view) |
| `name` | none (view) |
| `symbol` | none (view) |
| `receipt_uri` | none (view) |
| `get_minter` | none (view) |
| `get_admin` | none (view) |
| `get_storage_version` | none (view) |
| `upgrade` | `admin` |
| `migrate` | `admin` |
| `correct_receipt` | `admin` |
| `version` | none (view) |
| `contract_info` | none (view) |

### Errors

| # | Variant |
| --- | --- |
| 1 | `AlreadyInitialized` |
| 2 | `NotInitialized` |
| 3 | `NotAuthorized` |
| 4 | `ReceiptNotFound` |
| 5 | `ReceiptExists` |
| 6 | `InvalidAmount` |
| 7 | `NoPendingAdmin` |
| 8 | `NoPendingMinter` |
| 9 | `MathOverflow` |
| 10 | `AmountSplitMismatch` |
| 11 | `BatchTooLarge` |
| 12 | `ProofNotFound` |

### Events

| Event | Topics | Data |
| --- | --- | --- |
| `initialized` | — | `admin` |
| `minter_proposed` | `admin` | `pending_minter` |
| `minter_changed` | — | `minter` |
| `receipt_minted` | `beneficiary_ref`, `provider` | `voucher_id`, `service_code`, `amount`, `settled_at` |
| `receipt_corrected` | `voucher_id`, `new_voucher_id` | `admin`, `reason` |
| `batch_receipts_issued` | `provider` | `service_code`, `count`, `total_amount` |

`admin_proposed` and `admin_changed` are shared from `sci-common`; see the [shared events](#shared-events-sci-common) table below.

The indexer should treat `minter_proposed` as a pending state only: `get_minter()` changes on `minter_changed`, after the nominee accepts.

The table is checked against the `#[contractevent]` structs in `contracts/receipt/src/lib.rs` by `event_table_in_the_docs_matches_the_source`; adding, renaming or moving a field fails that test until the table is updated in the same change.

## faucet (testnet only)

Lets anyone trying the demo get test USDC without a server holding the issuer key. The demo token's Stellar Asset Contract names the faucet as its admin, so `drip` can mint. **Never point it at a real asset.** `scripts/deploy-faucet.sh` refuses mainnet.

| Function | Parameters | Returns | Auth |
| --- | --- | --- | --- |
| `initialize` | `admin, token, amount, cooldown, daily_cap, lifetime_cap` | `()` | once |
| `drip` | `to` | `i128` | `to` |
| `set_drip` | `admin, amount, cooldown` | `()` | `admin` |
| `set_paused` | `admin, paused` | `()` | `admin` |
| `set_daily_cap_exempt` | `admin, address, exempt` | `()` | `admin` |
| `is_daily_cap_exempt` | `address` | `bool` | view |
| `release_token_admin` | `admin, new_admin` | `()` | `admin` |
| `get_config` | — | `FaucetConfig` | view |
| `next_drip_at` | `to` | `u64` (0 if allowed now) | view |
| `version` | — | `String` | view |
| `contract_info` | — | `ContractInfo` | view |

`drip` requires the recipient's signature, so one wallet cannot drain the faucet into addresses it does not control, and each address may drip once per `cooldown`. A classic account needs a trustline for the token first; the token reports a missing one as its error `#13`.

`initialize` sets a `daily_cap` — the total base units the faucet may mint per UTC day across every address combined. The counter resets at each day boundary, and drips beyond it are rejected with `DailyCapReached`. The admin can pause the faucet with `set_paused(admin, true)` without giving up the token admin role; while paused, every `drip` is rejected with `Paused`.

`initialize` also sets a per-address `lifetime_cap`: the total base units one address may ever receive. It is tracked in a persistent counter per address and never resets, so an address at its cap is rejected with `LifetimeCapReached` even on a new UTC day. A `lifetime_cap` of `0` means unlimited; a negative value is rejected with `InvalidAmount`. The counter is TTL-extended on every read and write.

`set_drip(admin, amount, cooldown)` changes the drip amount and per-address cooldown at runtime without redeploying, emitting `drip_changed { amount, cooldown }` so indexers and the admin audit trail see every change. Validation bounds the new settings: `amount` must be positive and no larger than the shared `daily_cap` (`InvalidAmount`), so one drip can never be permanently blocked by the cap, and `cooldown` must be at most `MAX_COOLDOWN_SECS` (30 days; `0` is allowed) so a typo cannot lock every address out for longer than a demo period. `initialize` applies the same bounds. The deployment script passes `DRIP`, `COOLDOWN`, `DAILY_CAP` and `LIFETIME_CAP` environment variables, so each network or demo deployment can choose its own configuration.

On testnet the faucet drips 50 USDC once a day: [`CCB25WG7DQ2CSNXPTOHZO2PDZ324FQPZLH3LSNCCLWYM3FEH52GEXC47`](https://stellar.expert/explorer/testnet/contract/CCB25WG7DQ2CSNXPTOHZO2PDZ324FQPZLH3LSNCCLWYM3FEH52GEXC47).

### Authorisation matrix

Every public function, with the exact signer it demands. `AUTH_MATRIX` in `contracts/faucet/src/test.rs` drives both `authorisation_matrix_matches_every_public_function` and this table, through `authorisation_table_in_the_docs_matches_the_matrix`.

| Function | Signer required |
| --- | --- |
| `initialize` | none (one-shot) |
| `drip` | `to` |
| `set_drip` | `admin` |
| `set_paused` | `admin` |
| `set_daily_cap_exempt` | `admin` |
| `is_daily_cap_exempt` | none (view) |
| `release_token_admin` | `admin` |
| `get_config` | none (view) |
| `next_drip_at` | none (view) |
| `version` | none (view) |
| `contract_info` | none (view) |

| # | Error |
| --- | --- |
| 1 | `AlreadyInitialized` |
| 2 | `NotInitialized` |
| 3 | `NotAuthorized` |
| 4 | `InvalidAmount` |
| 5 | `CoolingDown` |
| 6 | `DailyCapReached` |
| 7 | `Paused` |
| 8 | `LifetimeCapReached` |

### Events

| Event | Topics | Data |
| --- | --- | --- |
| `dripped` | `to` | `amount` |
| `drip_changed` | — | `amount`, `cooldown` |
| `daily_cap_exemption_changed` | `address` | `exempt` |

`drip_changed` is published by `set_drip` so configuration changes are auditable. Its data map is keyed by field name; topics are unchanged.

`daily_cap_exemption_changed` is published by `set_daily_cap_exempt` every time the admin adds or removes an address from the daily-cap exemption list, so the list stays auditable off-chain even though storage only holds the addresses currently exempt.

---

## sponsor

`contracts/sponsor` - the sponsorship desk. A sponsor deposits a budget and
sets rules; whenever a voucher qualifies, the desk funds a **second voucher**
for the same care, through the voucher contract. The match is an ordinary
voucher: the clinic claims it, an attester confirms it, the funder can dispute
it, and it settles or refunds through the same code as every other voucher.
The desk only decides *whether* a match happens and what it costs the sponsor.

The sponsor's available budget is what it deposited, minus what is committed
to open matches, plus what came back from refunded matches, minus what it
withdrew. `reconcile_sponsor` (permissionless) brings a sponsor's open matches
up to date with the voucher contract, so settled matches stop counting as
open and refunded ones return to the budget.

### Rules

| Field | Meaning |
| --- | --- |
| `match_bps` | The match as a share of the voucher's amount: `10_000` is one-for-one, `20_000` two-for-one. At most `MAX_MATCH_BPS` (200,000). |
| `cap_per_voucher` | The most the sponsor adds to any one voucher. |
| `min_voucher_amount` | The least a voucher must be worth to qualify. Zero means no minimum. |
| `min_voucher_age_secs` | How long a voucher must have been funded before it qualifies (the anti-farming wait). |
| `eligible_countries` | ISO 3166-1 alpha-2 codes the clinic must be registered in. Empty means any country. |
| `eligible_service_codes` | Service codes that qualify. Empty means any service. |
| `eligible_providers` | Provider addresses that qualify. Empty means any provider, at most 20. |
| `cap_per_provider` | Most this sponsor may commit to one provider across its matches. Zero means no per-provider cap. Worked out per provider and reduced when a matched voucher is refunded. |

### Geographic targeting

`set_geo_rules(sponsor, GeoRules)` narrows the country filter to ISO 3166-2
subdivisions. It is stored under its own key, so rules written before region
targeting existed keep working: a sponsor with no `GeoRules` matches by country
alone, exactly as before.

| Field | Meaning |
| --- | --- |
| `eligible_regions` | `Vec<RegionTarget>`, at most `MAX_GEO_TARGETS` (20). Empty means no geographic restriction. |
| `RegionTarget.country` | ISO 3166-1 alpha-2 code, two uppercase ASCII letters. |
| `RegionTarget.region` | ISO 3166-2 subdivision code **without** the country prefix: `"LA"` for `NG-LA`. Empty targets the whole country. |

A clinic qualifies when any target matches its country, and either the target
names the whole country or the clinic's declared region equals the target's. A
clinic decides its region itself with `registry.set_provider_region`; one that
has not declared a region is **ineligible** for a region-specific target rather
than guessed at, and so is one whose registry cannot answer.

### Recurring commitments

One epoch is used by commitments and by the leaderboard: the admin sets it with
`set_epoch_config(admin, epoch_secs, epoch_start)`, and `current_epoch()` is
`(now - epoch_start) / epoch_secs`. The default is seven-day epochs beginning at
ledger time zero; `epoch_secs` must lie between `MIN_EPOCH_SECS` (1 hour) and
`MAX_EPOCH_SECS` (1 year).

**Soroban contracts do not run on a schedule.** A commitment is a reservation
plus an explicit, permissionless call:

1. `create_commitment(sponsor, amount_per_epoch, start_at, end_at)` reserves
   `amount_per_epoch * epochs` from the sponsor's available budget, where
   `epochs` is how many epochs fit between `start_at` and `end_at` (at most
   `MAX_COMMITMENT_EPOCHS`, 52). Reserved money is neither matchable nor
   withdrawable, so the same funds cannot be spent twice. A commitment needs
   rules set first, and each sponsor may hold at most `MAX_COMMITMENTS_PER_SPONSOR`
   (10).
2. `process_commitment(commitment_id)` releases one epoch's share into the
   sponsor's available matching budget for every epoch that has already begun.
   It is permissionless and idempotent: a second call in the same epoch releases
   nothing, and at most `MAX_EPOCHS_PER_PROCESS` (12) epochs are released per
   call, so a commitment that fell behind is caught up over several calls.
   **Somebody has to call it** — a keeper, the app or the sponsor. Nothing in
   the contract fires by itself.
3. `cancel_commitment(sponsor, commitment_id)` returns everything still
   reserved to the sponsor's available budget and stops further releases.

Every state change appends an entry to the sponsor's commitment ledger
(`commitment_ledger(sponsor, start, limit)`): kind `0` created, `1` epoch
released, `2` cancelled, `3` completed.

### Leaderboard

`leaderboard(epoch, start, limit)` ranks the sponsors seen in one epoch: matched
amount descending, then distinct beneficiaries descending. Ties keep the order
they first entered the epoch's ranking, which makes the order deterministic.
Beneficiaries are counted once per sponsor per epoch, so five vouchers for one
patient are one beneficiary. `limit` is capped at `MAX_LEADERBOARD_PAGE` (50),
and at most `MAX_LEADERBOARD_ENTRIES` (100) sponsors are ranked per epoch; a
sponsor past that cap is still counted in `epoch_stats`. A finished epoch keeps
its ranking, so last epoch's board stays readable.

A sponsor can also restrict matches to service categories with `set_eligible_categories(sponsor, categories)`, using the registry's category codes; `get_eligible_categories` reads the list and an empty list allows any category. When the list is non-empty, `match_voucher` requires the service code to be in the list and active in the registry's category catalogue (`is_category_active`), otherwise it fails with `ServiceNotEligible`. The setting emits `categories_set`.

`get_sponsor_dashboard(sponsor)` (alias `sponsor_dashboard`) returns a `SponsorDashboard` with the sponsor's cumulative `total_matched`, current `remaining_budget`, count of unique `beneficiaries_reached`, `active_rules` and `eligible_categories`.

**`match_voucher`** - caller is the sponsor. The desk is not paused; the
sponsor has rules; the voucher exists, is `Funded`, is not expired and has not
been matched; the sponsor did not fund it and neither did the desk (no
self-matching, no matching a match); it is old enough and large enough; the
clinic's country (`registry.get_provider_country`), any geographic targets set
with `set_geo_rules`, provider list, and service code are eligible; the match
(`amount * match_bps / 10_000`, capped at `cap_per_voucher`) is not zero, fits
the available budget, and stays within `cap_per_provider` when one is set; and
the sponsor has fewer than `MAX_OPEN_MATCHES` (20) open matches. When a
per-provider cap appears full, the desk reconciles open matches first so a
refunded match releases its share of the cap. The voucher contract then
creates the matching voucher and applies its own checks (clinic active,
service listed and not paused, amount between the service price and 20% above
it); a refusal comes back as `VoucherCallFailed`. So a match larger than 1.2
times the service price, whatever the ratio, is refused. The voucher contract exposes
`voucher_summary` for this check, declared over primitives so the two
contracts share no types.

**`reclaim_expired_budget`** - caller is the sponsor. `rules.ends_at` is set
(not `0`, `NoExpiryConfigured`) and has passed (`CampaignNotExpired`
otherwise). Reconciles the sponsor's books the same way `withdraw` does, then
transfers out whatever is left unmatched (`available_of`) and publishes
`budget_reclaimed`. Money already committed to an open or settled match is
untouched, since `available_of` never counts it. It is `withdraw` narrowed to
a single, auditable sweep for a finished campaign, with its own event so the
indexer can tell the two apart; a sponsor can still call `withdraw` for the
same money at any time, expiry or not.

### Authorisation matrix

Every public function, with the exact signer it demands. `AUTH_MATRIX` in `contracts/sponsor/src/test.rs` drives both `authorisation_matrix_matches_every_public_function` and this table, through `authorisation_table_in_the_docs_matches_the_matrix`.

| Function | Signer required |
| --- | --- |
| `initialize` | none (one-shot) |
| `deposit` | `sponsor` |
| `set_rules` | `sponsor` |
| `match_voucher` | `sponsor` |
| `withdraw` | `sponsor` |
| `reclaim_expired_budget` | `sponsor` |
| `reconcile_sponsor` | none (permissionless) |
| `propose_admin` | `admin` |
| `accept_admin` | `new_admin` |
| `set_paused` | `admin` |
| `get_config` | none (view) |
| `get_sponsor` | none (view) |
| `get_rules` | none (view) |
| `available_budget` | none (view) |
| `get_match` | none (view) |
| `get_match_of` | none (view) |
| `get_exposure` | none (view) |
| `budget_summary` | none (view) |
| `set_geo_rules` | `sponsor` |
| `set_epoch_config` | `admin` |
| `create_commitment` | `sponsor` |
| `process_commitment` | none (permissionless) |
| `cancel_commitment` | `sponsor` |
| `get_geo_rules` | none (view) |
| `get_epoch_config` | none (view) |
| `current_epoch` | none (view) |
| `get_commitment` | none (view) |
| `commitments_of` | none (view) |
| `commitment_ledger` | none (view) |
| `reserved_budget` | none (view) |
| `epoch_stats` | none (view) |
| `leaderboard` | none (view) |
| `get_pending_admin` | none (view) |
| `version` | none (view) |
| `contract_info` | none (view) |

### Errors

| Code | Name | Code | Name |
| --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | 14 | `VoucherTooNew` |
| 2 | `NotInitialized` | 15 | `VoucherTooSmall` |
| 3 | `NotAuthorized` | 16 | `MatchBelowPrice` |
| 4 | `InvalidAmount` | 17 | `BudgetExhausted` |
| 5 | `InvalidRules` | 18 | `WithdrawExceedsBudget` |
| 6 | `RulesNotSet` | 19 | `TooManyOpenMatches` |
| 7 | `VoucherNotFound` | 20 | `Paused` |
| 8 | `VoucherNotFunded` | 21 | `VoucherCallFailed` |
| 9 | `VoucherExpired` | 22 | `ProviderNotEligible` |
| 10 | `AlreadyMatched` | 23 | `ServiceUnavailable` |
| 11 | `SelfMatchNotAllowed` | 24 | `MatchTooSmall` |
| 12 | `CountryNotEligible` | 25 | `MathOverflow` |
| 13 | `ServiceNotEligible` | 26 | `CapExceeded` |
|  |  | 27 | `NoPendingAdmin` |

### Events

| Event | Topics | Data |
| --- | --- | --- |
| `initialized` | - | `admin` |
| `budget_deposited` | `sponsor` | `amount`, `available` |
| `rules_set` | `sponsor` | `match_bps`, `cap_per_voucher`, `min_voucher_amount`, `min_voucher_age_secs`, `starts_at`, `ends_at`, `cap_per_provider`, `cap_per_country`, `max_match_share_bps` |
| `match_created` | `sponsor`, `original_voucher_id` | `matched_voucher_id`, `provider`, `service_code`, `amount`, `matched_at` |
| `match_settled` | `sponsor` | `matched_voucher_id`, `amount` |
| `match_refunded` | `sponsor` | `matched_voucher_id`, `amount` |
| `categories_set` | `sponsor` | `categories` |
| `budget_withdrawn` | `sponsor` | `amount`, `available` |
| `geo_rules_set` | `sponsor` | `targets`, `eligible_regions` |
| `epoch_config_set` | `admin` | `epoch_secs`, `epoch_start` |
| `commitment_created` | `sponsor`, `commitment_id` | `amount_per_epoch`, `epochs`, `reserved`, `start_at`, `end_at` |
| `commitment_epoch_released` | `sponsor`, `commitment_id` | `epoch`, `amount`, `reserved` |
| `commitment_cancelled` | `sponsor`, `commitment_id` | `released` |
| `commitment_completed` | `sponsor`, `commitment_id` | `epochs` |
| `withdraw_notice_changed` | `admin` | `notice_secs` |
| `withdraw_requested` | `sponsor` | `amount`, `unlock_at` |
| `withdraw_request_cancelled` | `sponsor` | - |
| `budget_reclaimed` | `sponsor` | `amount`, `available` |

`admin_proposed` and `admin_changed` are shared from `sci-common`; see the [shared events](#shared-events-sci-common) table below.

These events are new to the indexer: `sci-healthcare-backend` decodes them
once their topic names are added to `TOPIC_FIELDS` in `src/stellar/events.ts`.
The table is checked against the `#[contractevent]` structs in
`contracts/sponsor/src/events.rs` by `event_table_in_the_docs_matches_the_source`;
adding, renaming or moving a field fails that test until the table is updated in
the same change.

---

## Contract info (sci-common)

Every contract stores its version and enabled features in its instance storage
when it is initialised, under the shared key `ContractInfoKey::ContractInfo`.
`contract_info()` returns that entry; no signature is required. It works from
any external tool or the indexer, including one that reads the instance entry
directly rather than calling the contract.

```rust
pub struct ContractInfo {
    pub version: u32,   // major << 16 | minor << 8 | patch
    pub features: u64,  // bitfield; bit N is set when feature N is enabled
}
```

`version` is the crate version packed into one number: for example `0.2.0`
is `0x000200` (512). It matches the string returned by `version()`.
`features` has one bit per feature; a bit is set when the build includes that
feature. `contract_info().has_feature(flag)` tests that every bit in `flag` is
set. Bits are added, never reassigned, so a tool can cache what a bit meant.
The view falls back to the running build's compiled-in values when an older
deployment has nothing stored yet; `migrate` on the upgradable contracts
rewrites the entry for the running build.

| Contract | Bit | Feature | Flag |
| --- | --- | --- | --- |
| registry | 0 | `upgrade` and `migrate` | `FEATURE_UPGRADE` |
| registry | 1 | Service category catalogue and gate | `FEATURE_SERVICE_CATEGORIES` |
| registry | 2 | Refundable registration deposits | `FEATURE_REGISTRATION_DEPOSIT` |
| registry | 3 | `register_providers_batch` | `FEATURE_BATCH_REGISTRATION` |
| registry | 4 | Attester track record (`attester_stats`) | `FEATURE_ATTESTER_STATS` |
| registry | 5 | Provider capacity (`set_capacity`, `get_capacity`) | `FEATURE_PROVIDER_CAPACITY` |
| registry | 6 | Verifier role | `FEATURE_VERIFIER_ROLE` |
| registry | 7 | Verification expiry and warnings | `FEATURE_VERIFICATION_EXPIRY` |
| registry | 8 | Paged discovery (`list_providers`, `providers_in`) | `FEATURE_PAGED_DISCOVERY` |
| voucher | 0 | `upgrade` and `migrate` | `FEATURE_UPGRADE` |
| voucher | 1 | Dispute bonds | `FEATURE_DISPUTE_BOND` |
| voucher | 2 | Settlement hold (`set_settlement_delay`) | `FEATURE_SETTLEMENT_DELAY` |
| voucher | 3 | Dispute urgency score (`dispute_priority`) | `FEATURE_DISPUTE_PRIORITY` |
| voucher | 4 | Status aggregates (`status_aggregates`, `clinic_aggregates`) | `FEATURE_STATUS_AGGREGATES` |
| voucher | 5 | Presence commitments | `FEATURE_PRESENCE_COMMITMENT` |
| voucher | 6 | Co-funding (`add_co_funder`) | `FEATURE_CO_FUNDING` |
| voucher | 7 | Clinic dispute responses | `FEATURE_DISPUTE_RESPONSE` |
| voucher | 8 | Attester share of the protocol fee | `FEATURE_ATTESTER_SHARE` |
| voucher | 9 | Per-clinic escrow cap and exposure views | `FEATURE_ESCROW_CAP` |
| voucher | 10 | Per-attester daily attestation cap | `FEATURE_ATTESTATION_CAP` |
| voucher | 11 | Provider capacity check at funding | `FEATURE_PROVIDER_CAPACITY` |
| receipt | 0 | `upgrade` and `migrate` | `FEATURE_UPGRADE` |
| receipt | 1 | Wallet metadata (`name`, `symbol`, `receipt_uri`) | `FEATURE_WALLET_METADATA` |
| receipt | 2 | Provider track record | `FEATURE_PROVIDER_TRACK_RECORD` |
| receipt | 3 | Batch receipt reads (`get_receipts`) | `FEATURE_BATCH_READ` |
| receipt | 4 | Batch TTL bump (`bump`) | `FEATURE_BATCH_BUMP` |
| receipt | 5 | Protocol-wide totals (`totals`) | `FEATURE_PROTOCOL_TOTALS` |
| faucet | 0 | Shared daily cap | `FEATURE_DAILY_CAP` |
| faucet | 1 | Per-address lifetime cap | `FEATURE_LIFETIME_CAP` |
| faucet | 2 | Pausing drips | `FEATURE_PAUSE` |
| sponsor | 0 | Pausing deposits and matches | `FEATURE_PAUSE` |
| sponsor | 1 | Per-provider sponsorship caps | `FEATURE_PER_PROVIDER_CAP` |
| sponsor | 2 | Reconcile open matches | `FEATURE_RECONCILE` |

---

## Shared events (sci-common)

The two admin-handover events are defined once in `contracts/common/src/admin.rs`
and emitted by every contract that uses the two-step handover (`registry`,
`voucher`, `receipt`, and `sponsor`). Moving the definition to `sci-common`
means five copies cannot drift apart, and an indexer needs only one decoder for
both events across all contracts.

| Event | Topics | Data |
| --- | --- | --- |
| `admin_proposed` | `admin` | `pending_admin` |
| `admin_changed` | — | `new_admin` |

`upgraded` (no topics; data `new_wasm_hash`) is shared by the three upgradable
contracts, `registry`, `voucher` and `receipt`. It is in its own crate,
`contracts/common-upgrade`, so the other contracts do not carry its interface
spec; see [contract wasm size](wasm-size.md).

The topics and data are byte-identical to the per-contract definitions they
replaced, so existing indexers and event decoders need no change.

---

## Runnable example

[`examples/lifecycle.ts`](../../examples/lifecycle.ts) runs the whole lifecycle against testnet — registers and activates a clinic, lists its service, funds a voucher, claims, attests, waits out the dispute window, settles, and prints the minted receipt — using `@stellar/stellar-sdk` and local keys. Contract ids come from `deployments/testnet.env`. See the README section "Run the lifecycle in TypeScript"; CI type-checks the script.

---

## Storage lifetime (TTL)

Soroban does not keep an entry forever. Every persistent entry carries a
*time to live* measured in ledgers, and an entry that runs out is archived: it
leaves the live ledger, and the next caller that needs it has to restore it
first. At roughly five seconds per ledger, 17,280 ledgers is a day.

Every contract extends the TTL of what it touches, so what is in normal use
stays in the live ledger. These are the numbers, all in ledgers:

| Entry | Durability | Extended when | Threshold | Extend to |
| --- | --- | --- | --- | --- |
| Contract instance (config, admin, id counter) — all contracts | instance | every write | 7 days | 30 days |
| `RegistrationDepositConfig` (registry) | instance | every registry write and deposit-config read | 7 days | 30 days |
| `Voucher(id)` | persistent | every read and write | 30 days | 90 days |
| `Provider`, `Service`, `Attester`, `Verifier`, `ProviderRegion(provider)` | persistent | every read and write | 30 days | 90 days |
| `Receipt(id)`, `Count(beneficiary_ref)` | persistent | every read and write | 30 days | 90 days |
| `ProviderCount(provider)`, `ProviderTotal(provider)`, `ProviderReceipt(provider, index)`, `ProviderDuration(provider)` | persistent | every mint, `receipts_of_provider` / `provider_stats` reads, and `provider_settlement_stats` reads | 30 days | 90 days |
| `TotalCount`, `TotalAmount` (receipt) | instance | every receipt mint and `totals` read | 7 days | 30 days |
| Sponsor `Sponsor(address)`, `Match(id)`, `OriginalOf(id)`, `GeoRules(address)`, `Commitment(id)`, `SponsorCommitments(address)`, `Reserved(address)`, `CommitmentLedgerCount(address)`, `CommitmentLedger(address, index)`, `EpochStats(epoch, sponsor)`, `EpochBeneficiary(epoch, sponsor, beneficiary_ref)`, `EpochRanking(epoch)` | persistent | every read and write | 30 days | 90 days |
| Sponsor `ReservedTotal`, `CommitmentCount`, `EpochConfig` | instance | every write | 7 days | 30 days |
| Faucet `LastDrip(address)` | temporary | every drip | 1 day | 7 days |
| Faucet `LifetimeDripped(address)` | persistent | every drip and lifetime-cap read | 30 days | 90 days |

"Extended when" is a threshold, not a refresh on every call: the TTL is only
pushed back out once the remaining life drops below the threshold. A read on
day 10 of a 90-day entry does nothing; a read on day 61 of the same entry
resets it to 90 days.

### What happens to an entry nobody touches

**A voucher that is never read, claimed or refunded has lapsed by day 90.**
The contract instance around it may still be alive — other vouchers keep that
extended — but the voucher's own entry is gone from the live ledger. The money
is not lost and the voucher is not invalidated. Since protocol 23 a lapsed
persistent entry is *restored* rather than refused: the read that needs it
recreates it from the archive, and the entry comes back with the network's
minimum persistent TTL (`4096` ledgers in the test environment) before the
contract's own read path extends it again.

That restore is not free. The caller pays a restore fee, and on a real network
the RPC has to include the entry in the transaction's restore set. So the
practical rule for a funder who funded a voucher and forgot about it for three
months: the refund still works, but it costs a little more. `scripts/` and the
app should read a voucher before operating on it rather than after.

These expectations are tested, not assumed:

- `contracts/voucher/src/test.rs` — `live_voucher_survives_sixty_days_of_activity`,
  `settled_voucher_and_its_receipt_survive_sixty_days_of_activity`,
  `abandoned_voucher_is_restored_and_still_refunds`,
  `contract_instance_survives_sixty_days_of_writes` and
  `writes_extend_the_contract_instance`.
- `contracts/registry/src/test.rs` — `provider_service_and_attester_survive_sixty_days_of_activity`
  and `registry_reads_restore_a_lapsed_entry`.
- `contracts/receipt/src/test.rs` — `receipt_survives_sixty_days_of_activity`,
  `receipt_read_restores_a_lapsed_entry` and `count_for_extends_its_own_entry`.

### Storage read and write costs

Every public entry point has a committed read and write count in
`contracts/<crate>/storage-counts.md`. The count comes from running the same
`AUTH_MATRIX` case as the authorisation test once in the state that makes the
call valid, then reading `memory_read_entries` and `write_entries` from
`Env::cost_estimate().resources()`.

| Contract | Table |
| --- | --- |
| registry | [`contracts/registry/storage-counts.md`](../../contracts/registry/storage-counts.md) |
| voucher | [`contracts/voucher/storage-counts.md`](../../contracts/voucher/storage-counts.md) |
| receipt | [`contracts/receipt/storage-counts.md`](../../contracts/receipt/storage-counts.md) |
| sponsor | [`contracts/sponsor/storage-counts.md`](../../contracts/sponsor/storage-counts.md) |
| faucet | [`contracts/faucet/storage-counts.md`](../../contracts/faucet/storage-counts.md) |

The tests fail on any change, including a decrease: the committed table would
otherwise stop describing the code. Regenerate intentionally with:

```bash
just storage-counts
# or: ./scripts/refresh-storage-counts.sh
```

Explain a changed count in the pull request. An increase is a fee and
entry-limit regression, and a decrease is a cost improvement worth recording.

### Entry-point cost budgets

The voucher and registry `AUTH_MATRIX` suites assert native Soroban test-host
CPU and memory estimates against per-entry-point suite budgets. The checks are
a CI regression guard; native-host estimates are not deployed-WASM gas
measurements and should not be substituted for a Stellar transaction
simulation. Each public entry point is exercised in the valid, typical fixture
used by the authorization matrix. Calls with variable-size inputs need
separate worst-case fixtures before their budget can be treated as
worst-case coverage.

### Stored-type upgrade safety

Entries written by one release may outlive the release that wrote them. Each
contract keeps XDR fixtures for the `#[contracttype]` values it stores under
`contracts/<crate>/fixtures/stored_types/`. The
`stored_type_fixtures_decode_against_current_code` test decodes each fixture
with the current types and compares it with a freshly built value.

Adding, removing, renaming or reordering a field makes the old fixture fail to
decode (or decode to a different value). That is a breaking storage change: keep
the old layout, put new fields under a new data key with a default, or add a
versioned migration (see the [upgrade runbook](upgrade-runbook.md)) before refreshing the fixture. Refreshing is deliberately
explicit and should happen only at release time:

```bash
just stored-type-fixtures
# or: ./scripts/refresh-stored-type-fixtures.sh
```

The same tests honour `UPDATE_STORAGE_COUNTS=1` and
`UPDATE_STORED_TYPE_FIXTURES=1` when run directly with `cargo test`.

### Event XDR golden files

Every `#[contractevent]` the contracts publish — one topic naming it, the rest
of its `#[topic]` fields, and its data map — is the shape the indexer in
sci-healthcare-backend decodes. A field added, renamed, reordered or moved
between the topic list and the data map changes that shape, often silently,
since Rust alone does not fail a struct literal that merely gained a field with
a sensible default.

Each contract's own test suite golden-checks the exact XDR of a representative
instance of every event it emits against a committed fixture under
`contracts/<crate>/fixtures/event_xdr/<event>.hex`, via the shared
`sci_common::test::event_xdr_fixture::check_event_xdr` helper, defined in
`contracts/common/src/test.rs` so the coverage job's own exclusion of
`src/test.rs` applies to it too (gated behind the `testutils` Cargo feature,
enabled only in each contract's `[dev-dependencies]`, so it never reaches the
wasm build). The test fails with
a byte-level diff the moment an event's encoding changes, whether or not any
other assertion in the same test would have caught it.

Regenerate intentionally, after confirming the new shape is the one you meant,
with:

```bash
just event-xdr-fixtures
# or: ./scripts/refresh-event-xdr-fixtures.sh
```

The same tests honour `UPDATE_EVENT_XDR_FIXTURES=1` when run directly with
`cargo test -p <crate>`.

---

## Building, releasing and verifying the contracts

### The build

`scripts/build-wasm.sh` is the build. The release workflow, `scripts/deploy.sh`
and `scripts/verify-deployments.sh` all call it, so the wasm that is released,
the wasm that is deployed and the wasm a verifier builds are the same bytes.

```bash
./scripts/build-wasm.sh          # writes dist/*.wasm and dist/SHA256SUMS
```

Four rules make that possible, and every one of them is a trap if it is
ignored:

| Rule | Why |
| --- | --- |
| The toolchain is pinned in `rust-toolchain.toml` (1.96.0) | a different rustc emits different code |
| The release profile is fixed in the workspace `Cargo.toml` (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`) | different flags mean different bytes |
| The **whole workspace** is built in one cargo invocation | cargo unifies features per package, so `cargo build -p sci-registry` links a different `soroban-sdk` than `cargo build` and produces different bytes |
| The cargo registry path is remapped out of the artefact (`--remap-path-prefix`) | the Soroban SDK embeds the absolute path of its own source in its panic messages, so without this the wasm carries the builder's home directory |
| The result is optimised with `wasm-opt -Oz` (binaryen 133) | the release pins the optimiser version, so the optimised bytes do not change under us |

**What "reproducible" covers.** Two builders that use the same toolchain, the
same profile and the same host platform get the same bytes: the same source
built in two different directories, and inside the pinned `rust:1.96.0`
container, both produce identical wasm. It does **not** cover a build on a
different operating system: some dependencies in the tree behave differently
when they are compiled on Windows, which changes the order of a few internal
helper functions in the wasm.

**What is on testnet today.** The contracts on testnet were deployed from an
older commit, built on the maintainer's Windows machine before this recipe
existed. They carry that machine's paths, so a fresh build does not reproduce
their bytes even though it exposes exactly the same interface. The voucher is
further behind: its lifecycle events do not carry `service_code` and `amount`
yet, so the deployed voucher is not the one in this repository. Redeploying
with `./scripts/deploy.sh testnet --force` fixes both.

### Deploying safely

`scripts/deploy.sh` refuses to replace an existing
`deployments/<network>.env` unless you pass `--force`, because replacing live
addresses breaks every app and indexer pointed at them. Preview first:

```bash
./scripts/deploy.sh testnet --dry-run   # prints every command, sends nothing
./scripts/deploy.sh testnet             # first deployment
./scripts/deploy.sh testnet --force     # intentional replacement
```

The dry run does not build, call `stellar`, write the env file or send a
transaction. It prints the commands with visible placeholders for the ids it
would discover. `scripts/test-deploy.sh` exercises the refusal, `--force` and
`--dry-run` paths without a network.

`deploy.sh` is a **testnet** tool: it deploys a test USDC asset from the
`$ISSUER` identity. It is not the mainnet deployment procedure. Do not point it
at mainnet; use the reviewed process in the [mainnet launch checklist](mainnet-checklist.md).

### Operating a deployment

Three scripts cover what happens after `deploy.sh`. Each reads `deployments/<network>.env`, and each was run against a local `stellar/quickstart` node.

**Rotating the admin** — `./scripts/rotate-admin.sh <network> <new-admin-identity>` hands registry, voucher and receipt to a new key in the two steps each contract requires: the current admin (`ADMIN`, default `sci-admin`) proposes on all three, then the new key accepts on all three. A preflight reads every admin first and refuses to start if any is neither the current nor the new key. The script stops at the first failed call; nothing changes until `accept_admin`, so a stop leaves the old admin in charge and a re-run picks up where it stopped. It reads each admin back, prints a summary and records the new `ADMIN_ADDRESS` in the env file. `--dry-run` prints the commands without sending anything. The faucet keeps its own admin. For a multisig admin, see [Using a multisig admin](multisig-admin.md).

**Checking the wiring** — `./scripts/verify-deployment.sh [network] [--env-file FILE]` reads each contract's configuration through read-only simulations and checks it against the env file: the voucher's `registry`, `receipt_book`, `token`, `admin`, `fee_bps`, `fee_account` and `dispute_window`, the receipt book's minter (the voucher) and admin, the registry's admin, and the faucet's token when there is one. Every check prints `PASS` or `FAIL` and any failure exits non-zero. Expected fee, window and fee account default to what `deploy.sh` uses (`FEE_BPS`, `DISPUTE_WINDOW`, `FEE_ACCOUNT` override them). This is the wiring check; `verify-deployments.sh` is the bytecode check, and a deployment should pass both.

**Seeding at volume** — `./scripts/seed-large.sh <network> <clinics> <vouchers>` registers and activates clinics across ten countries with three services each, then funds vouchers cycling through every state: Funded, Claimed, Attested, Settled, Disputed and Refunded. Clinic and funder identities (`sci-large-clinic-N`, `sci-large-funder-N`) are created once and reused, and an already-registered clinic is skipped. Settled and Refunded need the dispute window and an expiry to pass; the script waits up to `MAX_WAIT` (300 s), so on a local node deploy with `DISPUTE_WINDOW=30` to get every state. It reads every voucher back and prints the count per state. It refuses to run against mainnet.

### Integrating from another app

Wallets and remittance apps can call the contracts directly. The
[integration guide](integration.md) has runnable JavaScript for deriving a
beneficiary reference, quoting the fee, funding a voucher, reading its status
and reading receipts.

### The release

Pushing a `v*` tag runs `.github/workflows/release.yml`, which tests, builds
and attaches to the GitHub release:

- `sci_registry.wasm`, `sci_voucher.wasm`, `sci_receipt.wasm`, `sci_faucet.wasm` — the optimised contracts,
- `sci_registry.json`, `sci_voucher.json`, `sci_receipt.json`, `sci_faucet.json` — each contract's interface spec, exported from the released wasm with `stellar contract info interface --wasm <file> --output json`. It is the same interface the host exposes, so bindings can be generated and a deployment checked without building or downloading the wasm. `scripts/export-specs.sh` does the export and rewrites `SHA256SUMS` to cover the specs,
- `SHA256SUMS` — the SHA-256 of every file, wasm and specs,
- release notes that explain how to compare the hash with a deployed contract.

Comparing a deployed contract with a release is one command:

```bash
stellar contract info hash --contract-id <CONTRACT_ID> --network testnet
grep sci_voucher.wasm SHA256SUMS
```

The two hashes must be identical. The released interface spec compares the
same way, without a local build:

```bash
stellar contract info interface --contract-id <CONTRACT_ID> \
  --network testnet --output json > deployed.json
diff deployed.json sci_voucher.json
```

To rebuild the specs from a local build, run `./scripts/export-specs.sh` after
`./scripts/build-wasm.sh`; it needs the Stellar CLI and writes
`dist/sci_<contract>.json` next to each wasm.

### The check

```bash
./scripts/verify-deployments.sh testnet
```

For every contract in `deployments/testnet.env` the script fetches the
deployed wasm with `stellar contract fetch` and compares it with the local
build twice:

- **hash** — the SHA-256 of the whole file. Equal hashes mean the deployed
  bytes are the bytes this source produces.
- **interface** — the contract interface (functions, types, errors and events)
  as the Stellar host reads it, through `stellar contract info interface`.
  Equal interfaces mean the deployed contract behaves like the source even when
  the bytes differ.

The script exits non-zero when either differs. `--wasm-dir DIR` compares
against wasm files you already have (the artefacts from a release, for
example) instead of building; `--skip-build` reuses what is already in that
directory.

### Coverage

CI measures coverage with `cargo llvm-cov` and fails when it drops. The
contract sources are at **98.14% of lines** and **96.01% of regions**; the
thresholds in `.github/workflows/ci.yml` sit just under, at 98% and 95%. Test
files are excluded from the measurement: the number that matters is how much of
the contract code the tests reach. Raise the threshold in the same pull
request that adds the tests.

`just coverage` runs the same check locally, with the same exclusions and
thresholds (install `cargo-llvm-cov` 0.9.1 and the `llvm-tools-preview`
component first):

```bash
rustup component add llvm-tools-preview
cargo install --locked cargo-llvm-cov --version 0.9.1
just coverage
```

### Dependencies

`cargo deny check` runs in CI against the policy in `deny.toml`: the RustSec
advisory database, the licence allow list, the duplicate and wildcard bans and
the source allow list. There are no exceptions today. If one is needed, it has
to carry a reason:

```toml
[advisories]
ignore = [{ id = "RUSTSEC-0000-0000", reason = "why this does not apply" }]
```

Run it locally with:

```bash
cargo install --locked cargo-deny --version 0.20.2
cargo deny check
```

### Before mainnet

The contracts are unaudited and have only run on testnet. The
[mainnet launch checklist](mainnet-checklist.md) lists the code, key,
parameter, monitoring, communication and rollback gates, each with an owner and
the evidence required. Do not deploy to mainnet until it is signed off.
