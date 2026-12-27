---
title: Contract interface reference
nav_order: 23
---

# Contract interface reference

Generated from the contract wasm interface specs, the same data
`stellar contract info interface` reads: every function signature, type,
error code and event each contract exposes. Do not edit this page by hand;
change the contracts or the renderer and run
`./scripts/generate-interface-reference.sh`.

Reference version: `0.2.0`.

## registry

56 functions, 1 error enum, 24 events, 18 custom types.

### Functions

#### `accept_admin`

`accept_admin(new_admin: Address) -> Result<(), RegistryError>`

> The nominated address accepts and becomes admin.

| Parameter | Type | Description |
| --- | --- | --- |
| `new_admin` | `Address` | — |

#### `add_attester`

`add_attester(admin: Address, attester: Address) -> Result<(), RegistryError>`

> Grants attester rights. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `attester` | `Address` | — |

#### `add_category`

`add_category(admin: Address, code: u32, label: String) -> Result<(), RegistryError>`

> Adds an active service category. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `code` | `u32` | — |
| `label` | `String` | — |

#### `add_verifier`

`add_verifier(admin: Address, verifier: Address) -> Result<(), RegistryError>`

> Grants verifier rights. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `verifier` | `Address` | — |

#### `attester_stats`

`attester_stats(attester: Address) -> AttesterStats`

> An attester's track record: attestations made and disputes upheld
> against them. All zero for an address with no record. Kept after the
> attester is removed.

| Parameter | Type | Description |
| --- | --- | --- |
| `attester` | `Address` | — |

#### `check_verification_expiry`

`check_verification_expiry(provider_addr: Address) -> Result<bool, RegistryError>`

> Permissionless: fires `VerificationExpiringSoon` once per
> `verification_expires_at` cycle if `now` falls inside the configured
> warning window before it lapses.
>
> Returns whether a warning fired on this call. Callers (off-chain
> schedulers, or anyone) can poll this cheaply; no harm comes from
> calling it early, late, or more than once a cycle.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |

#### `deprecate_category`

`deprecate_category(admin: Address, code: u32) -> Result<(), RegistryError>`

> Marks a category inactive, so new services can no longer use it. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `code` | `u32` | — |

#### `get_admin`

`get_admin() -> Result<Address, RegistryError>`

#### `get_capacity`

`get_capacity(provider_addr: Address) -> u32`

> Most vouchers the clinic accepts outstanding at once; `0` is
> unlimited. `voucher` reads this before funding.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |

#### `get_category`

`get_category(code: u32) -> Option<{"value_type":{"udt":{"name":"Category"}}}>`

| Parameter | Type | Description |
| --- | --- | --- |
| `code` | `u32` | — |

#### `get_pending_admin`

`get_pending_admin() -> Option<{"value_type":"address"}>`

#### `get_provider`

`get_provider(provider_addr: Address) -> Result<Provider, RegistryError>`

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |

#### `get_provider_country`

`get_provider_country(provider_addr: Address) -> String`

> The country a provider is registered in, as an ISO 3166-1 alpha-2
> code. Empty when the provider is not registered.
>
> The check `sponsor` relies on before matching a voucher for a clinic
> in one of its countries. Declared over primitives so the two
> contracts share no types.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |

#### `get_provider_region`

`get_provider_region(provider_addr: Address) -> String`

> The ISO 3166-2 subdivision code a provider declared, or an empty
> string when it has not declared one.
>
> Empty rather than `Option` so the slice of this contract the sponsor
> desk depends on stays over primitives. Read-only; the entry is
> TTL-extended like every other persistent read.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |

#### `get_service`

`get_service(provider_addr: Address, code: u32) -> Result<ServiceItem, RegistryError>`

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |

#### `get_service_price`

`get_service_price(provider_addr: Address, code: u32) -> i128`

> Price for a provider's service, or 0 if absent or inactive.
>
> A scheduled price is returned from its `effective_at` onwards.
>
> A paused service still reports its price, so `voucher` can tell
> "not offered" apart from "temporarily unavailable".
>
> Returns a primitive rather than a struct so the voucher contract can
> validate pricing over a cross-contract interface without having to
> redeclare this contract's types.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |

#### `get_services`

`get_services(provider_addr: Address, codes: Vec<u32>) -> Vec<ServiceItem>`

> Returns the subset of `codes` that this provider actively bills for.
>
> Batched so a client can price a whole catalog in one RPC round trip
> instead of one call per service.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `codes` | `Vec<u32>` | — |

#### `get_storage_version`

`get_storage_version() -> u32`

> Storage layout version, or 0 if not yet set.

#### `get_upcoming_price`

`get_upcoming_price(provider_addr: Address, code: u32) -> Result<(i128, u64), RegistryError>`

> The scheduled price and when it takes effect, or `(0, 0)` if no
> change is pending. Lets apps warn funders about an upcoming price.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |

#### `get_voucher_contract`

`get_voucher_contract() -> Option<{"value_type":"address"}>`

> The voucher contract allowed to record attester outcomes, if set.

#### `initialize`

`initialize(admin: Address) -> Result<(), RegistryError>`

> Sets the administrator. Callable exactly once.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |

#### `is_active_provider`

`is_active_provider(provider_addr: Address) -> bool`

> The check `voucher` relies on before escrowing any funds.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |

#### `is_attester`

`is_attester(addr: Address) -> bool`

| Parameter | Type | Description |
| --- | --- | --- |
| `addr` | `Address` | — |

#### `is_category_active`

`is_category_active(code: u32) -> bool`

| Parameter | Type | Description |
| --- | --- | --- |
| `code` | `u32` | — |

#### `is_service_available`

`is_service_available(provider_addr: Address, code: u32) -> bool`

> Whether the service is listed, active and not paused \xe2\x80\x94 the second
> check `voucher` makes before escrowing, after the price.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |

#### `is_verifier`

`is_verifier(addr: Address) -> bool`

| Parameter | Type | Description |
| --- | --- | --- |
| `addr` | `Address` | — |

#### `list_attesters`

`list_attesters(start: u32, limit: u32) -> Vec<Address>`

> Attesters in addition order, paged by `start` and `limit`.

| Parameter | Type | Description |
| --- | --- | --- |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `list_providers`

`list_providers(start: u32, limit: u32) -> Vec<Provider>`

> Providers in registration order, paged by `start` and `limit`.
>
> `start` is the index of the first provider to return; `limit` is capped
> at `MAX_PROVIDERS_PAGE` so one read cannot exceed host limits. Page by
> calling again with `start += returned.len()`. An empty registry or a
> `start` beyond the end returns an empty list. No signature is required;
> this is the on-chain discovery any app or auditor can use instead of
> trusting an indexer.

| Parameter | Type | Description |
| --- | --- | --- |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `migrate`

`migrate(admin: Address) -> Result<(), RegistryError>`

> Migrates the contract storage layout after an upgrade. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |

#### `propose_admin`

`propose_admin(admin: Address, new_admin: Address) -> Result<(), RegistryError>`

> Nominates a new admin. Takes effect only once they accept.
>
> Two steps so a typo in the new address cannot permanently strand
> provider verification. Proposing again replaces the earlier nominee.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_admin` | `Address` | — |

#### `provider_counts`

`provider_counts() -> (u32, u32, u32)`

> Returns provider counts by lifecycle status: `(pending, active, suspended)`.

#### `providers_by_tag`

`providers_by_tag(tag: String, start: u32, limit: u32) -> Vec<Provider>`

> Returns `Active` providers matching `tag` (case-insensitive ASCII),
> paged by `start` and `limit` (capped at `MAX_PROVIDERS_PAGE`).
>
> Invalid or unknown tags return an empty list.

| Parameter | Type | Description |
| --- | --- | --- |
| `tag` | `String` | — |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `providers_in`

`providers_in(country: String, start: u32, limit: u32) -> Vec<Provider>`

> The subset of providers in a given country, paged by `start` and `limit`.
>
> Only `Active` providers are returned. `limit` is capped at
> `MAX_PROVIDERS_PAGE` so one read cannot exceed host limits. Page by
> calling again with `start += returned.len()`. An empty registry or a
> `start` beyond the end returns an empty list. No signature is required;
> this is the on-chain discovery any app or auditor can use instead of
> trusting an indexer.

| Parameter | Type | Description |
| --- | --- | --- |
| `country` | `String` | — |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `providers_in_region`

`providers_in_region(country: String, region_prefix: String, start: u32, limit: u32) -> Vec<Provider>`

> The subset of `Active` providers in a country whose region starts
> with `region_prefix`, paged by `start` and `limit` over the same
> per-country index `providers_in` uses \xe2\x80\x94 so this costs the same as
> `providers_in` plus an in-memory filter, not a second on-chain index.
> A provider that never set a region never matches a non-empty prefix.

| Parameter | Type | Description |
| --- | --- | --- |
| `country` | `String` | — |
| `region_prefix` | `String` | — |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `record_attestation`

`record_attestation(voucher: Address, attester: Address, voucher_id: u64) -> Result<(), RegistryError>`

> Counts an attestation. Only the voucher contract, from `attest`.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher` | `Address` | — |
| `attester` | `Address` | — |
| `voucher_id` | `u64` | — |

#### `record_dispute_upheld`

`record_dispute_upheld(voucher: Address, attester: Address, voucher_id: u64) -> Result<(), RegistryError>`

> Counts a dispute upheld against an attester. Only the voucher contract,
> when the admin refunds the funder of an attested voucher in full.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher` | `Address` | — |
| `attester` | `Address` | — |
| `voucher_id` | `u64` | — |

#### `register_provider`

`register_provider(owner: Address, name: String, country: String, category: ProviderCategory) -> Result<(), RegistryError>`

> Self-registers a provider in `Pending` state.
>
> Registration is permissionless; activation is not. A provider cannot
> receive vouchers until an admin moves it to `Active`.

| Parameter | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `name` | `String` | — |
| `country` | `String` | — |
| `category` | `ProviderCategory` | — |

#### `registration_deposit`

`registration_deposit() -> Option<{"value_type":{"udt":{"name":"RegistrationDepositConfig"}}}>`

> Reads the deposit terms for future registrations, if configured.

#### `remove_attester`

`remove_attester(admin: Address, attester: Address) -> Result<(), RegistryError>`

> Revokes attester rights. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `attester` | `Address` | — |

#### `remove_service`

`remove_service(provider_addr: Address, code: u32) -> Result<(), RegistryError>`

> Removes a service from a provider's catalog.
>
> Vouchers already funded against this code are unaffected \xe2\x80\x94 they
> carry their own agreed amount and settle normally.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |

#### `remove_verifier`

`remove_verifier(admin: Address, verifier: Address) -> Result<(), RegistryError>`

> Revokes verifier rights. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `verifier` | `Address` | — |

#### `retire`

`retire(owner: Address, reason_code: u32) -> Result<(), RegistryError>`

> Lets a provider withdraw from the registry. Its own owner only.
>
> Clinics close, and a closed clinic that stays listed keeps drawing
> funders' money into escrow it will never claim. `retire` sets the
> terminal `Retired` status: the clinic immediately stops being an
> active provider, so `voucher` refuses to fund it any new vouchers
> and an unclaimed one refunds without waiting for expiry, while a
> voucher claimed before the clinic retired still attests and
> settles as care delivered.
>
> Nothing can move a retired clinic back in, not even the admin: it
> must register again. Retiring an already-retired clinic is refused
> with `InvalidTransition`, so the lifecycle history stays free of
> no-op events. `reason_code` follows the same documented codes as
> `set_provider_status` (see `docs/protocol/trust.md`). Withdrawing while
> pending returns any registration deposit; a failed transfer leaves the
> provider pending so the deposit can be released later.

| Parameter | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `reason_code` | `u32` | — |

#### `schedule_service_price`

`schedule_service_price(provider_addr: Address, code: u32, price: i128, effective_at: u64, confirm_large_change: bool) -> Result<(), RegistryError>`

> Schedules a new price for a listed service, effective at `effective_at`.
>
> The time must be at least `MIN_PRICE_NOTICE_SECS` away, so apps can
> warn funders before it lands. Until then `get_service_price` keeps
> returning the current price; from then on it returns this one.
> Scheduling again replaces the earlier schedule, and scheduling the
> current price is how a clinic calls one off.
>
> A price of `MAX_PRICE_JUMP` times the current price or more is rejected
> with `LargePriceJumpNeedsConfirmation` unless `confirm_large_change`
> is `true`. A 5x increase is almost always a mistyped zero, and every
> funder that day would pay it, so the clinic has to say so explicitly.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |
| `price` | `i128` | — |
| `effective_at` | `u64` | — |
| `confirm_large_change` | `bool` | — |

#### `set_capacity`

`set_capacity(provider_addr: Address, max_outstanding: u32) -> Result<(), RegistryError>`

> Declares how many vouchers this clinic can have outstanding (funded but
> not yet settled or refunded) at once. `0` means unlimited, which is
> also the default for a clinic that never sets it.
>
> `voucher` refuses to fund a new voucher at a clinic already at its
> capacity (`ProviderAtCapacity`), so funders' money is not stuck at a
> clinic that cannot see the patients before the vouchers expire.
> Lowering the capacity below the current count affects only new
> vouchers; outstanding ones settle or refund as normal.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `max_outstanding` | `u32` | — |

#### `set_category_gate`

`set_category_gate(admin: Address, enabled: bool) -> Result<(), RegistryError>`

> Turns category enforcement on or off. Off by default. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `enabled` | `bool` | — |

#### `set_expiry_warning_window`

`set_expiry_warning_window(admin: Address, window: u64) -> Result<(), RegistryError>`

> Sets the window before `verification_expires_at` in which
> `check_verification_expiry` warns. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `window` | `u64` | — |

#### `set_provider_region`

`set_provider_region(provider_addr: Address, region: String) -> Result<(), RegistryError>`

> Declares the subdivision a provider operates in, inside its country.
>
> `region` is the ISO 3166-2 subdivision code *without* the country
> prefix: `"LA"` for Lagos in Nigeria (`NG-LA`), `"NAIROBI"` for the
> Kenyan county of Nairobi. One to six ASCII uppercase letters, digits or
> hyphens, not starting or ending with a hyphen. The country itself stays
> on `Provider.country`, so a region can never contradict it.
>
> Callable by the provider's own address, which is the anchor
> `register_provider` records. The region is optional: a provider that
> never sets one stays matchable by country, and a sponsor that targets
> regions treats it as ineligible rather than guessing (see
> `docs/developers/contracts.md`). Stored under its own key, so
> providers registered before regions existed keep working.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `region` | `String` | — |

#### `set_provider_status`

`set_provider_status(caller: Address, provider_addr: Address, status: ProviderStatus, reason_code: u32) -> Result<(), RegistryError>`

> Moves a provider between lifecycle states. Admin or verifier.
>
> Only the four informative transitions are accepted: `Pending \xe2\x86\x92
> Active`, `Pending \xe2\x86\x92 Suspended`, `Active \xe2\x86\x92 Suspended` and `Suspended
> \xe2\x86\x92 Active`. Re-setting the same status, or moving back to `Pending`,
> is refused with `InvalidTransition` rather than emitting a
> misleading event. Entering `Retired` is the provider's own call,
> through `retire`.
>
> `reason_code` is the documented reason (see
> `docs/protocol/trust.md`), stored and emitted with the status. Code
> `0` means "no status change yet" and is refused with
> `MissingReasonCode`. Only the stored admin, signing, may call this.
>
> Becoming `Active` adds the provider to the per-country index that
> `providers_in` reads; becoming non-`Active` removes it by
> swap-and-pop, keeping reads O(1) amortized.
>
> A pending provider's deposit is returned on activation and forwarded
> to the fee account on rejection (`Pending \xe2\x86\x92 Suspended`); if that
> transfer fails the status change reverts and the deposit stays held.

| Parameter | Type | Description |
| --- | --- | --- |
| `caller` | `Address` | — |
| `provider_addr` | `Address` | — |
| `status` | `ProviderStatus` | — |
| `reason_code` | `u32` | — |

#### `set_region`

`set_region(owner: Address, region: Option<{"value_type":"string"}>) -> Result<(), RegistryError>`

> Sets, or clears with `None`, a provider's coarse region.
>
> Callable by the provider's own owner only. A `Some` region must be
> 1\xe2\x80\x93`MAX_REGION_LEN` characters from the geohash base32 alphabet
> (`InvalidRegion` otherwise); the shape is checked here, the off-chain
> app is responsible for the region being a real geohash prefix of
> wherever the clinic actually is.

| Parameter | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `region` | `Option<{"value_type":"string"}>` | — |

#### `set_registration_deposit`

`set_registration_deposit(admin: Address, token: Address, amount: i128, fee_account: Address) -> Result<(), RegistryError>`

> Sets the token, amount and rejection destination for future registrations.
>
> Existing deposits retain the terms recorded when their provider
> registered. An amount of zero disables deposits without changing the
> behavior of `register_provider`.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `token` | `Address` | — |
| `amount` | `i128` | — |
| `fee_account` | `Address` | — |

#### `set_service_available`

`set_service_available(provider_addr: Address, code: u32, available: bool) -> Result<(), RegistryError>`

> Pauses or resumes a service without delisting it.
>
> While paused, `voucher` refuses to fund the service. Vouchers already
> funded against it are unaffected and settle normally.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |
| `available` | `bool` | — |

#### `set_verification_evidence`

`set_verification_evidence(admin: Address, provider_addr: Address, evidence_hash: BytesN<32>) -> Result<(), RegistryError>`

> Sets the verification evidence hash for a provider. Admin only.
>
> Records an on-chain hash of the verification bundle (licence,
> inspection report) to make provider verification auditable.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `provider_addr` | `Address` | — |
| `evidence_hash` | `BytesN<32>` | — |

#### `set_verification_expiry`

`set_verification_expiry(caller: Address, provider_addr: Address, expires_at: u64) -> Result<(), RegistryError>`

> Sets, or clears with `0`, when a provider's verification lapses.
> Admin or verifier.
>
> Setting a new (non-zero) expiry starts a fresh warning cycle: a
> warning already fired for a previous expiry does not carry over, so
> a renewed provider gets warned again before the new date.

| Parameter | Type | Description |
| --- | --- | --- |
| `caller` | `Address` | — |
| `provider_addr` | `Address` | — |
| `expires_at` | `u64` | — |

#### `set_voucher_contract`

`set_voucher_contract(admin: Address, voucher: Address) -> Result<(), RegistryError>`

> Names the voucher contract that may record attester outcomes. Admin only.
>
> Until this is set nothing is counted: `record_attestation` and
> `record_dispute_upheld` refuse every caller.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `voucher` | `Address` | — |

#### `update_provider`

`update_provider(owner: Address, name: String, country: String) -> Result<(), RegistryError>`

> Updates a clinic's name and/or country. Callable by provider owner only.

| Parameter | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `name` | `String` | — |
| `country` | `String` | — |

#### `update_provider_category`

`update_provider_category(provider_addr: Address, category: ProviderCategory) -> Result<(), RegistryError>`

> Changes a provider's category. Callable by provider owner only.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `category` | `ProviderCategory` | — |

#### `upgrade`

`upgrade(admin: Address, new_wasm_hash: BytesN<32>) -> Result<(), RegistryError>`

> Upgrades the contract's Wasm byte-code in place. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_wasm_hash` | `BytesN<32>` | — |

#### `upsert_service`

`upsert_service(provider_addr: Address, code: u32, label: String, price: i128, metadata_uri: Option<{"value_type":"string"}>) -> Result<(), RegistryError>`

> Creates or updates a service the provider bills for.
>
> Only an `Active` provider may maintain a catalog, so a suspended
> clinic cannot quietly re-price itself back into circulation.
>
> A new service is listed at `price` straight away, and so is a lower
> price for an existing one. Raising an existing price is rejected with
> `PriceIncreaseNeedsNotice`: use `schedule_service_price`, so a funder
> never sees one price and finds another minutes later. A price already
> scheduled is left in place.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider_addr` | `Address` | — |
| `code` | `u32` | — |
| `label` | `String` | — |
| `price` | `i128` | — |
| `metadata_uri` | `Option<{"value_type":"string"}>` | — |

#### `version`

`version() -> String`

> Crate version this contract was built from, e.g. `"0.2.0"`.
>
> Lets integrators and the indexer tell deployments apart without
> comparing wasm hashes.

### Events

#### `admin_changed`

Struct `AdminChanged`; data format `map`.

> Emitted when the nominee accepts and becomes the new admin.

Topics: `admin_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_admin` | data | `Address` | — |

#### `admin_proposed`

Struct `AdminProposed`; data format `map`.

> Emitted when an admin nominates a successor. The nominee must call
> `accept_admin` to complete the handover.

Topics: `admin_proposed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `pending_admin` | data | `Address` | — |

#### `attestation_recorded`

Struct `AttestationRecorded`; data format `map`.

> One more attestation for this attester. `attestations` is the new total.

Topics: `attestation_recorded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `attester` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `attestations` | data | `u32` | — |

#### `attester_added`

Struct `AttesterAdded`; data format `map`.

Topics: `attester_added`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `attester` | topic list | `Address` | — |

#### `attester_removed`

Struct `AttesterRemoved`; data format `map`.

Topics: `attester_removed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `attester` | topic list | `Address` | — |

#### `capacity_changed`

Struct `CapacityChanged`; data format `map`.

> A clinic declared how many vouchers it can have outstanding at once.
> `max_outstanding` is 0 for unlimited.

Topics: `capacity_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `max_outstanding` | data | `u32` | — |

#### `dispute_upheld_recorded`

Struct `DisputeUpheldRecorded`; data format `map`.

> One more dispute upheld against this attester. `disputes_upheld` is the
> new total.

Topics: `dispute_upheld_recorded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `attester` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `disputes_upheld` | data | `u32` | — |

#### `initialized`

Struct `Initialized`; data format `map`.

Topics: `initialized`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | data | `Address` | — |

#### `provider_category_changed`

Struct `ProviderCategoryChanged`; data format `map`.

Topics: `provider_category_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `category` | data | `ProviderCategory` | — |

#### `provider_region_set`

Struct `ProviderRegionSet`; data format `map`.

Topics: `provider_region_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `region` | data | `String` | ISO 3166-2 subdivision code without the country prefix. |

#### `provider_registered`

Struct `ProviderRegistered`; data format `map`.

Topics: `provider_registered`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `name` | data | `String` | — |
| `country` | data | `String` | — |
| `registered_at` | data | `u64` | — |
| `category` | data | `ProviderCategory` | — |

#### `provider_status_changed`

Struct `ProviderStatusChanged`; data format `map`.

Topics: `provider_status_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `status` | data | `ProviderStatus` | — |
| `reason_code` | data | `u32` | Why the status changed, as documented in `docs/protocol/trust.md`. |

#### `provider_tags_updated`

Struct `ProviderTagsUpdated`; data format `map`.

Topics: `provider_tags_updated`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `tags` | data | `Vec<String>` | — |

#### `provider_updated`

Struct `ProviderUpdated`; data format `map`.

Topics: `provider_updated`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `owner` | topic list | `Address` | — |
| `name` | data | `String` | — |
| `country` | data | `String` | — |

#### `region_changed`

Struct `RegionChanged`; data format `map`.

> Emitted by `set_region`. `region` is empty when the provider cleared it.

Topics: `region_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `region` | data | `String` | — |

#### `service_availability_changed`

Struct `ServiceAvailabilityChanged`; data format `map`.

Topics: `service_availability_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `code` | topic list | `u32` | — |
| `available` | data | `bool` | — |

#### `service_price_scheduled`

Struct `ServicePriceScheduled`; data format `map`.

Topics: `service_price_scheduled`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `code` | topic list | `u32` | — |
| `price` | data | `i128` | — |
| `effective_at` | data | `u64` | — |

#### `service_removed`

Struct `ServiceRemoved`; data format `map`.

Topics: `service_removed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `code` | data | `u32` | — |

#### `service_upserted`

Struct `ServiceUpserted`; data format `map`.

Topics: `service_upserted`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `code` | topic list | `u32` | — |
| `label` | data | `String` | — |
| `price` | data | `i128` | — |
| `metadata_uri` | data | `Option<{"value_type":"string"}>` | The service's off-chain metadata URI, or `None` when it has none. |

#### `upgraded`

Struct `Upgraded`; data format `map`.

> Emitted when a contract's WASM executable is upgraded in place.

Topics: `upgraded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_wasm_hash` | data | `BytesN<32>` | — |

#### `verification_evidence_set`

Struct `VerificationEvidenceSet`; data format `map`.

Topics: `verification_evidence_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `evidence_hash` | data | `BytesN<32>` | — |

#### `verification_expiring_soon`

Struct `VerificationExpiringSoon`; data format `map`.

> Fired by `check_verification_expiry` once per `expires_at` cycle, inside
> the configured warning window before a provider's verification lapses.

Topics: `verification_expiring_soon`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `expires_at` | data | `u64` | — |
| `now` | data | `u64` | — |

#### `verification_expiry_set`

Struct `VerificationExpirySet`; data format `map`.

Topics: `verification_expiry_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `expires_at` | data | `u64` | Zero means the expiry was cleared. |

#### `verifier_added`

Struct `VerifierAdded`; data format `map`.

Topics: `verifier_added`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `verifier` | topic list | `Address` | — |

#### `verifier_removed`

Struct `VerifierRemoved`; data format `map`.

Topics: `verifier_removed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `verifier` | topic list | `Address` | — |

#### `voucher_contract_set`

Struct `VoucherContractSet`; data format `map`.

> The admin named the voucher contract that may record attester outcomes.

Topics: `voucher_contract_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `voucher` | data | `Address` | — |

### Errors

#### `RegistryError`

| Code | Error | Description |
| --- | --- | --- |
| 1 | `AlreadyInitialized` | — |
| 2 | `NotInitialized` | — |
| 3 | `NotAuthorized` | — |
| 4 | `ProviderNotFound` | — |
| 5 | `ProviderExists` | — |
| 6 | `ProviderNotActive` | — |
| 7 | `ServiceNotFound` | — |
| 8 | `InvalidPrice` | — |
| 9 | `InvalidCountry` | — |
| 10 | `EmptyName` | — |
| 11 | `NoPendingAdmin` | — |
| 12 | `PriceNoticeTooShort` | A scheduled price must give funders at least `MIN_PRICE_NOTICE_SECS`. |
| 13 | `PriceIncreaseNeedsNotice` | `upsert_service` may lower a listed price at once, but a rise has to go through `schedule_service_price`. |
| 14 | `InvalidTransition` | The requested provider status change is not one of the allowed transitions, or would leave `Retired`. |
| 15 | `LargePriceJumpNeedsConfirmation` | A scheduled price of `MAX_PRICE_JUMP` times the current price or more needs the explicit `confirm_large_change` flag. Large jumps are almost always a typo, and a typo here overcharges every funder that day. |
| 16 | `MissingReasonCode` | `set_provider_status` was called with `reason_code` 0. Code 0 means "no status change yet" and is only ever written by registration, so a real change \xe2\x80\x94 above all reinstating a suspended clinic \xe2\x80\x94 must say why. |
| 17 | `InvalidDepositAmount` | — |
| 18 | `TokenTransferFailed` | — |
| 19 | `TokenAmountMismatch` | — |
| 20 | `ValueTooLong` | A provider name or service label exceeds its maximum length. |
| 21 | `InvalidRegion` | A region code is not an ISO 3166-2 subdivision code: one to six ASCII uppercase letters, digits or a hyphen, and not starting or ending with a hyphen. |
| 90 | `UnknownCategory` | — |
| 91 | `CategoryDeprecated` | — |
| 92 | `CategoryExists` | — |
| 93 | `InvalidExpiryWarningWindow` | A verification expiry warning window must be positive. |
| 94 | `TooManyTags` | A provider attempted to set more than `MAX_TAGS_PER_PROVIDER` tags. |
| 95 | `InvalidTag` | A tag was empty, longer than `MAX_TAG_LEN`, or contained invalid characters. |
| 96 | `DuplicateTag` | Two tags in the same list normalized to the same value. |
| 97 | `TagCapacityReached` | The per-tag provider search index reached `MAX_PROVIDERS_PER_TAG`. |

### Types

#### `AttesterStats`

Struct.

> An attester's track record, counted from voucher outcomes.

| Field | Type | Description |
| --- | --- | --- |
| `attestations` | `u32` | Attestations made. |
| `disputes_upheld` | `u32` | Disputes the admin resolved fully in the funder's favour on a voucher this attester had attested. |

#### `Category`

Struct.

> An entry in the shared catalogue of service categories.

| Field | Type | Description |
| --- | --- | --- |
| `active` | `bool` | — |
| `code` | `u32` | — |
| `label` | `String` | — |

#### `ContractContext`

Struct.

> Authorization context of a single contract call.
>
> This struct corresponds to a `require_auth_for_args` call for an address
> from `contract` function with `fn_name` name and `args` arguments.

| Field | Type | Description |
| --- | --- | --- |
| `args` | `Vec<Val>` | — |
| `contract` | `Address` | — |
| `fn_name` | `Symbol` | — |

#### `ContractExecutableRef`

Struct.

> Executable referenced via a persistent storage entry owned by a contract,
> either this contract or another contract.
>
> The persistent storage entry owned by the `owner` has the `tag` as its key.

| Field | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `tag` | `String` | — |

#### `CreateContractHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.

| Field | Type | Description |
| --- | --- | --- |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `CreateContractWithConstructorHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.
> This is the same as `CreateContractHostFnContext`, but also has
> contract constructor arguments.

| Field | Type | Description |
| --- | --- | --- |
| `constructor_args` | `Vec<Val>` | — |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `Provider`

Struct.

> A registered care provider (clinic, pharmacy, diagnostic lab).
>
> Deliberately contains no patient-identifying data. `owner` is the
> address that receives settlement for this provider's vouchers.

| Field | Type | Description |
| --- | --- | --- |
| `category` | `ProviderCategory` | — |
| `country` | `String` | ISO 3166-1 alpha-2 country code, e.g. "NG", "KE". Two ASCII uppercase letters only. |
| `name` | `String` | — |
| `owner` | `Address` | — |
| `reason_code` | `u32` | Reason code of the most recent status change, as documented in `docs/protocol/trust.md`. Codes are added, never renumbered. 0 on registration, before any status change has recorded a reason. |
| `region` | `Option<{"value_type":"string"}>` | Coarse location, as a geohash prefix (e.g. "ss0y" for a corner of Lagos) rather than exact coordinates: precise enough to find nearby care, not precise enough to re-identify a patient's home. Optional \xe2\x80\x94 a provider that never sets one is matched by country alone. Set with `set_region`, never by `register_provider`, so a client that does not yet collect it is unaffected. |
| `registered_at` | `u64` | — |
| `status` | `ProviderStatus` | — |
| `verification_evidence` | `Option<{"value_type":{"bytes_n":{"n":32}}}>` | Hash of the verification evidence bundle (e.g. licence, inspection report). |
| `verification_expires_at` | `u64` | When this provider's verification lapses, set by `set_verification_expiry`. Zero means no expiry is tracked. |
| `verification_warned_for` | `u64` | The `verification_expires_at` value a warning has already been fired for, so `check_verification_expiry` warns at most once per cycle. Zero means no warning has fired for the current expiry. |

#### `RegistrationDepositConfig`

Struct.

> Token and destination used for refundable provider registration deposits.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | — |
| `fee_account` | `Address` | — |
| `token` | `Address` | — |

#### `ServiceItem`

Struct.

> A single billable service offered by a provider.
>
> `code` is a coarse service *category* (e.g. outpatient consult, malaria
> RDT), never a diagnosis. Keeping this coarse is what keeps protected
> health information off the ledger.

| Field | Type | Description |
| --- | --- | --- |
| `active` | `bool` | — |
| `available` | `bool` | Whether the clinic can deliver this service right now. A clinic that runs out of a test kit pauses the service instead of delisting it, so it keeps its catalogue entry. Defaults to `true` on first listing. |
| `code` | `u32` | — |
| `effective_at` | `u64` | When `pending_price` takes effect. 0 if nothing is scheduled. |
| `label` | `String` | — |
| `metadata_uri` | `Option<{"value_type":"string"}>` | Optional off-chain metadata URI describing this service, bounded to `MAX_METADATA_URI_LEN` bytes. `None` for services without one. |
| `pending_price` | `i128` | Price scheduled by `schedule_service_price`, or 0 if none. Replaces `price` once the ledger reaches `effective_at`. |
| `price` | `i128` | Price in the smallest unit of the settlement token. |

#### `SubContractInvocation`

Struct.

> Value of contract node in InvokerContractAuthEntry tree.

| Field | Type | Description |
| --- | --- | --- |
| `context` | `ContractContext` | — |
| `sub_invocations` | `Vec<InvokerContractAuthEntry>` | — |

#### `ProviderCategory`

Enum.

> Category of a care provider in the registry.

| Case | Value | Description |
| --- | --- | --- |
| `Clinic` | 0 | — |
| `Pharmacy` | 1 | — |
| `Laboratory` | 2 | — |
| `Maternity` | 3 | — |
| `Other` | 4 | — |

#### `ProviderStatus`

Enum.

> Lifecycle state of a care provider in the registry.
>
> A provider is `Pending` on self-registration and only becomes `Active`
> after an off-chain verification step performed by an attester or the
> admin. Vouchers can only be created against `Active` providers.
>
> The lifecycle is a one-way street: `set_provider_status` only accepts
> the transitions `Pending \xe2\x86\x92 Active`, `Pending \xe2\x86\x92 Suspended`,
> `Active \xe2\x86\x92 Suspended` and `Suspended \xe2\x86\x92 Active` (anything else fails with
> `InvalidTransition`). A provider that leaves for good calls `retire`,
> which sets `Retired` \xe2\x80\x94 a terminal state nothing can move it out of.
> New statuses are added, never renumbered.

| Case | Value | Description |
| --- | --- | --- |
| `Pending` | 0 | — |
| `Active` | 1 | — |
| `Suspended` | 2 | — |
| `Retired` | 3 | Withdrawn from the registry by its own owner via `retire`. Not active, cannot receive vouchers, and no status change \xe2\x80\x94 by the admin or anyone else \xe2\x80\x94 can leave it: re-registering is the way back. |

#### `CategoryKey`

Union.

> Instance-storage keys for the shared service-category catalogue.
>
> Kept in a dedicated enum (not `DataKey`) so the category feature's keys are
> grouped and the catalogue can be gated on and off without touching the
> per-provider registry keys. Stored in the contract instance because the
> catalogue is small, admin-managed config read on nearly every service call.

| Case | Payload | Description |
| --- | --- | --- |
| `Gate` | `()` | Whether category enforcement is switched on. Absent means off. |
| `Item` | `(u32)` | Catalogue entry for a service category `code`. |

#### `Context`

Union.

> Context of a single authorized call performed by an address.
>
> Custom account contracts that implement `__check_auth` special function
> receive a list of `Context` values corresponding to all the calls that
> need to be authorized.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(ContractContext)` | Contract invocation. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Contract that has a constructor with no arguments is created. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Contract that has a constructor with 1 or more arguments is created. |

#### `ContractExecutable`

Union.

> Contract executable used for creating a new contract and used in
> `CreateContractHostFnContext`.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | Executable specified by the contract instance as a specific Wasm contract code entry identified by its Wasm sha256 hash. |
| `ExternalRef` | `(ContractExecutableRef)` | Executable reference via a persistent storage entry owned by this contract or another contract. |

#### `DataKey`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Admin` | `()` | — |
| `Provider` | `(Address)` | — |
| `Service` | `(Address, u32)` | — |
| `Attester` | `(Address)` | — |
| `AttesterCount` | `()` | Total number of active attesters in the index. |
| `AttesterAt` | `(u32)` | Attester address at index in addition order (swap-and-pop on removal). |
| `ProviderCount` | `()` | Total number of registered providers. |
| `ProviderAt` | `(u32)` | Provider address at a registration index, in registration order. |
| `PendingAdmin` | `()` | Address nominated by `propose_admin`, awaiting `accept_admin`. |
| `Capacity` | `(Address)` | Most vouchers a clinic accepts outstanding at once; absent means unlimited. |
| `CountryCount` | `(String)` | Number of active providers in a country, for pagination. |
| `CountryAt` | `(String, u32)` | Address of the active provider at `index` in a country's list, in insertion order. Uses swap-and-pop on removal so reads stay O(1). |
| `StatusCount` | `(ProviderStatus)` | Number of providers in a given status. |
| `RegistrationDepositConfig` | `()` | Admin-configured registration deposit terms. |
| `RegistrationDeposit` | `(Address)` | Deposit held for a pending provider, with the original terms. |
| `Verifier` | `(Address)` | Whether an address holds verifier rights. |
| `StorageVersion` | `()` | Contract code / schema version for migrations. |
| `ExpiryWarningWindow` | `()` | Admin-configured window before `verification_expires_at` in which `check_verification_expiry` warns. Absent means `DEFAULT_EXPIRY_WARNING_WINDOW_SECS`. |
| `VoucherContract` | `()` | The voucher contract allowed to record attester outcomes. |
| `AttesterStats` | `(Address)` | An attester's `AttesterStats`. |
| `ProviderRegion` | `(Address)` | A provider's ISO 3166-2 subdivision code, e.g. `"LA"` for Lagos. Absent means the provider has not declared one. |

#### `Executable`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | — |
| `StellarAsset` | `()` | — |
| `Account` | `()` | — |

#### `InvokerContractAuthEntry`

Union.

> A node in the tree of authorizations performed on behalf of the current
> contract as invoker of the contracts deeper in the call stack.
>
> This is used as an argument of `authorize_as_current_contract` host function.
>
> This tree corresponds `require_auth[_for_args]` calls on behalf of the
> current contract.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(SubContractInvocation)` | Invoke a contract. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Create a contract passing 0 arguments to constructor. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Create a contract passing 0 or more arguments to constructor. |

---

## voucher

59 functions, 1 error enum, 30 events, 22 custom types.

### Functions

#### `accept_admin`

`accept_admin(new_admin: Address) -> Result<(), VoucherError>`

> The nominated address accepts and becomes admin.

| Parameter | Type | Description |
| --- | --- | --- |
| `new_admin` | `Address` | — |

#### `accept_upgrade_authority`

`accept_upgrade_authority(new_upgrade_authority: Address) -> Result<(), VoucherError>`

> The nominated address accepts and becomes the upgrade authority.

| Parameter | Type | Description |
| --- | --- | --- |
| `new_upgrade_authority` | `Address` | — |

#### `activate_max_amount`

`activate_max_amount() -> Result<(), VoucherError>`

> Activates the scheduled maximum amount once its notice period ends.
>
> Permissionless so the change does not depend on the admin being online
> at the activation time.

#### `add_co_funder`

`add_co_funder(co_funder: Address, voucher_id: u64, contribution: i128) -> Result<(), VoucherError>`

> Lets a second funder top up an unclaimed voucher, recording the
> contribution as a distinct share. Only one co-funder is supported per
> voucher; a second call fails with `CoFunderAlreadySet`.
>
> Raises the voucher's `amount` by `contribution`, subject to the same
> per-voucher ceiling (`AmountAboveMaxPrice`, `AmountExceedsMax`) and
> per-clinic escrow cap (`EscrowCapReached`) a single funder would hit
> funding that much outright, since the clinic is paid the combined
> total at settlement either way.
>
> On refund the co-funder gets `contribution` back and the original
> funder the rest; on settlement the clinic is paid against the full,
> combined amount as always.

| Parameter | Type | Description |
| --- | --- | --- |
| `co_funder` | `Address` | — |
| `voucher_id` | `u64` | — |
| `contribution` | `i128` | — |

#### `attest`

`attest(attester: Address, voucher_id: u64) -> Result<(), VoucherError>`

> Attests that the service was delivered, opening the dispute window.
>
> Only a registry attester may call this \xe2\x80\x94 deliberately *not* the
> provider being paid. Separating the party who gets paid from the
> party who confirms delivery is the main check in this protocol.
>
> Each attester may attest at most the attestation cap per UTC day
> (`AttestationCapReached` beyond it); the counter resets at midnight.

| Parameter | Type | Description |
| --- | --- | --- |
| `attester` | `Address` | — |
| `voucher_id` | `u64` | — |

#### `attest_with_outcome`

`attest_with_outcome(attester: Address, voucher_id: u64, outcome_code: u32) -> Result<(), VoucherError>`

> Attests like `attest`, additionally recording a bounded clinical
> outcome code (`OUTCOME_TREATED`, `OUTCOME_REFERRED` or
> `OUTCOME_NO_SHOW`) for off-chain reporting. The code is validated
> against that allowed set and carried on both the voucher and the
> `VoucherAttested` event.

| Parameter | Type | Description |
| --- | --- | --- |
| `attester` | `Address` | — |
| `voucher_id` | `u64` | — |
| `outcome_code` | `u32` | — |

#### `attestations_left`

`attestations_left(attester: Address) -> u32`

> Attestations `attester` may still make today (UTC).

| Parameter | Type | Description |
| --- | --- | --- |
| `attester` | `Address` | — |

#### `check_voucher_expiry`

`check_voucher_expiry(voucher_id: u64) -> Result<bool, VoucherError>`

> Permissionless: fires `VoucherExpiringSoon` for the smallest configured
> interval that is due and has not yet been warned for this voucher.
>
> Returns whether a warning fired on this call. Only a `Funded` or
> `Claimed` voucher that has not yet expired is considered, so a settled,
> refunded, attested or disputed voucher is never warned. Callers can
> poll this like `settle` and `refund`; calling it early, late or again
> after a warning has fired does nothing harmful.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `claim`

`claim(provider: Address, voucher_id: u64) -> Result<(), VoucherError>`

> Provider marks the patient as presented and the service as begun.
>
> A provider suspended after the voucher was funded cannot claim it;
> the voucher can be refunded at once instead of waiting for expiry. A
> voucher funded with a presence commitment is refused
> (`PresenceProofRequired`): it is claimed with `claim_with_proof`.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |
| `voucher_id` | `u64` | — |

#### `claim_with_proof`

`claim_with_proof(provider: Address, voucher_id: u64, secret: Bytes) -> Result<(), VoucherError>`

> Claims a voucher funded with a presence commitment by revealing the
> secret behind it. `sha256(secret)` must equal the commitment
> (`InvalidPresenceProof` otherwise); a voucher without one is
> `NoPresenceCommitment`.
>
> The secret becomes public on chain with this call. That is harmless:
> it was only ever good for this one voucher, which this claim uses up.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |
| `voucher_id` | `u64` | — |
| `secret` | `Bytes` | — |

#### `create_voucher`

`create_voucher(funder: Address, beneficiary_ref: BytesN<32>, provider: Address, service_code: u32, amount: i128, expires_at: u64) -> Result<u64, VoucherError>`

> Escrows `amount` against one service at one active provider.
>
> The funder need not be the patient. A relative sending from abroad
> funds a voucher exactly the same way, which is the point: this is a
> remittance that can only be spent on the care it was sent for.
>
> The registry price is read when this call executes. A client that
> showed a price before signing should use `create_voucher_at_price`
> instead, so a price change in between cannot silently apply.

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `amount` | `i128` | — |
| `expires_at` | `u64` | — |

#### `create_voucher_at_price`

`create_voucher_at_price(funder: Address, beneficiary_ref: BytesN<32>, provider: Address, service_code: u32, amount: i128, expires_at: u64, expected_price: i128) -> Result<u64, VoucherError>`

> Escrows `amount` only if the registry still lists `expected_price`.
>
> Use this when a price was shown to the funder before they signed: if
> the clinic changed the price between the quote and this call, the call
> fails with `PriceChanged` and nothing is escrowed. `create_voucher`
> keeps reading the current price for callers that do not care.

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `amount` | `i128` | — |
| `expires_at` | `u64` | — |
| `expected_price` | `i128` | — |

#### `create_voucher_with_options`

`create_voucher_with_options(funder: Address, beneficiary_ref: BytesN<32>, provider: Address, service_code: u32, amount: i128, expires_at: u64, options: VoucherOptions) -> Result<u64, VoucherError>`

> `create_voucher` with optional terms chosen by the funder:
>
> - `presence_commitment`: SHA-256 of a secret the funder gives the
> patient. The clinic must then claim with `claim_with_proof`,
> revealing the secret, so a claim shows the clinic had the patient
> rather than only saying so.
> - `dispute_window`: a dispute window for this voucher, within the
> bounds (`InvalidDisputeWindow` otherwise). A funder of expensive care
> can take longer to object; a small voucher can settle sooner.
>
> A voucher whose amount is above `get_presence_threshold()` must set
> `presence_commitment` (`PresenceCommitmentRequired` otherwise). With
> the threshold at 0, the protocol imposes no requirement.
>
> With both options unset and no threshold, this is exactly
> `create_voucher`.

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `amount` | `i128` | — |
| `expires_at` | `u64` | — |
| `options` | `VoucherOptions` | — |

#### `decline`

`decline(provider: Address, voucher_id: u64, reason_code: u32) -> Result<(), VoucherError>`

> Declines a funded voucher the clinic cannot provide and returns the
> full amount to the funder.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |
| `voucher_id` | `u64` | — |
| `reason_code` | `u32` | — |

#### `dispute`

`dispute(funder: Address, voucher_id: u64, reason_code: u32) -> Result<(), VoucherError>`

> Funder contests the claim before the dispute window closes.
>
> When a dispute bond is configured, this also moves the bond \xe2\x80\x94
> `get_dispute_bond_bps()` of the voucher amount, rounded down \xe2\x80\x94 from the
> funder into escrow. It comes back if the dispute is upheld or never
> resolved, and goes to the clinic if it is rejected; see
> `release_bond`. With no bond configured, disputing is free.

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `voucher_id` | `u64` | — |
| `reason_code` | `u32` | — |

#### `escrow_summary`

`escrow_summary() -> Result<(i128, i128), VoucherError>`

> Read-only solvency check: `(open_escrow, token_balance)`.
>
> `open_escrow` is the running total of amounts belonging to vouchers
> that have been funded and not yet settled or refunded, plus the bonds
> of open disputes. `token_balance`
> is the contract's actual balance of the settlement token. The two are
> equal when the accounting is correct; anything else is a bug or tokens
> sent to the contract outside a voucher.
>
> No authorisation: anyone may run the check.

#### `get_attestation_cap`

`get_attestation_cap() -> u32`

> Most attestations one attester may make per UTC day.

#### `get_config`

`get_config() -> Result<Config, VoucherError>`

#### `get_dispute_bond`

`get_dispute_bond(voucher_id: u64) -> i128`

> Bond currently held for a voucher's open dispute; `0` when none is.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `get_dispute_bond_bps`

`get_dispute_bond_bps() -> u32`

> Bond a funder posts to dispute, in basis points of the voucher amount;
> `0` means disputing is free.

#### `get_dispute_window_bounds`

`get_dispute_window_bounds() -> (u64, u64)`

> `(min, max)` seconds a funder's per-voucher dispute window may take.

#### `get_escrow_cap_warn_bps`

`get_escrow_cap_warn_bps() -> u32`

> Fraction of the escrow cap, in basis points, at which a clinic
> crossing it fires `EscrowCapWarning`; `0` means the warning is off.

#### `get_expiry_warning_intervals`

`get_expiry_warning_intervals() -> Vec<u64>`

> Intervals before expiry at which `check_voucher_expiry` warns.
> Empty means warnings are disabled.

#### `get_exposure`

`get_exposure(provider: Address) -> Exposure`

> The clinic's open vouchers: how many, and how much they escrow.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |

#### `get_fee_bounds`

`get_fee_bounds() -> (u32, u32)`

> The band the protocol fee must lie in: `(0, MAX_FEE_BPS)` until
> narrowed with `set_fee_bounds`.

#### `get_max_escrow_per_provider`

`get_max_escrow_per_provider() -> i128`

> Most value one clinic may hold in escrow at once; `0` is unlimited.

#### `get_pending_admin`

`get_pending_admin() -> Option<{"value_type":"address"}>`

#### `get_pending_max_amount`

`get_pending_max_amount() -> Option<{"value_type":{"tuple":{"value_types":["i128","u64"]}}}>`

> Scheduled maximum amount and effective time, if a change is pending.

#### `get_pending_upgrade_authority`

`get_pending_upgrade_authority() -> Option<{"value_type":"address"}>`

> The nominee awaiting `accept_upgrade_authority`, if any.

#### `get_presence_threshold`

`get_presence_threshold() -> i128`

> Value above which a voucher must carry a presence commitment; `0`
> means the protocol imposes no requirement.

#### `get_rounding_policy`

`get_rounding_policy() -> RoundingPolicy`

> The active fee-rounding policy. `Down` when the admin never set one.

#### `get_storage_version`

`get_storage_version() -> u32`

> Storage layout version, or 0 if not yet set.

#### `get_upgrade_authority`

`get_upgrade_authority() -> Option<{"value_type":"address"}>`

> The address currently allowed to call `upgrade`, or `None` before
> `initialize` has run.

#### `get_voucher`

`get_voucher(voucher_id: u64) -> Result<Voucher, VoucherError>`

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `get_voucher_options`

`get_voucher_options(voucher_id: u64) -> Result<VoucherOptions, VoucherError>`

> The options a voucher was funded with; all off for a plain voucher.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `initialize`

`initialize(admin: Address, registry: Address, receipt_book: Address, token: Address, max_amount: i128, dispute_window: u64, fee_bps: u32, attester_share_bps: u32, fee_account: Address) -> Result<(), VoucherError>`

> Fixes protocol configuration. Callable exactly once.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `registry` | `Address` | — |
| `receipt_book` | `Address` | — |
| `token` | `Address` | — |
| `max_amount` | `i128` | — |
| `dispute_window` | `u64` | — |
| `fee_bps` | `u32` | — |
| `attester_share_bps` | `u32` | — |
| `fee_account` | `Address` | — |

#### `migrate`

`migrate(admin: Address) -> Result<(), VoucherError>`

> Migrates the contract storage layout after an upgrade. Admin only.
>
> Rewrites every legacy positional voucher entry as the current layout,
> preserving every field and `updated_ledger`, then bumps the storage
> version. Idempotent: current and unexpected entries are left alone.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |

#### `next_action`

`next_action(voucher_id: u64) -> Result<(NextAction, u64), VoucherError>`

> The next step this protocol expects for a voucher, and the ledger
> time by which it must happen \xe2\x80\x94 so a client can show what to do next
> without inferring it from `status` and the timestamp fields itself.
>
> Matches the lifecycle in `VoucherStatus`'s docs exactly:
> - `Funded` \xe2\x86\x92 `Claim` by `expires_at`.
> - `Claimed` \xe2\x86\x92 `Attest` by `expires_at + CLAIM_GRACE_SECS` (the
> provider's own `release_claim` is also valid here, with no deadline).
> - `Attested` \xe2\x86\x92 `Settle` by `dispute_deadline` (the funder's `dispute`
> is also valid here, before that deadline).
> - `Disputed` \xe2\x86\x92 `ResolveDispute` by `disputed_at + DISPUTE_RESOLUTION_SECS`.
> - `Settled` or `Refunded` \xe2\x86\x92 `None`, deadline `0`: terminal, nothing
> more happens.
>
> Once a deadline passes, `refund` becomes the alternative action for
> every non-terminal status above; this view reports the forward-moving
> action due first, not that fallback.
>
> A view: it never bumps the voucher's TTL, like `statuses`.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `next_voucher_id`

`next_voucher_id() -> u64`

#### `propose_admin`

`propose_admin(admin: Address, new_admin: Address) -> Result<(), VoucherError>`

> Nominates a new admin. Takes effect only once they accept.
>
> Two steps so a typo in the new address cannot permanently strand
> dispute resolution. Proposing again replaces the earlier nominee.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_admin` | `Address` | — |

#### `propose_upgrade_authority`

`propose_upgrade_authority(upgrade_authority: Address, new_upgrade_authority: Address) -> Result<(), VoucherError>`

> Nominates a new upgrade authority, distinct from the operational
> `admin`. Takes effect only once they accept. See issue #406: the
> admin that runs day-to-day operations should not also hold upgrade
> power, so `upgrade` checks this authority, never `Config.admin`.

| Parameter | Type | Description |
| --- | --- | --- |
| `upgrade_authority` | `Address` | — |
| `new_upgrade_authority` | `Address` | — |

#### `quote`

`quote(amount: i128) -> Result<(i128, i128), VoucherError>`

> Fee and net payout for an amount, without mutating anything.
> Lets a client show the provider exactly what will land.

| Parameter | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | — |

#### `reassign`

`reassign(funder: Address, voucher_id: u64, new_ref: BytesN<32>) -> Result<(), VoucherError>`

> Corrects the beneficiary reference on a voucher that is still `Funded`.
>
> A funder who entered the wrong patient reference can fix it without
> waiting for expiry or cancelling and re-funding. Only the reference
> changes: provider, service, amount, expiry and escrow stay as they
> are. The reference is opaque, so the event carries the old and new
> values and nothing about the patient. Once the clinic has claimed the
> voucher the reference is what the care is recorded against, so the
> change is closed.
>
> Errors:
>
> - `NotAuthorized` \xe2\x80\x94 the caller is not the voucher's funder.
> - `InvalidStatus` \xe2\x80\x94 the voucher is no longer `Funded`.

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `voucher_id` | `u64` | — |
| `new_ref` | `BytesN<32>` | — |

#### `redirect`

`redirect(funder: Address, voucher_id: u64, new_provider: Address) -> Result<(), VoucherError>`

> Redirects a funded voucher to another active clinic offering the same
> service for no more than the escrowed amount.

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `voucher_id` | `u64` | — |
| `new_provider` | `Address` | — |

#### `reduce_amount`

`reduce_amount(funder: Address, voucher_id: u64, new_amount: i128) -> Result<(), VoucherError>`

> Gives back an overpayment without giving up the voucher.
>
> A funder who paid more than the listed price can bring the
> escrowed amount down to the service price and keep the voucher.
> The difference goes straight back to the funder, and no fee is
> taken on money that never became care.
>
> The floor is the price the registry lists **at call time**, so a
> clinic that has raised its price cannot have a funded voucher
> reduced below that price, and a clinic that has lowered it frees
> the funder to reduce further. Only a `Funded` voucher can be
> reduced: once the clinic has claimed it, the escrowed amount is
> what the clinic is expecting to be paid.
>
> Errors:
>
> - `NotAuthorized` \xe2\x80\x94 the caller is not the voucher's funder.
> - `InvalidStatus` \xe2\x80\x94 the voucher is no longer `Funded`.
> - `InvalidAmount` \xe2\x80\x94 `new_amount` is not positive.
> - `AmountNotReduced` \xe2\x80\x94 `new_amount` is not below the escrowed amount.
> - `ServiceNotOffered` \xe2\x80\x94 the service is no longer listed, so there is
> no price to reduce towards.
> - `AmountBelowPrice` \xe2\x80\x94 `new_

| Parameter | Type | Description |
| --- | --- | --- |
| `funder` | `Address` | — |
| `voucher_id` | `u64` | — |
| `new_amount` | `i128` | — |

#### `refund`

`refund(voucher_id: u64) -> Result<(), VoucherError>`

> Returns escrow to the funder when care can no longer happen.
>
> - A `Funded` voucher is refundable once it expires unclaimed, or
> immediately if its provider is no longer active in the registry.
> A clinic suspended after the voucher was funded cannot serve it,
> so the funder should not have to wait for expiry.
> - A `Claimed` voucher that was never attested is refundable once
> `CLAIM_GRACE_SECS` have passed after expiry, so a claim alone can
> never lock the funder's money forever. Suspension does not shorten
> this path: care may already have been given before the clinic was
> suspended, and an attester may still confirm it.
> - A `Disputed` voucher is refundable to the funder once
> `DISPUTE_RESOLUTION_SECS` have passed after the dispute, if the
> admin has not resolved it.
>
> Permissionless for the same reason as `settle`.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `refundable_at`

`refundable_at(voucher_id: u64) -> Result<u64, VoucherError>`

> Earliest ledger time at which `refund` will succeed, or
> `InvalidStatus` if this voucher can no longer be refunded.
>
> A funded voucher whose provider is no longer active returns the
> current ledger time: it is refundable now, before expiry.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `release_claim`

`release_claim(provider: Address, voucher_id: u64) -> Result<(), VoucherError>`

> Lets the provider give up a claim on a voucher whose patient never
> attended, returning it to `Funded` so the funder can reclaim or refund.
>
> Only the voucher's own provider may release it (`NotAuthorized`), and
> only while it is `Claimed` (`InvalidStatus`): once an attester has
> confirmed delivery there is a real payout to make, and a never-claimed
> or already-settled voucher has nothing to release. No money moves \xe2\x80\x94 the
> amount stays in escrow against the funder's voucher.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |
| `voucher_id` | `u64` | — |

#### `resolve_dispute`

`resolve_dispute(admin: Address, voucher_id: u64, refund_funder: bool) -> Result<(), VoucherError>`

> Admin resolves a dispute. `refund_funder` picks the winner.
>
> This is the protocol's honest weak point and it is not hidden:
> resolution is a trusted human decision. It is scoped as narrowly as
> possible \xe2\x80\x94 the admin can only route already-escrowed funds to one of
> the two parties, and can never divert them elsewhere.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `voucher_id` | `u64` | — |
| `refund_funder` | `bool` | — |

#### `resolve_split`

`resolve_split(admin: Address, voucher_id: u64, to_provider: i128) -> Result<(), VoucherError>`

> Admin resolves a dispute by splitting the escrow between the parties.
>
> `to_provider` is the gross part of the voucher awarded to the clinic,
> from `0` to the voucher amount. The clinic receives `to_provider` minus
> the protocol fee on that part, the fee account receives the fee, and the
> funder receives the rest. The three amounts add up to the voucher amount
> exactly, whatever `to_provider` is.
>
> A split of `0` is a full refund and a split of the whole amount is a
> full payout; in between, the voucher ends `Settled` because some care
> was paid for. A care receipt is minted only when the clinic receives
> something, so no receipt exists for a split that refunds everything.
>
> Like `resolve_dispute`, this is a trusted admin decision, but it can
> still route escrow only to the clinic, the fee account and the funder.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `voucher_id` | `u64` | — |
| `to_provider` | `i128` | — |

#### `resolve_stale_disputes`

`resolve_stale_disputes(admin: Address, voucher_ids: Vec<u64>) -> Result<u32, VoucherError>`

> Resolves a batch of stale disputes under the default rule: the whole
> voucher goes back to the funder, as the permissionless `refund` does
> once a dispute has waited `DISPUTE_RESOLUTION_SECS` (30 days).
>
> `voucher_ids` must hold between 1 and `MAX_BATCH_RESOLVE` ids
> (`EmptyBatch`, `BatchTooLarge`), so a keeper clearing a backlog pays
> for a bounded transaction. Every listed voucher must exist, be
> `Disputed`, and be at or past its resolution deadline: `disputed_at +
> DISPUTE_RESOLUTION_SECS` (`VoucherNotFound`, `InvalidStatus`,
> `NotYetExpired`).
>
> All or nothing: if any id fails, the whole call reverts and no voucher
> is resolved. Each resolution emits its own `DisputeResolved` and
> `VoucherRefunded` event, exactly as `resolve_dispute(..., true)` does.
> Returns how many vouchers were resolved.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `voucher_ids` | `Vec<u64>` | — |

#### `respond_to_dispute`

`respond_to_dispute(provider: Address, voucher_id: u64, response_code: u32) -> Result<(), VoucherError>`

> Clinic records its response to a funder's dispute. A nonzero response
> code may be submitted once while the voucher is disputed.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |
| `voucher_id` | `u64` | — |
| `response_code` | `u32` | — |

#### `schedule_max_amount`

`schedule_max_amount(admin: Address, max_amount: i128, effective_at: u64) -> Result<(), VoucherError>`

> Schedules a new maximum voucher amount at least 24 hours in advance.
>
> Replacing a pending change restarts the notice period. The active cap
> remains in force until `activate_max_amount` succeeds.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `max_amount` | `i128` | — |
| `effective_at` | `u64` | — |

#### `set_attestation_cap`

`set_attestation_cap(admin: Address, cap: u32) -> Result<(), VoucherError>`

> Sets how many attestations one attester may make per UTC day.
>
> Takes effect at once, including for today's count. Must be at least
> 1: to stop an attester entirely, remove it from the registry.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `cap` | `u32` | — |

#### `set_dispute_bond_bps`

`set_dispute_bond_bps(admin: Address, bps: u32) -> Result<(), VoucherError>`

> Sets the bond a funder posts to dispute, in basis points of the voucher
> amount. `0`, the default, makes disputing free; the most allowed is
> `MAX_DISPUTE_BOND_BPS` (`InvalidDisputeBond`).
>
> Applies to disputes raised afterwards. A bond already posted keeps the
> amount it was posted with.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `bps` | `u32` | — |

#### `set_dispute_window_bounds`

`set_dispute_window_bounds(admin: Address, min: u64, max: u64) -> Result<(), VoucherError>`

> Sets the range a funder's per-voucher dispute window must fall in.
>
> `min` must be at least 1 and no more than `max`
> (`InvalidDisputeWindow`). Affects vouchers funded afterwards; a voucher
> keeps the window it was funded with.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `min` | `u64` | — |
| `max` | `u64` | — |

#### `set_escrow_cap_warn_bps`

`set_escrow_cap_warn_bps(admin: Address, bps: u32) -> Result<(), VoucherError>`

> Sets the fraction of the escrow cap, in basis points, at which a
> clinic crossing it fires `EscrowCapWarning`. `0` disables the warning,
> the default.
>
> Lets clients surface a clinic nearing its cap before a funding call
> actually fails with `EscrowCapReached`.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `bps` | `u32` | — |

#### `set_expiry_warning_intervals`

`set_expiry_warning_intervals(admin: Address, intervals: Vec<u64>) -> Result<(), VoucherError>`

> Sets the intervals before expiry at which `check_voucher_expiry`
> warns, in seconds. Each interval must be positive
> (`InvalidExpiryWarningInterval` otherwise). An empty list disables
> warnings; the default is `DEFAULT_EXPIRY_WARNING_INTERVALS`
> (seven days and one day).

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `intervals` | `Vec<u64>` | — |

#### `set_fee_bounds`

`set_fee_bounds(admin: Address, min: u32, max: u32) -> Result<(), VoucherError>`

> Sets the band `set_fee_bps` must keep the protocol fee inside.
>
> `min` must be no more than `max`, and `max` no more than
> `MAX_FEE_BPS` (`FeeOutOfBounds` otherwise): the band can only narrow
> the protocol-wide ceiling, never widen it. Does not itself change the
> current fee, even if it now falls outside the new band; the next
> `set_fee_bps` must bring it back inside.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `min` | `u32` | — |
| `max` | `u32` | — |

#### `set_fee_bps`

`set_fee_bps(admin: Address, fee_bps: u32) -> Result<(), VoucherError>`

> Changes the protocol fee, in basis points.
>
> Rejected with `FeeOutOfBounds` unless `fee_bps` lies inside the
> current band from `get_fee_bounds` (or the protocol-wide
> `MAX_FEE_BPS` ceiling, until the band has been narrowed), and with
> `InvalidAttesterShare` if it would drop below the attester share.
> Applies to vouchers funded afterwards; a voucher already funded keeps
> the fee quoted when it was funded.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `fee_bps` | `u32` | — |

#### `set_max_escrow_per_provider`

`set_max_escrow_per_provider(admin: Address, max: i128) -> Result<(), VoucherError>`

> Sets the most value one clinic may hold in escrow at once, across all
> its open vouchers. `0` means unlimited, the default.
>
> A limit on loss while clinic verification is young: if a verified
> clinic turns out to be fraudulent, at most this much is exposed to it.
> Takes effect for new vouchers only; vouchers already funded settle or
> refund as normal even if the clinic is above a lowered cap.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `max` | `i128` | — |

#### `set_presence_threshold`

`set_presence_threshold(admin: Address, threshold: i128) -> Result<(), VoucherError>`

> Sets the value above which a voucher must carry a presence commitment.
>
> `threshold` must not be negative (`InvalidPresenceThreshold`), and `0`
> disables the protocol-level requirement. Vouchers already funded are
> unaffected; the check applies when a voucher is created.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `threshold` | `i128` | — |

#### `set_rounding_policy`

`set_rounding_policy(admin: Address, policy: RoundingPolicy) -> Result<(), VoucherError>`

> Sets how basis-point arithmetic rounds its remainder. Admin only.
>
> The protocol fee is `amount * fee_bps / 10_000`; when that does not
> divide evenly the policy decides who keeps the fraction. `Down`, the
> default, leaves it with the clinic, which is what the contract did
> before the policy was configurable.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `policy` | `RoundingPolicy` | — |

#### `settle`

`settle(voucher_id: u64) -> Result<(), VoucherError>`

> Releases escrow to the provider once the dispute window has closed.
>
> Permissionless: anyone may trigger settlement of an eligible
> voucher, so a provider is never dependent on the funder or an
> operator to get paid.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `statuses`

`statuses(ids: Vec<u64>) -> Vec<(u64, VoucherStatus)>`

> Current status of up to `MAX_STATUSES_PER_CALL` vouchers, in the order
> the ids were given.
>
> Ids that do not exist are omitted, and ids beyond the cap are ignored,
> so page a larger list with repeated calls. This is a view: it never
> bumps a voucher's TTL, which is what makes refreshing a wallet cheap.

| Parameter | Type | Description |
| --- | --- | --- |
| `ids` | `Vec<u64>` | — |

#### `upgrade`

`upgrade(upgrade_authority: Address, new_wasm_hash: BytesN<32>) -> Result<(), VoucherError>`

> Upgrades the contract's Wasm byte-code in place. Requires the
> upgrade authority, not the operational `admin` \xe2\x80\x94 see issue #406.

| Parameter | Type | Description |
| --- | --- | --- |
| `upgrade_authority` | `Address` | — |
| `new_wasm_hash` | `BytesN<32>` | — |

#### `version`

`version() -> String`

> Crate version this contract was built from, e.g. `"0.2.0"`.
>
> Lets integrators and the indexer tell deployments apart without
> comparing wasm hashes.

#### `voucher_summary`

`voucher_summary(voucher_id: u64) -> Option<{"value_type":{"tuple":{"value_types":[{"bytes_n":{"n":32}},"address","address","u32","i128","u32","u64","u64"]}}}>`

> The fields `sponsor` needs to match this voucher, in one call.
>
> `(beneficiary_ref, funder, provider, service_code, amount, status,
> created_at, expires_at)`, where `status` is the voucher's
> `VoucherStatus` as a number: 0 `Funded`, 1 `Claimed`, 2 `Attested`,
> 3 `Settled`, 4 `Disputed`, 5 `Refunded`. `None` when the voucher
> does not exist.
>
> Declared over primitives so the two contracts share no types and can
> be upgraded independently.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `voucher_totals_by_status`

`voucher_totals_by_status(status: VoucherStatus) -> StatusTotals`

> Current count and total amount of every voucher in `status`.
>
> Maintained incrementally on every status transition rather than
> computed by scanning vouchers, so an indexer can cross-check its own
> event-scan projection against a cheap on-chain read, documented here
> as the reconciliation source: this value and a correct projection
> always agree, because both update from the same set of transitions.

| Parameter | Type | Description |
| --- | --- | --- |
| `status` | `VoucherStatus` | — |

### Events

#### `admin_changed`

Struct `AdminChanged`; data format `map`.

> Emitted when the nominee accepts and becomes the new admin.

Topics: `admin_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_admin` | data | `Address` | — |

#### `admin_proposed`

Struct `AdminProposed`; data format `map`.

> Emitted when an admin nominates a successor. The nominee must call
> `accept_admin` to complete the handover.

Topics: `admin_proposed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `pending_admin` | data | `Address` | — |

#### `attestation_cap_changed`

Struct `AttestationCapChanged`; data format `map`.

Topics: `attestation_cap_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `cap` | data | `u32` | — |

#### `claim_released`

Struct `ClaimReleased`; data format `map`.

> A provider gave up a claim on a voucher whose patient never attended,
> returning it to `Funded` so it can be reclaimed or refunded.

Topics: `claim_released`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |

#### `co_funder_refunded`

Struct `CoFunderRefunded`; data format `map`.

> Fired alongside `VoucherRefunded` when a voucher has a co-funder: its
> share of the refund going back to it.

Topics: `co_funder_refunded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `co_funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `amount` | data | `i128` | — |

#### `dispute_bond_changed`

Struct `DisputeBondChanged`; data format `map`.

> The admin changed the bond a funder posts to dispute. `bps` is 0 when
> disputing is free.

Topics: `dispute_bond_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `bps` | data | `u32` | — |

#### `dispute_bond_posted`

Struct `DisputeBondPosted`; data format `map`.

> A funder posted a bond with their dispute.

Topics: `dispute_bond_posted`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `amount` | data | `i128` | — |

#### `dispute_bond_released`

Struct `DisputeBondReleased`; data format `map`.

> A dispute ended and its bond was paid out: `returned` to the funder and
> `forfeited` to the clinic. The two sum to the bond posted.

Topics: `dispute_bond_released`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `returned` | data | `i128` | — |
| `forfeited` | data | `i128` | — |

#### `dispute_resolved`

Struct `DisputeResolved`; data format `map`.

Topics: `dispute_resolved`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `refunded_funder` | data | `bool` | `true` only when the funder received the whole voucher back. |
| `to_provider` | data | `i128` | Appended: the gross amount awarded to the clinic, before the fee. Zero on a full refund, the whole voucher on a full payout, and anything between for `resolve_split`. |
| `fee` | data | `i128` | Appended: the protocol fee deducted from `to_provider`. |
| `to_funder` | data | `i128` | Appended: the remainder returned to the funder. |

#### `dispute_responded`

Struct `DisputeResponded`; data format `map`.

Topics: `dispute_responded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `response_code` | data | `u32` | — |

#### `dispute_window_bounds_changed`

Struct `DisputeWindowBoundsChanged`; data format `map`.

> The admin changed the range a funder's per-voucher dispute window must
> fall in.

Topics: `dispute_window_bounds_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `min` | data | `u64` | — |
| `max` | data | `u64` | — |

#### `escrow_cap_changed`

Struct `EscrowCapChanged`; data format `map`.

> The admin changed the most value one clinic may hold in escrow. `max` is
> 0 for unlimited.

Topics: `escrow_cap_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `max` | data | `i128` | — |

#### `escrow_cap_warn_bps_changed`

Struct `EscrowCapWarnBpsChanged`; data format `map`.

> The admin changed the escrow-cap warning threshold, in basis points of
> `EscrowCap`. `bps` is 0 when the warning is disabled.

Topics: `escrow_cap_warn_bps_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `bps` | data | `u32` | — |

#### `escrow_cap_warning`

Struct `EscrowCapWarning`; data format `map`.

> A clinic's open escrow crossed `EscrowCapWarnBps` of its escrow cap.
> Fires once per crossing: it stays silent on every further funding call
> while the clinic remains above the threshold, and can fire again only
> after the clinic's exposure drops back below it.

Topics: `escrow_cap_warning`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `exposure` | data | `i128` | — |
| `cap` | data | `i128` | — |
| `bps` | data | `u32` | — |

#### `fee_bounds_changed`

Struct `FeeBoundsChanged`; data format `map`.

> The admin changed the band `set_fee_bps` must keep `fee_bps` inside.

Topics: `fee_bounds_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `min_fee_bps` | data | `u32` | — |
| `max_fee_bps` | data | `u32` | — |

#### `fee_bps_changed`

Struct `FeeBpsChanged`; data format `map`.

> The admin changed the protocol fee, in basis points.

Topics: `fee_bps_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `fee_bps` | data | `u32` | — |

#### `initialized`

Struct `Initialized`; data format `map`.

Topics: `initialized`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | data | `Address` | — |

#### `max_amount_changed`

Struct `MaxAmountChanged`; data format `map`.

> The admin activated a scheduled change to the maximum voucher amount.

Topics: `max_amount_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `previous_max_amount` | data | `i128` | — |
| `new_max_amount` | data | `i128` | — |

#### `presence_threshold_changed`

Struct `PresenceThresholdChanged`; data format `map`.

> The admin changed the value above which a voucher must carry a presence
> commitment. `threshold` is 0 when no protocol-level requirement applies.

Topics: `presence_threshold_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `threshold` | data | `i128` | — |

#### `upgrade_authority_changed`

Struct `UpgradeAuthorityChanged`; data format `map`.

> Emitted when the nominee accepts and becomes the upgrade authority.

Topics: `upgrade_authority_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_upgrade_authority` | data | `Address` | — |

#### `upgrade_authority_proposed`

Struct `UpgradeAuthorityProposed`; data format `map`.

> Emitted when the upgrade authority nominates a successor. The nominee
> must call `accept_upgrade_authority` to complete the handover.

Topics: `upgrade_authority_proposed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `upgrade_authority` | topic list | `Address` | — |
| `pending_upgrade_authority` | data | `Address` | — |

#### `upgraded`

Struct `Upgraded`; data format `map`.

> Emitted when a contract's WASM executable is upgraded in place.

Topics: `upgraded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_wasm_hash` | data | `BytesN<32>` | — |

#### `voucher_amount_reduced`

Struct `VoucherAmountReduced`; data format `map`.

Topics: `voucher_amount_reduced`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `service_code` | data | `u32` | Appended, after the original fields; see `VoucherClaimed`. |
| `previous_amount` | data | `i128` | The amount escrowed before this call. |
| `amount` | data | `i128` | The amount escrowed now. |
| `refunded` | data | `i128` | What went back to the funder: `previous_amount - amount`. |

#### `voucher_attested`

Struct `VoucherAttested`; data format `map`.

Topics: `voucher_attested`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `attester` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `attested_at` | data | `u64` | — |
| `dispute_deadline` | data | `u64` | — |
| `service_code` | data | `u32` | Appended, after the original fields; see `VoucherClaimed`. |
| `amount` | data | `i128` | — |
| `remaining_today` | data | `u32` | Appended: attestations this attester has left today (UTC), so a burst from one key is visible to the indexer as it happens. |
| `outcome_code` | data | `u32` | Appended: bounded clinical outcome code from `attest_with_outcome` (`OUTCOME_UNSPECIFIED` when attested with plain `attest`). |

#### `voucher_claimed`

Struct `VoucherClaimed`; data format `map`.

Topics: `voucher_claimed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `claimed_at` | data | `u64` | — |
| `service_code` | data | `u32` | Appended, after the original fields: what was claimed, in the voucher's own event, so a single event needs no storage lookup. |
| `amount` | data | `i128` | — |

#### `voucher_co_funded`

Struct `VoucherCoFunded`; data format `map`.

> Fired by `add_co_funder` when a second funder tops up an unclaimed
> voucher.

Topics: `voucher_co_funded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `co_funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `amount` | data | `i128` | — |
| `total_amount` | data | `i128` | The voucher's total amount after this contribution. |

#### `voucher_created`

Struct `VoucherCreated`; data format `map`.

Topics: `voucher_created`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `provider` | topic list | `Address` | — |
| `beneficiary_ref` | topic list | `BytesN<32>` | Indexed so a patient can find every voucher funded for them, including ones not yet settled. |
| `voucher_id` | data | `u64` | — |
| `service_code` | data | `u32` | — |
| `amount` | data | `i128` | — |
| `created_at` | data | `u64` | — |
| `expires_at` | data | `u64` | — |
| `purpose_tag` | data | `Option<{"value_type":"string"}>` | Appended: the funder's optional accounting tag (`VoucherOptions.purpose_tag`), or `None` when not set. |

#### `voucher_declined`

Struct `VoucherDeclined`; data format `map`.

Topics: `voucher_declined`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `reason_code` | data | `u32` | — |
| `service_code` | data | `u32` | — |
| `amount` | data | `i128` | — |

#### `voucher_disputed`

Struct `VoucherDisputed`; data format `map`.

Topics: `voucher_disputed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `reason_code` | data | `u32` | — |
| `service_code` | data | `u32` | Appended, after the original fields; see `VoucherClaimed`. |
| `amount` | data | `i128` | — |

#### `voucher_expiring_soon`

Struct `VoucherExpiringSoon`; data format `map`.

> Fired by `check_voucher_expiry` once per configured interval before a
> live voucher expires, so the indexer can trigger a reminder.

Topics: `voucher_expiring_soon`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `provider` | data | `Address` | — |
| `service_code` | data | `u32` | — |
| `amount` | data | `i128` | — |
| `expires_at` | data | `u64` | — |
| `interval_secs` | data | `u64` | The configured interval (seconds before expiry) this warning is for. |
| `now` | data | `u64` | — |

#### `voucher_reassigned`

Struct `VoucherReassigned`; data format `map`.

Topics: `voucher_reassigned`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `old_ref` | data | `BytesN<32>` | — |
| `new_ref` | data | `BytesN<32>` | — |

#### `voucher_redirected`

Struct `VoucherRedirected`; data format `map`.

Topics: `voucher_redirected`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `new_provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `previous_provider` | data | `Address` | — |
| `service_code` | data | `u32` | — |

#### `voucher_refunded`

Struct `VoucherRefunded`; data format `map`.

Topics: `voucher_refunded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `funder` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `amount` | data | `i128` | The amount paid back to `funder`: the whole voucher amount, or `amount - co_funder_share` once a co-funder has topped it up. |
| `service_code` | data | `u32` | Appended, after the original fields; see `VoucherClaimed`. |

#### `voucher_settled`

Struct `VoucherSettled`; data format `map`.

Topics: `voucher_settled`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `net` | data | `i128` | — |
| `fee` | data | `i128` | — |
| `service_code` | data | `u32` | Appended, after the original fields: the gross amount escrowed, beside the `net` and `fee` that were paid out. |
| `amount` | data | `i128` | — |
| `attester_share` | data | `i128` | Appended: the part of `fee` routed to the attester. The fee account received `fee - attester_share`, so `net + fee == amount`. |
| `purpose_tag` | data | `Option<{"value_type":"string"}>` | Appended: the same accounting tag the voucher was funded with (`VoucherOptions.purpose_tag`), or `None` when not set. Echoed here too so a settlement can be grouped without looking the voucher up. |

### Errors

#### `VoucherError`

| Code | Error | Description |
| --- | --- | --- |
| 1 | `AlreadyInitialized` | — |
| 2 | `NotInitialized` | — |
| 3 | `NotAuthorized` | — |
| 4 | `VoucherNotFound` | — |
| 5 | `ProviderNotActive` | — |
| 6 | `ServiceNotOffered` | — |
| 7 | `AmountBelowPrice` | — |
| 8 | `InvalidAmount` | — |
| 9 | `InvalidExpiry` | — |
| 10 | `InvalidStatus` | — |
| 11 | `VoucherExpired` | — |
| 12 | `NotYetExpired` | — |
| 13 | `DisputeWindowOpen` | — |
| 14 | `DisputeWindowClosed` | — |
| 15 | `InvalidFee` | — |
| 16 | `MathOverflow` | — |
| 17 | `NoPendingAdmin` | — |
| 18 | `ServiceUnavailable` | The clinic has paused this service; it cannot be funded until it is made available again. |
| 19 | `AttestationCapReached` | This attester has used up today's attestations; try again tomorrow (UTC) or ask the admin to raise the cap. |
| 20 | `InvalidAttestationCap` | The attestation cap must be at least 1. |
| 21 | `InvalidAttesterShare` | `attester_share_bps` was greater than `fee_bps`. The attester's share is carved out of the protocol fee, so it cannot exceed it. |
| 22 | `AmountNotReduced` | The new amount is not lower than the amount already escrowed, so there is nothing to give back. |
| 23 | `EscrowShortfall` | The contract holds less of the settlement token than this voucher escrows. Happens only if the token issuer clawed escrowed funds back. |
| 24 | `TokenTransferFailed` | The token refused the payment, typically because the issuer froze (deauthorized) the escrow or the recipient. Nothing moved; the voucher is unchanged and the call can be retried once the freeze is lifted. |
| 25 | `ProviderAtCapacity` | The clinic already has as many vouchers outstanding as the capacity it declared in the registry. |
| 26 | `EscrowCapReached` | Funding this voucher would take the clinic's escrow above the per-clinic cap. |
| 27 | `InvalidEscrowCap` | The per-clinic escrow cap cannot be negative. |
| 28 | `PresenceProofRequired` | This voucher was funded with a presence commitment, so the clinic must claim it with `claim_with_proof`. |
| 29 | `InvalidPresenceProof` | The secret does not hash to the voucher's presence commitment. |
| 30 | `NoPresenceCommitment` | `claim_with_proof` on a voucher funded without a presence commitment. |
| 31 | `InvalidDisputeWindow` | The chosen dispute window is outside the allowed bounds, or the bounds themselves are invalid. |
| 35 | `AmountAboveMaxPrice` | The amount is more than `MAX_OVERPAY_BPS` above the listed service price. |
| 36 | `InvalidMaxAmount` | A configured maximum voucher amount was zero or negative. |
| 37 | `MaxAmountNoticeTooShort` | A scheduled maximum-amount change gave less than the required notice. |
| 38 | `NoPendingMaxAmount` | `apply_max_amount` ran with no maximum-amount change pending. |
| 39 | `MaxAmountChangeNotReady` | A pending maximum-amount change has not yet reached its effective time. |
| 40 | `DisputeAlreadyResponded` | The clinic already responded to this dispute; a dispute is answered once. |
| 41 | `InvalidResponseCode` | A dispute response code was zero; zero means "no response". |
| 42 | `SelfFunded` | A voucher was funded by the clinic that would be paid for it. |
| 43 | `PresenceCommitmentRequired` | The service requires a presence commitment that was not supplied. |
| 44 | `AmountExceedsMax` | The funded amount is above the configured maximum voucher amount. |
| 45 | `PriceChanged` | The listed service price changed between funding and settlement. |
| 46 | `TokenAmountMismatch` | A token transfer moved a different amount than the contract expected. |
| 47 | `InvalidPresenceThreshold` | A configured presence-commitment threshold was negative. |
| 48 | `InvalidOutcomeCode` | An outcome code given to `attest_with_outcome` is not one of the allowed values. |
| 49 | `CoFunderAlreadySet` | `add_co_funder` on a voucher that already has one: only a single co-funder is supported per voucher. |
| 50 | `InvalidCoFunderAmount` | A co-funder contribution was zero or negative. |
| 51 | `InvalidCoFunder` | The co-funder is the same address as the funder, or the provider. |
| 52 | `ReceiptMintFailed` | The receipt book refused to mint the care receipt. The payout is rolled back with it, so the call can be retried. |
| 53 | `InvalidDisputeBond` | The dispute bond is above `MAX_DISPUTE_BOND_BPS`. |
| 54 | `InvalidExpiryWarningInterval` | An expiry warning interval was zero. |
| 55 | `InvalidEscrowCapWarnBps` | `set_escrow_cap_warn_bps` was given a value above 10_000 (100%). |
| 56 | `EmptyBatch` | `resolve_stale_disputes` was called with an empty list of ids. |
| 57 | `BatchTooLarge` | `resolve_stale_disputes` listed more ids than `MAX_BATCH_RESOLVE`. |

### Types

#### `Config`

Struct.

> Protocol-level settings, fixed at initialization.

| Field | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `attester_share_bps` | `u32` | Share of the voucher amount paid to the attester, in basis points. Carved out of `fee_bps`, so it can never exceed the protocol fee: the clinic's net is unchanged, the attester receives `amount * attester_share_bps / 10_000`, and the fee account receives the rest. Zero means attesters are not paid at settlement, which is exactly the pre-attester-share behaviour. |
| `dispute_window` | `u64` | Seconds a funder has to dispute after attestation. |
| `fee_account` | `Address` | — |
| `fee_bps` | `u32` | Protocol fee in basis points. 100 = 1%. |
| `max_amount` | `i128` | Maximum amount accepted for one voucher, in the settlement token's smallest unit. |
| `receipt_book` | `Address` | — |
| `registry` | `Address` | — |
| `token` | `Address` | Settlement token. USDC on Stellar in production. |

#### `ContractContext`

Struct.

> Authorization context of a single contract call.
>
> This struct corresponds to a `require_auth_for_args` call for an address
> from `contract` function with `fn_name` name and `args` arguments.

| Field | Type | Description |
| --- | --- | --- |
| `args` | `Vec<Val>` | — |
| `contract` | `Address` | — |
| `fn_name` | `Symbol` | — |

#### `ContractExecutableRef`

Struct.

> Executable referenced via a persistent storage entry owned by a contract,
> either this contract or another contract.
>
> The persistent storage entry owned by the `owner` has the `tag` as its key.

| Field | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `tag` | `String` | — |

#### `CreateContractHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.

| Field | Type | Description |
| --- | --- | --- |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `CreateContractWithConstructorHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.
> This is the same as `CreateContractHostFnContext`, but also has
> contract constructor arguments.

| Field | Type | Description |
| --- | --- | --- |
| `constructor_args` | `Vec<Val>` | — |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `Exposure`

Struct.

> A clinic's open vouchers: every voucher funded to it that has not yet
> been settled or refunded, counted and summed.
>
> Raised by `create_voucher` and lowered when a voucher settles or refunds,
> so it backs both the clinic's declared capacity and the protocol's
> per-clinic escrow cap.

| Field | Type | Description |
| --- | --- | --- |
| `value` | `i128` | — |
| `vouchers` | `u32` | — |

#### `StatusTotals`

Struct.

> Aggregate count and total amount of every voucher currently in `status`.
> Returned by `voucher_totals_by_status`, one entry per `VoucherStatus`
> variant, so an indexer can reconcile its own event-scan projection against
> a cheap on-chain read instead of only trusting a full replay.

| Field | Type | Description |
| --- | --- | --- |
| `count` | `u32` | — |
| `value` | `i128` | — |

#### `StoredVoucher`

Struct.

> How a voucher is laid out in storage.
>
> `Voucher` is a named struct, which the host encodes as an XDR map: every
> field is stored with its name as a symbol key, so thirteen field names ride
> along in every voucher entry and are paid for in rent for its whole life.
> This tuple struct is encoded as an XDR vec \xe2\x80\x94 values only, in order \xe2\x80\x94 and
> leaves out the id, which is already in the entry's key. The public API
> still takes and returns `Voucher`; only the bytes at rest change.
>
> Field order is part of the storage format: never reorder, only append.
>
> Not in the contract spec: it is `pub(crate)` and never crosses the
> contract boundary, which is what soroban-sdk 29 keys the spec off.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `Address` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `VoucherStatus` | — |
| `6` | `u64` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |
| `9` | `u64` | — |
| `10` | `u64` | — |
| `11` | `Option<{"value_type":"address"}>` | — |
| `12` | `u32` | — |
| `13` | `u64` | — |
| `14` | `u32` | — |
| `15` | `u32` | — |
| `16` | `Option<{"value_type":"address"}>` | — |
| `17` | `i128` | — |

#### `StoredVoucherV1`

Struct.

> Older positional layouts, kept only so a voucher written by an earlier
> deployment still decodes. New writes always use `StoredVoucher`; a read
> falls back to the longest version whose field count matches and defaults
> the fields that version predates to `0`.
>
> The layouts are a strict prefix chain, appended in the order the fields
> were added to the protocol:
> V1 (12) \xe2\x86\x92 V2 (13, `+updated_ledger`) \xe2\x86\x92 V3 (14, `+disputed_at`) \xe2\x86\x92
> V4 (15, `+response_code`) \xe2\x86\x92 V5 (16, `+outcome_code`) \xe2\x86\x92
> StoredVoucher (18, `+co_funder, +co_funder_share`).

| Field | Type | Description |
| --- | --- | --- |
| `0` | `Address` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `VoucherStatus` | — |
| `6` | `u64` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |
| `9` | `u64` | — |
| `10` | `u64` | — |
| `11` | `Option<{"value_type":"address"}>` | — |

#### `StoredVoucherV2`

Struct.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `Address` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `VoucherStatus` | — |
| `6` | `u64` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |
| `9` | `u64` | — |
| `10` | `u64` | — |
| `11` | `Option<{"value_type":"address"}>` | — |
| `12` | `u32` | — |

#### `StoredVoucherV3`

Struct.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `Address` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `VoucherStatus` | — |
| `6` | `u64` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |
| `9` | `u64` | — |
| `10` | `u64` | — |
| `11` | `Option<{"value_type":"address"}>` | — |
| `12` | `u32` | — |
| `13` | `u64` | — |

#### `StoredVoucherV4`

Struct.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `Address` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `VoucherStatus` | — |
| `6` | `u64` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |
| `9` | `u64` | — |
| `10` | `u64` | — |
| `11` | `Option<{"value_type":"address"}>` | — |
| `12` | `u32` | — |
| `13` | `u64` | — |
| `14` | `u32` | — |

#### `StoredVoucherV5`

Struct.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `Address` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `VoucherStatus` | — |
| `6` | `u64` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |
| `9` | `u64` | — |
| `10` | `u64` | — |
| `11` | `Option<{"value_type":"address"}>` | — |
| `12` | `u32` | — |
| `13` | `u64` | — |
| `14` | `u32` | — |
| `15` | `u32` | — |

#### `SubContractInvocation`

Struct.

> Value of contract node in InvokerContractAuthEntry tree.

| Field | Type | Description |
| --- | --- | --- |
| `context` | `ContractContext` | — |
| `sub_invocations` | `Vec<InvokerContractAuthEntry>` | — |

#### `Voucher`

Struct.

> An escrowed commitment to pay one provider for one service.
>
> The funder is whoever paid \xe2\x80\x94 the patient themselves, or a family member
> sending from abroad. `beneficiary_ref` is an opaque salted hash of an
> off-chain patient identifier; it carries no clinical meaning and cannot
> be reversed into an identity from on-chain data alone.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | — |
| `attested_at` | `u64` | — |
| `attester` | `Option<{"value_type":"address"}>` | Attester who confirmed delivery, recorded by `attest`. `None` until attestation. Settlement pays this address its share of the protocol fee, which is why it is stored on the voucher rather than looked up later: the attester of record is the one who did the work. |
| `beneficiary_ref` | `BytesN<32>` | — |
| `claimed_at` | `u64` | — |
| `co_funder` | `Option<{"value_type":"address"}>` | A second funder who topped up this voucher with `add_co_funder` while it was still `Funded`. `None` until one does. |
| `co_funder_share` | `i128` | The co-funder's share of `amount`, set once by `add_co_funder` and never afterwards. Zero while `co_funder` is `None`. On refund, this much goes back to `co_funder` and `amount - co_funder_share` to `funder`; on settlement the clinic is paid against the combined `amount` as always. |
| `created_at` | `u64` | — |
| `dispute_deadline` | `u64` | Earliest ledger time at which `settle` may run. Zero until attested. |
| `disputed_at` | `u64` | Ledger time when `dispute` moved this voucher to `Disputed`. Zero until disputed. |
| `expires_at` | `u64` | — |
| `funder` | `Address` | — |
| `id` | `u64` | — |
| `outcome_code` | `u32` | Clinical outcome code recorded by the attester alongside attestation; zero (`OUTCOME_UNSPECIFIED`) means `attest` was used instead of `attest_with_outcome`, or no outcome was given. |
| `provider` | `Address` | — |
| `response_code` | `u32` | Clinic's response to a dispute; zero means no response was submitted. |
| `service_code` | `u32` | — |
| `status` | `VoucherStatus` | — |
| `updated_ledger` | `u32` | Ledger sequence of the last write to this voucher: funding, claim, attestation, dispute, settlement, refund, redirect or reduction. Indexers reconcile against ledger sequence rather than ledger time, which is only approximate. Vouchers written before this field existed decode with `0`, meaning the ledger is unknown. |

#### `VoucherOptions`

Struct.

> Optional terms a funder can attach to a voucher with
> `create_voucher_with_options`. Both default to off, and a voucher funded
> with `create_voucher` behaves exactly as before.

| Field | Type | Description |
| --- | --- | --- |
| `dispute_window` | `Option<{"value_type":"u64"}>` | Seconds the funder has to dispute after attestation, in place of the protocol-wide `Config.dispute_window`. Must lie within the dispute window bounds. |
| `presence_commitment` | `Option<{"value_type":{"bytes_n":{"n":32}}}>` | SHA-256 of a secret the funder gives the patient. When set, the clinic can only claim with `claim_with_proof`, revealing the secret, which shows it had the patient in front of it. |
| `purpose_tag` | `Option<{"value_type":"string"}>` | A funder-set accounting tag, echoed back in `voucher_created` and `voucher_settled` so downstream accounting can group vouchers by program or purpose without an off-chain lookup. Bounded to `MAX_PURPOSE_TAG_LEN` bytes (`PurposeTagTooLong` otherwise). Carries no protocol meaning: the contract never reads it to make a decision. |

#### `RoundingPolicy`

Enum.

> How fractional stroops from basis-point arithmetic are rounded.
>
> The protocol fee is `amount * fee_bps / 10_000`. When this does not divide
> evenly, the remainder must go somewhere. The policy decides where.

| Case | Value | Description |
| --- | --- | --- |
| `Down` | 0 | Truncate toward zero \xe2\x80\x94 the clinic keeps the fraction. This is the implicit behaviour before the policy was configurable. |
| `Nearest` | 1 | Round to the nearest stroop; ties go to the protocol. |
| `Up` | 2 | Round up \xe2\x80\x94 the protocol keeps the fraction. |

#### `NextAction`

Enum.

> The next step the protocol expects for a voucher, as returned by
> `next_action`. New variants are added, never renumbered.

| Case | Value | Description |
| --- | --- | --- |
| `Claim` | 0 | The provider should `claim` it before the deadline, or the funder may `refund` it once that deadline passes. |
| `Attest` | 1 | A registry attester should `attest` delivery before the deadline, or the funder may `refund` it once that deadline passes. The provider's own `release_claim` is also valid at this stage, with no deadline. |
| `Settle` | 2 | Anyone may `settle` it from the deadline onward; the funder may `dispute` it before then. |
| `ResolveDispute` | 3 | The admin should `resolve_dispute` (or `resolve_split`) before the deadline, or the funder may `refund` it once that deadline passes. |
| `None` | 4 | Terminal: `Settled` or `Refunded`. Nothing more happens. |

#### `VoucherStatus`

Enum.

> Lifecycle of a single care voucher.
>
> ```text
> claim            attest          settle
> Funded \xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80> Claimed \xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80> Attested \xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80> Settled
> \xe2\x94\x82                       \xe2\x94\x82                  \xe2\x94\x82
> \xe2\x94\x82 refund                \xe2\x94\x82 dispute          \xe2\x94\x82 dispute
> \xe2\x94\x82 (expired or           \xe2\x96\xbc                  \xe2\x96\xbc
> \xe2\x94\x82  clinic inactive)  Disputed <\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x98
> \xe2\x96\xbc                       \xe2\x94\x82                       \xe2\x94\x82
> Refunded  <\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80 resolve \xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\xb4\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80 resolve \xe2\x94\x80\xe2\x94\x80\xe2\x94\x80\xe2\x94\x80> Settled
> \xe2\x96\xb2                       \xe2\x94\x82
> \xe2\x94\x94\xe2\x94\x80\xe2\x94\x80 refund (claimed grace or disputed for 30 days)
> ```
>
> `Settled` and `Refunded` are terminal.

| Case | Value | Description |
| --- | --- | --- |
| `Funded` | 0 | — |
| `Claimed` | 1 | — |
| `Attested` | 2 | — |
| `Settled` | 3 | — |
| `Disputed` | 4 | — |
| `Refunded` | 5 | — |

#### `Context`

Union.

> Context of a single authorized call performed by an address.
>
> Custom account contracts that implement `__check_auth` special function
> receive a list of `Context` values corresponding to all the calls that
> need to be authorized.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(ContractContext)` | Contract invocation. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Contract that has a constructor with no arguments is created. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Contract that has a constructor with 1 or more arguments is created. |

#### `ContractExecutable`

Union.

> Contract executable used for creating a new contract and used in
> `CreateContractHostFnContext`.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | Executable specified by the contract instance as a specific Wasm contract code entry identified by its Wasm sha256 hash. |
| `ExternalRef` | `(ContractExecutableRef)` | Executable reference via a persistent storage entry owned by this contract or another contract. |

#### `DataKey`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Config` | `()` | — |
| `NextId` | `()` | — |
| `FeeBounds` | `()` | The band `set_fee_bps` must keep the protocol fee inside. Absent means `(0, MAX_FEE_BPS)`: the protocol-wide ceiling, unnarrowed. |
| `Voucher` | `(u64)` | — |
| `PendingAdmin` | `()` | Address nominated by `propose_admin`, awaiting `accept_admin`. |
| `PendingMaxAmount` | `()` | The pending voucher amount cap and the earliest time it may be activated. |
| `AttestationCap` | `()` | Most attestations one attester may make per UTC day. Unset means `DEFAULT_MAX_ATTESTATIONS_PER_DAY`. |
| `Attestations` | `(Address, u64)` | Attestations made by an attester on a UTC day (`timestamp / 86400`). Temporary storage: it only has to outlive the day it counts. |
| `Options` | `(u64)` | A voucher's `VoucherOptions`. Written only for vouchers that set one, so a plain voucher pays for no extra storage. |
| `DisputeWindowBounds` | `()` | Shortest and longest per-voucher dispute window a funder may choose. Unset means `DEFAULT_DISPUTE_WINDOW_BOUNDS`. |
| `OpenEscrow` | `()` | Total amount held in escrow by vouchers that are not yet settled or refunded. Kept in instance storage and updated on every movement of funds, so `escrow_summary` can report it without scanning vouchers. |
| `Exposure` | `(Address)` | What a clinic currently has in escrow: see `Exposure`. |
| `EscrowCap` | `()` | Most value one clinic may hold in escrow at once. Unset or 0 means unlimited. |
| `PresenceThreshold` | `()` | Value above which a voucher must carry a presence commitment. Unset or 0 means no protocol-level requirement. |
| `EscrowCapWarnBps` | `()` | Fraction of `EscrowCap`, in basis points, at which a clinic crossing it fires `EscrowCapWarning`. Unset or 0 disables the warning. |
| `ExposureWarned` | `(Address)` | Whether a clinic is currently above `EscrowCapWarnBps` of its cap, so the warning fires once per crossing instead of on every funding call while it stays above the threshold. |
| `StatusTotals` | `(VoucherStatus)` | Running `(count, total amount)` of every voucher currently in this status. One entry per `VoucherStatus` variant, maintained incrementally on every status transition, so an indexer can cross-check its own projection cheaply instead of only trusting a full event replay. |
| `StorageVersion` | `()` | Contract code / schema version for migrations. |
| `UpgradeAuthority` | `()` | Address that may call `upgrade`, distinct from `Config.admin`. Set at `initialize` to the initial admin, then moved independently via `propose_upgrade_authority` / `accept_upgrade_authority`. |
| `PendingUpgradeAuthority` | `()` | Address nominated by `propose_upgrade_authority`, awaiting `accept_upgrade_authority`. |
| `DisputeBondBps` | `()` | Bond a funder posts to dispute, in basis points of the voucher amount. Unset or 0 means disputing is free. |
| `DisputeBond` | `(u64)` | Bond held for a voucher's open dispute. Absent when none was posted. |
| `ExpiryWarningIntervals` | `()` | Seconds before a voucher expires at which `check_voucher_expiry` warns. Absent means the default intervals. |
| `ExpiryWarned` | `(u64)` | Intervals already warned for a voucher. Written only after a warning fires, so an un-warned voucher pays for no extra entry. |

#### `Executable`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | — |
| `StellarAsset` | `()` | — |
| `Account` | `()` | — |

#### `InvokerContractAuthEntry`

Union.

> A node in the tree of authorizations performed on behalf of the current
> contract as invoker of the contracts deeper in the call stack.
>
> This is used as an argument of `authorize_as_current_contract` host function.
>
> This tree corresponds `require_auth[_for_args]` calls on behalf of the
> current contract.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(SubContractInvocation)` | Invoke a contract. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Create a contract passing 0 arguments to constructor. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Create a contract passing 0 or more arguments to constructor. |

---

## receipt

26 functions, 1 error enum, 7 events, 16 custom types.

### Functions

#### `accept_admin`

`accept_admin(new_admin: Address) -> Result<(), ReceiptError>`

> The nominated address accepts and becomes admin.

| Parameter | Type | Description |
| --- | --- | --- |
| `new_admin` | `Address` | — |

#### `accept_minter`

`accept_minter(new_minter: Address) -> Result<(), ReceiptError>`

> The nominated address accepts and becomes the minter.

| Parameter | Type | Description |
| --- | --- | --- |
| `new_minter` | `Address` | — |

#### `bump`

`bump(voucher_ids: Vec<u64>) -> Result<(), ReceiptError>`

> Extends the storage lifetime of a batch of receipts without touching
> their fields.
>
> Permissionless maintenance: anyone may pay the ledger cost to keep a
> clinic's receipts alive, so a long-lived track record is never archived
> for want of a signer. Unknown ids are skipped, exactly like
> `get_receipts`. A batch larger than `MAX_RECEIPTS_PER_BUMP` is refused
> with `BatchTooLarge` so one call cannot exceed the host's resource
> limits; split the ids and call again.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_ids` | `Vec<u64>` | — |

#### `correct_receipt`

`correct_receipt(admin: Address, voucher_id: u64, new_voucher_id: u64, amount: i128, fee: i128, net: i128, reason: String) -> Result<(), ReceiptError>`

> Corrects a receipt issued in error. Admin only.
>
> Receipts are immutable once minted, so a genuine mistake \xe2\x80\x94 the wrong
> amount, the wrong service code \xe2\x80\x94 cannot be edited in place. This
> instead mints a new receipt, `new_voucher_id`, carrying the right
> `amount`/`fee`/`net` and a `reason`, flags the original `voucher_id`
> as `superseded_by` the new one, and leaves both in storage: the full
> history stays readable rather than being overwritten or deleted.
>
> The correction keeps the original's beneficiary, provider and service
> code \xe2\x80\x94 only the money and the reason change; a correction that also
> needs to move beneficiary or provider is a sign the original mint was
> wrong in a way this is not meant to paper over.
>
> The protocol-wide and provider totals are adjusted by the difference
> between the original and corrected amounts, so `totals` and
> `provider_stats` reflect the corrected figures rather than double
> counting the episode. The settled-episode counts are unchanged: this
> is the same episode, not a new one.
>
> Fails w

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `voucher_id` | `u64` | — |
| `new_voucher_id` | `u64` | — |
| `amount` | `i128` | — |
| `fee` | `i128` | — |
| `net` | `i128` | — |
| `reason` | `String` | — |

#### `count_for`

`count_for(beneficiary_ref: BytesN<32>) -> u32`

> How many settled care episodes this beneficiary reference has.
>
> Extends the counter's TTL like every other persistent read: a patient
> who keeps being treated must not have their history archived out from
> under them because only the receipt entries were being extended.

| Parameter | Type | Description |
| --- | --- | --- |
| `beneficiary_ref` | `BytesN<32>` | — |

#### `get_admin`

`get_admin() -> Result<Address, ReceiptError>`

#### `get_minter`

`get_minter() -> Result<Address, ReceiptError>`

#### `get_pending_admin`

`get_pending_admin() -> Option<{"value_type":"address"}>`

#### `get_pending_minter`

`get_pending_minter() -> Option<{"value_type":"address"}>`

#### `get_receipt`

`get_receipt(voucher_id: u64) -> Result<Receipt, ReceiptError>`

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `get_receipts`

`get_receipts(ids: Vec<u64>) -> Vec<Receipt>`

> Reads several receipts in one call, in the order the ids were given.
>
> A care summary reads a patient's history in one simulation instead of
> one per receipt. Unknown ids are skipped rather than failing the whole
> call, so a page built from an index that has since changed still
> returns everything it can. At most `MAX_RECEIPTS_PER_CALL` ids are
> read; the rest are ignored, exactly like unknown ids. No signature is
> required, and every receipt read is TTL-extended like `get_receipt`.

| Parameter | Type | Description |
| --- | --- | --- |
| `ids` | `Vec<u64>` | — |

#### `get_storage_version`

`get_storage_version() -> u32`

> Storage layout version, or 0 if not yet set.

#### `initialize`

`initialize(admin: Address, minter: Address) -> Result<(), ReceiptError>`

> Sets the admin and the minter. Callable exactly once.
>
> `minter` is the voucher contract address. Contract instances are
> deployed before either is initialised, so the voucher address is known
> here; changing it later goes through `propose_minter` and
> `accept_minter`.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `minter` | `Address` | — |

#### `issue_receipts_batch`

`issue_receipts_batch(minter: Address, provider: Address, service_code: u32, items: Vec<BatchReceiptItem>) -> Result<Vec<u64>, ReceiptError>`

> Issues multiple receipts in one atomic transaction for a group
> treatment session sharing one `provider` and `service_code`.
>
> Callable only by the configured minter (authenticated once per batch).
> Reuses the exact per-item validation, receipt storage, index updates,
> and `ReceiptMinted` event emission as `mint`, while reading and writing
> shared global and per-provider counters once per batch. All-or-nothing:
> if any item is invalid or collides (including duplicate `voucher_id`s
> within the batch), the entire transaction reverts.
>
> Returns the issued receipt (`voucher_id`) list in input order.

| Parameter | Type | Description |
| --- | --- | --- |
| `minter` | `Address` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `items` | `Vec<BatchReceiptItem>` | — |

#### `migrate`

`migrate(admin: Address) -> Result<(), ReceiptError>`

> Migrates the contract storage layout after an upgrade. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |

#### `mint`

`mint(minter: Address, voucher_id: u64, beneficiary_ref: BytesN<32>, provider: Address, service_code: u32, amount: i128, fee: i128, net: i128, external_ref: Option<{"value_type":"string"}>) -> Result<(), ReceiptError>`

> Records a settled care episode. Callable only by the minter.
>
> `amount` is the gross value of the voucher, `fee` the protocol fee
> taken from it and `net` what the provider received. They must add up:
> `net + fee == amount`. The voucher contract passes the same three
> numbers it paid out, so a receipt can be reconciled without the
> settlement event.

| Parameter | Type | Description |
| --- | --- | --- |
| `minter` | `Address` | — |
| `voucher_id` | `u64` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `amount` | `i128` | — |
| `fee` | `i128` | — |
| `net` | `i128` | — |
| `external_ref` | `Option<{"value_type":"string"}>` | — |

#### `mint_with_created_at`

`mint_with_created_at(minter: Address, voucher_id: u64, beneficiary_ref: BytesN<32>, provider: Address, service_code: u32, amount: i128, fee: i128, net: i128, created_at: u64) -> Result<(), ReceiptError>`

> Records a settled care episode with the time the voucher was funded.
>
> Identical to `mint`, and the function the voucher contract calls, so a
> receipt can say how long the money waited: `settled_at - created_at`.
> The duration is added to the provider's accumulator with checked
> arithmetic, which is what `provider_settlement_stats` reports as an
> average.
>
> `created_at` of zero means unknown and is accepted: the receipt is
> stored, and it is left out of the average instead of being counted as
> a zero-second settlement. A `created_at` after `settled_at` is treated
> the same way, so a clock that jumped backwards cannot corrupt a
> clinic's statistics. `mint` remains for callers that have no creation
> time to give.

| Parameter | Type | Description |
| --- | --- | --- |
| `minter` | `Address` | — |
| `voucher_id` | `u64` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `amount` | `i128` | — |
| `fee` | `i128` | — |
| `net` | `i128` | — |
| `created_at` | `u64` | — |

#### `name`

`name() -> String`

> Human-readable name shown by wallets and explorers.
>
> Read-only view, no signature required. Receipts are soulbound: there is
> no transfer function, so a receipt stays bound to the beneficiary
> reference it was minted against.

#### `propose_admin`

`propose_admin(admin: Address, new_admin: Address) -> Result<(), ReceiptError>`

> Nominates a new admin. Takes effect only once they accept.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_admin` | `Address` | — |

#### `propose_minter`

`propose_minter(admin: Address, new_minter: Address) -> Result<(), ReceiptError>`

> Nominates a new minter. Takes effect only once they accept.
>
> Two steps so a typo in the new address cannot let the wrong contract
> mint receipts, or stop receipts entirely. Proposing again replaces the
> earlier nominee. `minter` is normally a redeployed voucher contract.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_minter` | `Address` | — |

#### `provider_settlement_stats`

`provider_settlement_stats(provider: Address) -> ProviderStats`

> A clinic's full track record: receipts, money and how long payment
> took.
>
> `average_settlement_secs` is the mean of the real elapsed time between a
> voucher being funded and being settled, in seconds, over the receipts
> whose voucher creation time is known. Receipts written before that time
> was recorded are reported in `untimed_receipts` and excluded from the
> average: counting them as zero would claim instant settlement that
> nobody measured.
>
> Exact and read-only: no signature, no indexer. A provider with no
> receipts returns all zeros. Every entry read is TTL-extended.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |

#### `provider_stats`

`provider_stats(provider: Address) -> (u32, i128)`

> A clinic's on-chain track record: `(count, total_amount)`.
>
> The count is the receipts minted for this provider and the total is
> the sum of their amounts, in the same base units the receipts carry.
> Exact and read-only: no signature, no indexer. A provider with no
> receipts returns `(0, 0)`. Both entries are TTL-extended on read like
> every other persistent entry, so a clinic's record is not archived
> out from under it while it is being read.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |

#### `receipt_uri`

`receipt_uri(voucher_id: u64) -> String`

> Read-only, per-receipt URI for explorers and wallets.
>
> The URI is derived only from `voucher_id`. It contains no patient or
> beneficiary data \xe2\x80\x94 it is an opaque pointer to the receipt, not the
> care record itself. No signature required.

| Parameter | Type | Description |
| --- | --- | --- |
| `voucher_id` | `u64` | — |

#### `receipts_of_provider`

`receipts_of_provider(provider: Address, start: u32, limit: u32) -> Vec<Receipt>`

> A clinic's receipts in mint order, newest last.
>
> `start` is the index of the first receipt to return; `limit` is capped
> at `MAX_RECEIPTS_PAGE` so one read cannot exceed host limits. Page by
> calling again with `start += returned.len()`. A provider with no
> receipts returns an empty list, and one clinic's index never includes
> another clinic's receipts.

| Parameter | Type | Description |
| --- | --- | --- |
| `provider` | `Address` | — |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `symbol`

`symbol() -> String`

> Token-style symbol shown by wallets and explorers.
>
> Read-only view, no signature required. Receipts are soulbound.

#### `totals`

`totals() -> (u32, i128)`

> Protocol-wide settled receipt count and total amount.
>
> Both values are maintained on every successful mint with checked
> arithmetic. Reading them extends the contract instance TTL.

#### `upgrade`

`upgrade(admin: Address, new_wasm_hash: BytesN<32>) -> Result<(), ReceiptError>`

> Upgrades the contract's Wasm byte-code in place. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_wasm_hash` | `BytesN<32>` | — |

#### `version`

`version() -> String`

> Crate version this contract was built from, e.g. `"0.2.0"`.
>
> Lets integrators and the indexer tell deployments apart without
> comparing wasm hashes.

### Events

#### `admin_changed`

Struct `AdminChanged`; data format `map`.

> Emitted when the nominee accepts and becomes the new admin.

Topics: `admin_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_admin` | data | `Address` | — |

#### `admin_proposed`

Struct `AdminProposed`; data format `map`.

> Emitted when an admin nominates a successor. The nominee must call
> `accept_admin` to complete the handover.

Topics: `admin_proposed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `pending_admin` | data | `Address` | — |

#### `batch_receipts_issued`

Struct `BatchReceiptsIssued`; data format `map`.

> Summary event emitted once when `issue_receipts_batch` mints receipts for
> a group treatment session. Each minted receipt still emits `ReceiptMinted`
> so existing indexers continue working without changes.

Topics: `batch_receipts_issued`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `provider` | topic list | `Address` | — |
| `service_code` | data | `u32` | — |
| `count` | data | `u32` | — |
| `total_amount` | data | `i128` | — |

#### `initialized`

Struct `Initialized`; data format `map`.

> Typed contract events. Field names are part of the public interface:
> the indexer decodes these by name.

Topics: `initialized`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | data | `Address` | — |

#### `minter_changed`

Struct `MinterChanged`; data format `map`.

Topics: `minter_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `minter` | data | `Address` | — |

#### `minter_proposed`

Struct `MinterProposed`; data format `map`.

Topics: `minter_proposed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `pending_minter` | data | `Address` | — |

#### `receipt_corrected`

Struct `ReceiptCorrected`; data format `map`.

> A receipt issued in error was superseded by a correction. `voucher_id` is
> the original, now flagged `superseded_by`; `new_voucher_id` is the
> correction, which carries the right amounts and a `reason`.

Topics: `receipt_corrected`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `voucher_id` | topic list | `u64` | — |
| `new_voucher_id` | topic list | `u64` | — |
| `admin` | data | `Address` | — |
| `reason` | data | `String` | — |

#### `receipt_minted`

Struct `ReceiptMinted`; data format `map`.

Topics: `receipt_minted`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `beneficiary_ref` | topic list | `BytesN<32>` | — |
| `provider` | topic list | `Address` | — |
| `voucher_id` | data | `u64` | — |
| `service_code` | data | `u32` | — |
| `amount` | data | `i128` | — |
| `settled_at` | data | `u64` | — |

#### `upgraded`

Struct `Upgraded`; data format `map`.

> Emitted when a contract's WASM executable is upgraded in place.

Topics: `upgraded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_wasm_hash` | data | `BytesN<32>` | — |

### Errors

#### `ReceiptError`

| Code | Error | Description |
| --- | --- | --- |
| 1 | `AlreadyInitialized` | — |
| 2 | `NotInitialized` | — |
| 3 | `NotAuthorized` | — |
| 4 | `ReceiptNotFound` | — |
| 5 | `ReceiptExists` | — |
| 6 | `InvalidAmount` | — |
| 7 | `NoPendingAdmin` | — |
| 8 | `NoPendingMinter` | — |
| 9 | `MathOverflow` | A global or provider receipt count or total would have overflowed. Wrapping one would understate settled care, so the mint is refused. |
| 10 | `AmountSplitMismatch` | `fee + net` did not equal `amount`. A receipt whose split does not add up would tell a clinic's accounts something the voucher never paid, so the mint is refused instead of storing it. |
| 11 | `BatchTooLarge` | A `bump` batch exceeded `MAX_RECEIPTS_PER_BUMP`. One call is capped so it cannot exceed the host's resource limits; split the ids and retry. |
| 12 | `AlreadyCorrected` | This receipt has already been superseded by a correction; it cannot be corrected a second time. Correct the receipt that superseded it. |
| 13 | `InvalidCorrection` | A correction must name a different voucher id than the receipt it corrects; re-using the original id would overwrite the audit trail. |

### Types

#### `BatchReceiptItem`

Struct.

> One patient receipt inside an `issue_receipts_batch` group-treatment call.
>
> `provider` and `service_code` are shared across the session at the batch
> level; each item supplies the voucher id, opaque beneficiary reference, and
> settlement split.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `fee` | `i128` | — |
| `net` | `i128` | — |
| `voucher_id` | `u64` | — |

#### `ContractContext`

Struct.

> Authorization context of a single contract call.
>
> This struct corresponds to a `require_auth_for_args` call for an address
> from `contract` function with `fn_name` name and `args` arguments.

| Field | Type | Description |
| --- | --- | --- |
| `args` | `Vec<Val>` | — |
| `contract` | `Address` | — |
| `fn_name` | `Symbol` | — |

#### `ContractExecutableRef`

Struct.

> Executable referenced via a persistent storage entry owned by a contract,
> either this contract or another contract.
>
> The persistent storage entry owned by the `owner` has the `tag` as its key.

| Field | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `tag` | `String` | — |

#### `CreateContractHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.

| Field | Type | Description |
| --- | --- | --- |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `CreateContractWithConstructorHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.
> This is the same as `CreateContractHostFnContext`, but also has
> contract constructor arguments.

| Field | Type | Description |
| --- | --- | --- |
| `constructor_args` | `Vec<Val>` | — |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `ProviderStats`

Struct.

> What `provider_settlement_stats` reports for one clinic.

| Field | Type | Description |
| --- | --- | --- |
| `average_settlement_secs` | `u64` | Mean elapsed time from voucher funding to settlement, in seconds. Only receipts whose creation time is known are counted. `0` when there are none: read `timed_receipts` to tell "no measured receipts" from "measured, and they settled instantly". |
| `timed_receipts` | `u32` | How many receipts the average is built from. Always at most `total_receipts`: receipts written before creation times were recorded are excluded, never counted as zero seconds. |
| `total_receipts` | `u32` | Receipts minted for this provider. |
| `total_settled_amount` | `i128` | Sum of their gross amounts, in the settlement token's smallest unit. |
| `untimed_receipts` | `u32` | Receipts whose creation time is unknown and which are therefore left out of the average. `total_receipts - timed_receipts`. |

#### `Receipt`

Struct.

> A settled care episode.
>
> `beneficiary_ref` is an opaque 32-byte reference supplied by the client.
> It is a salted hash of an off-chain patient identifier: the protocol can
> verify two receipts belong to the same person, and can verify nothing
> else about them.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | The gross amount the voucher was worth when it settled. |
| `beneficiary_ref` | `BytesN<32>` | — |
| `created_at` | `u64` | Ledger time the voucher was funded, copied from the voucher at settlement. `settled_at - created_at` is the real elapsed time from funding to settlement, which is what a clinic's average settlement time is built from. Zero means the voucher's creation time was not recorded: the receipt was minted by a deployment that predates this field, or by a voucher contract that predates `mint_with_created_at`. Such a receipt is left out of the average rather than counted as settling instantly. |
| `fee` | `i128` | The protocol fee taken from `amount` at settlement, in the same base units. Zero on receipts minted before the fee was recorded, which were written before the protocol recorded the split at all. |
| `net` | `i128` | `amount - fee`: what the clinic actually received. A clinic's accounts read this rather than having to pair a receipt with a settlement event. On a receipt minted before the fee was recorded it is `amount`, the only amount that receipt knows. Always `net + fee == amount`. |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `settled_at` | `u64` | — |
| `superseded_by` | `Option<{"value_type":"u64"}>` | Set once this receipt has been corrected: the voucher id of the receipt that supersedes it. `None` on every receipt not corrected. A superseded receipt is kept, never deleted, so the audit trail is complete; callers that want the current figures follow this link. |
| `voucher_id` | `u64` | — |

#### `SettlementDuration`

Struct.

> A provider's settlement-duration accumulator.
>
> Stored as a sum and a count rather than a running average, so integer
> division happens once, on read, and no rounding error accumulates.

| Field | Type | Description |
| --- | --- | --- |
| `counted` | `u32` | How many receipts that sum covers. |
| `total_secs` | `i128` | Sum of `settled_at - created_at` over receipts whose creation time is known, in seconds. |

#### `StoredReceipt`

Struct.

> How a receipt is laid out in storage.
>
> `Receipt` is a named struct, which the host encodes as an XDR map: every
> field is stored with its name as a symbol key, so nine field names ride
> along in every receipt entry and are paid for in rent for its whole life.
> This tuple struct is encoded as an XDR vec \xe2\x80\x94 values only, in order.
>
> Field order is part of the storage format: never reorder, only append.
>
> Not in the contract spec: it is `pub(crate)` and never crosses the
> contract boundary, which is what soroban-sdk 29 keys the spec off.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `u64` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `i128` | — |
| `6` | `i128` | — |
| `7` | `u64` | — |
| `8` | `u64` | — |

#### `StoredReceiptV1`

Struct.

> The named layout every receipt minted before `fee` and `net` were recorded
> was written with.
>
> Kept only so a receipt written by an older deployment still decodes. New
> writes always use `StoredReceipt`; a read falls back to this and reports
> `fee = 0` and `net = amount`, meaning the split was never recorded on that
> receipt. The invariant `net + fee == amount` still holds for it.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | — |
| `beneficiary_ref` | `BytesN<32>` | — |
| `provider` | `Address` | — |
| `service_code` | `u32` | — |
| `settled_at` | `u64` | — |
| `voucher_id` | `u64` | — |

#### `StoredReceiptV2`

Struct.

> The positional layout written before the voucher's creation time was
> recorded.
>
> A receipt decoded from this layout reports `created_at = 0`, which means
> "the settlement duration is unknown". It is left out of the average
> rather than counted as zero, and is rewritten in the current layout the
> first time it is read.

| Field | Type | Description |
| --- | --- | --- |
| `0` | `u64` | — |
| `1` | `BytesN<32>` | — |
| `2` | `Address` | — |
| `3` | `u32` | — |
| `4` | `i128` | — |
| `5` | `i128` | — |
| `6` | `i128` | — |
| `7` | `u64` | — |

#### `SubContractInvocation`

Struct.

> Value of contract node in InvokerContractAuthEntry tree.

| Field | Type | Description |
| --- | --- | --- |
| `context` | `ContractContext` | — |
| `sub_invocations` | `Vec<InvokerContractAuthEntry>` | — |

#### `Context`

Union.

> Context of a single authorized call performed by an address.
>
> Custom account contracts that implement `__check_auth` special function
> receive a list of `Context` values corresponding to all the calls that
> need to be authorized.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(ContractContext)` | Contract invocation. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Contract that has a constructor with no arguments is created. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Contract that has a constructor with 1 or more arguments is created. |

#### `ContractExecutable`

Union.

> Contract executable used for creating a new contract and used in
> `CreateContractHostFnContext`.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | Executable specified by the contract instance as a specific Wasm contract code entry identified by its Wasm sha256 hash. |
| `ExternalRef` | `(ContractExecutableRef)` | Executable reference via a persistent storage entry owned by this contract or another contract. |

#### `DataKey`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Admin` | `()` | — |
| `Minter` | `()` | The voucher contract, the only address permitted to mint. |
| `Receipt` | `(u64)` | — |
| `Count` | `(BytesN<32>)` | Running count of settled episodes per beneficiary reference. |
| `PendingAdmin` | `()` | Address nominated by `propose_admin`, awaiting `accept_admin`. |
| `PendingMinter` | `()` | Address nominated by `propose_minter`, awaiting `accept_minter`. |
| `ProviderCount` | `(Address)` | Number of receipts minted for a provider: the provider index length. |
| `ProviderReceipt` | `(Address, u32)` | A provider's receipt ids in mint order: `(provider, index) -> voucher_id`. |
| `ProviderTotal` | `(Address)` | Running total of the amounts of a provider's receipts: the money side of the clinic's on-chain track record, read by `provider_stats`. |
| `TotalCount` | `()` | Global number of receipts minted. |
| `TotalAmount` | `()` | Global total amount paid for settled care. |
| `ProviderDuration` | `(Address)` | A provider's settlement-duration sum and count, for `provider_settlement_stats`. |
| `StorageVersion` | `()` | Contract storage layout version for upgrades. |

#### `Executable`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | — |
| `StellarAsset` | `()` | — |
| `Account` | `()` | — |

#### `InvokerContractAuthEntry`

Union.

> A node in the tree of authorizations performed on behalf of the current
> contract as invoker of the contracts deeper in the call stack.
>
> This is used as an argument of `authorize_as_current_contract` host function.
>
> This tree corresponds `require_auth[_for_args]` calls on behalf of the
> current contract.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(SubContractInvocation)` | Invoke a contract. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Create a contract passing 0 arguments to constructor. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Create a contract passing 0 or more arguments to constructor. |

---

## sponsor

32 functions, 2 error enums, 15 events, 23 custom types.

### Functions

#### `accept_admin`

`accept_admin(new_admin: Address) -> Result<(), SponsorError>`

> The nominated address accepts and becomes admin.

| Parameter | Type | Description |
| --- | --- | --- |
| `new_admin` | `Address` | — |

#### `available_budget`

`available_budget(sponsor: Address) -> Result<i128, SponsorError>`

> The sponsor's unused budget: what it can still match with, or
> withdraw.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `budget_summary`

`budget_summary() -> Result<(i128, i128), SponsorError>`

> Read-only solvency check: `(available_budget, token_balance)`.
>
> `available_budget` is every sponsor's unused budget added together.
> `token_balance` is this contract's actual balance of the settlement
> token. The two are equal when the accounting is right; a balance that
> is larger means a matching voucher was refunded and the books have
> not been reconciled yet.
>
> No authorisation: anyone may run the check.

#### `cancel_commitment`

`cancel_commitment(sponsor: Address, commitment_id: u64) -> Result<(), SponsorError>`

> Cancels a commitment and returns everything it still has reserved to
> the sponsor's available budget. Sponsor only.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `commitment_id` | `u64` | — |

#### `commitment_ledger`

`commitment_ledger(sponsor: Address, start: u32, limit: u32) -> Result<Vec<CommitmentEntry>, SponsorError>`

> A sponsor's commitment ledger, oldest first, paged by `start` and
> `limit`.
>
> `limit` is capped at `MAX_LEDGER_PAGE` so one read cannot exceed the
> host's limits. Page by calling again with `start += returned.len()`.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `commitments_of`

`commitments_of(sponsor: Address) -> Result<Vec<u64>, SponsorError>`

> A sponsor's commitment ids, in creation order. Bounded to
> `MAX_COMMITMENTS_PER_SPONSOR`.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `create_commitment`

`create_commitment(sponsor: Address, amount_per_epoch: i128, start_at: u64, end_at: u64) -> Result<u64, SponsorError>`

> Creates a recurring commitment and reserves its whole schedule up
> front.
>
> The sponsor reserves `amount_per_epoch * epochs` from its available
> budget, where `epochs` is how many epochs fit between `start_at` and
> `end_at`. Reserved money is not matchable and not withdrawable until
> `process_commitment` releases each epoch, so a commitment can never
> spend money twice.
>
> **Nothing runs on a schedule.** Soroban contracts do not execute by
> themselves: an external caller must invoke `process_commitment` after
> each epoch boundary. It is permissionless and idempotent, so anyone can
> call it as often as needed.
>
> Errors:
>
> - `RulesNotSet` \xe2\x80\x94 the sponsor has no matching rules yet.
> - `InvalidAmount` \xe2\x80\x94 `amount_per_epoch` is not positive.
> - `InvalidSchedule` \xe2\x80\x94 the span is in the past, empty, too long, or
> covers more than `MAX_COMMITMENT_EPOCHS` epochs.
> - `BudgetExhausted` \xe2\x80\x94 the reservation is larger than the unused budget.
> - `TooManyCommitments` \xe2\x80\x94 the sponsor already holds
> `MAX_COMMITMENTS_PER_SPONSOR`.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `amount_per_epoch` | `i128` | — |
| `start_at` | `u64` | — |
| `end_at` | `u64` | — |

#### `current_epoch`

`current_epoch() -> Result<u32, SponsorError>`

> The epoch the current ledger time falls in.
>
> The leaderboard and the recurring commitments both use this index.

#### `deposit`

`deposit(sponsor: Address, amount: i128) -> Result<(), SponsorError>`

> Adds to a sponsor's budget.
>
> The money moves from the sponsor's own account under the sponsor's own
> signature, into this contract, which holds it on the sponsor's
> behalf until it is matched or withdrawn.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `amount` | `i128` | — |

#### `epoch_stats`

`epoch_stats(epoch: u32, sponsor: Address) -> Result<EpochStats, SponsorError>`

> One sponsor's leaderboard row for one epoch, without ranking it.
>
> A sponsor that matched nothing in the epoch reads as zeros.

| Parameter | Type | Description |
| --- | --- | --- |
| `epoch` | `u32` | — |
| `sponsor` | `Address` | — |

#### `get_commitment`

`get_commitment(commitment_id: u64) -> Result<Option<{"value_type":{"udt":{"name":"Commitment"}}}>, SponsorError>`

> One commitment, if it exists.

| Parameter | Type | Description |
| --- | --- | --- |
| `commitment_id` | `u64` | — |

#### `get_config`

`get_config() -> Result<Config, SponsorError>`

#### `get_epoch_config`

`get_epoch_config() -> Result<EpochConfig, SponsorError>`

> The epoch length and start the desk uses.

#### `get_geo_rules`

`get_geo_rules(sponsor: Address) -> Result<Option<{"value_type":{"udt":{"name":"GeoRules"}}}>, SponsorError>`

> The geographic targets a sponsor set, if any.
>
> `None` means the sponsor never set any, so matching is by country only.
> An empty list means the restriction was deliberately cleared.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `get_match`

`get_match(original_voucher_id: u64) -> Result<Option<{"value_type":{"udt":{"name":"MatchRecord"}}}>, SponsorError>`

> The match a voucher received, if any.

| Parameter | Type | Description |
| --- | --- | --- |
| `original_voucher_id` | `u64` | — |

#### `get_match_of`

`get_match_of(matched_voucher_id: u64) -> Result<Option<{"value_type":{"udt":{"name":"MatchRecord"}}}>, SponsorError>`

> The match a matching voucher belongs to, if any.

| Parameter | Type | Description |
| --- | --- | --- |
| `matched_voucher_id` | `u64` | — |

#### `get_pending_admin`

`get_pending_admin() -> Option<{"value_type":"address"}>`

#### `get_rules`

`get_rules(sponsor: Address) -> Result<Option<{"value_type":{"udt":{"name":"Rules"}}}>, SponsorError>`

> The rules a sponsor set, if any.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `get_sponsor`

`get_sponsor(sponsor: Address) -> Result<SponsorAccount, SponsorError>`

> One sponsor's budget and rules.
>
> A sponsor that has never used the desk reads as an empty account
> rather than an error: it simply has no budget and no rules yet.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `initialize`

`initialize(admin: Address, registry: Address, voucher: Address, token: Address) -> Result<(), SponsorError>`

> Sets the addresses this contract works with and its admin. Callable
> exactly once.
>
> The voucher and registry contracts must already exist and be
> initialised: this contract reads prices and countries from the
> registry and creates vouchers in the voucher contract.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `registry` | `Address` | — |
| `voucher` | `Address` | — |
| `token` | `Address` | — |

#### `leaderboard`

`leaderboard(epoch: u32, start: u32, limit: u32) -> Result<Vec<SponsorRank>, SponsorError>`

> The leaderboard for one epoch, best first.
>
> Ranked by matched amount (descending), then by distinct beneficiaries
> served (descending). Ties keep the order they first entered the epoch's
> ranking, which is their first match of the epoch, so the order is
> deterministic. `limit` is capped at `MAX_LEADERBOARD_PAGE`.
>
> Only sponsors seen in this epoch appear; a finished epoch keeps its
> ranking, so last week's leaderboard stays readable.

| Parameter | Type | Description |
| --- | --- | --- |
| `epoch` | `u32` | — |
| `start` | `u32` | — |
| `limit` | `u32` | — |

#### `match_voucher`

`match_voucher(sponsor: Address, voucher_id: u64) -> Result<u64, SponsorError>`

> Matches a voucher: the sponsor's budget pays for a second voucher
> for the same care.
>
> The matching voucher is created by the voucher contract and funded by
> this contract, so it is escrowed, claimed, attested and settled like
> any other. It carries the same beneficiary, the same clinic and the
> same service as the voucher that was matched, and it expires with it.
>
> The two are linked both ways: `get_match` takes the voucher that was
> matched, `get_match_of` takes the matching voucher.
>
> Errors:
>
> - `RulesNotSet` \xe2\x80\x94 the sponsor has not set any rules.
> - `VoucherNotFound` \xe2\x80\x94 there is no such voucher.
> - `VoucherNotFunded` \xe2\x80\x94 the voucher is not `Funded`.
> - `VoucherExpired` \xe2\x80\x94 the voucher has expired.
> - `AlreadyMatched` \xe2\x80\x94 the voucher has already been matched.
> - `SelfMatchNotAllowed` \xe2\x80\x94 the sponsor funded the voucher itself, or
> this contract did.
> - `CountryNotEligible`, `ServiceNotEligible` \xe2\x80\x94 the clinic or the
> service is outside the sponsor's rules.
> - `VoucherTooNew`, `VoucherTooSmall` \xe2\x80\x94 the voucher is outside t

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `voucher_id` | `u64` | — |

#### `process_commitment`

`process_commitment(commitment_id: u64) -> Result<u32, SponsorError>`

> Releases every epoch of a commitment that has already begun.
>
> Permissionless and idempotent: each epoch is released once, and a
> second call in the same epoch releases nothing. At most
> `MAX_EPOCHS_PER_PROCESS` epochs are released per call, so a commitment
> that fell behind is caught up over several calls instead of one.
> Returns how many epochs this call released.
>
> **A caller has to invoke this.** Soroban has no scheduled execution;
> a keeper or the app calls it after each epoch boundary.

| Parameter | Type | Description |
| --- | --- | --- |
| `commitment_id` | `u64` | — |

#### `propose_admin`

`propose_admin(admin: Address, new_admin: Address) -> Result<(), SponsorError>`

> Nominates a new admin. The nominee has to accept before the role
> moves, so a typo cannot hand it to an address nobody controls.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_admin` | `Address` | — |

#### `reclaim_expired_budget`

`reclaim_expired_budget(sponsor: Address) -> Result<i128, SponsorError>`

> Lets a sponsor pull back whatever of its budget is still unmatched
> once its configured campaign expiry (`rules.ends_at`) has passed.
>
> This is `withdraw` narrowed to a single, auditable sweep for a
> finished campaign: it always reclaims everything currently unmatched
> (the books are brought up to date first, exactly as `withdraw`
> does) and publishes a dedicated `budget_reclaimed` event so the
> indexer can tell a campaign wind-down from an ordinary withdrawal.
> Money already committed to an open or settled match is untouched \xe2\x80\x94
> `available_of` never counts it, so a match made before the expiry
> keeps its escrow regardless of what happens to the rest of the
> sponsor's budget.
>
> Errors:
>
> - `NoExpiryConfigured` \xe2\x80\x94 the sponsor has not set `rules.ends_at`
> (it reads `0`, the default for a sponsor with no rules or with
> rules that never set an end).
> - `CampaignNotExpired` \xe2\x80\x94 `ends_at` has not passed yet.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `reconcile_sponsor`

`reconcile_sponsor(sponsor: Address) -> Result<(), SponsorError>`

> Brings a sponsor's books up to date with the matching vouchers that
> have since settled or been refunded.
>
> A settled match is money that became care: it stays spent. A refunded
> match is money that came back: it is available again. The desk cannot
> see a refund happen, so it checks the matching vouchers themselves.
>
> Permissionless: anyone may call it, and `match_voucher` and
> `withdraw` call it for the sponsor they are acting for.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `reserved_budget`

`reserved_budget(sponsor: Address) -> Result<i128, SponsorError>`

> Money set aside for a sponsor's commitments: not matchable and not
> withdrawable until the epoch that releases it.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |

#### `set_epoch_config`

`set_epoch_config(admin: Address, epoch_secs: u64, epoch_start: u64) -> Result<(), SponsorError>`

> Sets the length of one sponsorship epoch and when the first began.
>
> One definition, used by recurring commitments and by the leaderboard.
> Changing it does not move money: a commitment records the epoch index
> it starts at, and `process_commitment` keeps releasing the epochs it
> has left. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `epoch_secs` | `u64` | — |
| `epoch_start` | `u64` | — |

#### `set_geo_rules`

`set_geo_rules(sponsor: Address, rules: GeoRules) -> Result<(), SponsorError>`

> Sets the places a sponsor will match care in, down to a subdivision.
>
> Stored apart from `Rules`, so a sponsor whose rules were written before
> region targeting existed keeps working: no `GeoRules` means "match by
> country, as before". An empty list clears the geographic restriction.
>
> Each target is an ISO 3166-1 country code and either an ISO 3166-2
> subdivision code (`"LA"` for `NG-LA`) or an empty string for the whole
> country. A clinic qualifies when any target matches; a clinic that has
> not declared a region never matches a region-specific target.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `rules` | `GeoRules` | — |

#### `set_paused`

`set_paused(admin: Address, paused: bool) -> Result<(), SponsorError>`

> Pauses or unpauses the desk. While paused, deposits and matches are
> rejected for everyone. Withdrawals keep working: pausing stops money
> going out, it does not trap money already here.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `paused` | `bool` | — |

#### `set_rules`

`set_rules(sponsor: Address, rules: Rules) -> Result<(), SponsorError>`

> Sets the rules the desk applies to this sponsor's matches.
>
> The rules are the sponsor's own. They can be changed at any time; a
> match already made keeps the rules it was made under.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `rules` | `Rules` | — |

#### `version`

`version() -> String`

> Crate version this contract was built from, e.g. `"0.2.0"`.
>
> Lets integrators and the indexer tell deployments apart without
> comparing wasm hashes.

#### `withdraw`

`withdraw(sponsor: Address, amount: i128) -> Result<(), SponsorError>`

> Gives the sponsor back money it has not matched.
>
> Only the unused budget can be withdrawn: money that is escrowed in a
> matching voucher is not the sponsor's to take back while the care
> could still be delivered.

| Parameter | Type | Description |
| --- | --- | --- |
| `sponsor` | `Address` | — |
| `amount` | `i128` | — |

### Events

#### `admin_changed`

Struct `AdminChanged`; data format `map`.

> Emitted when the nominee accepts and becomes the new admin.

Topics: `admin_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `new_admin` | data | `Address` | — |

#### `admin_proposed`

Struct `AdminProposed`; data format `map`.

> Emitted when an admin nominates a successor. The nominee must call
> `accept_admin` to complete the handover.

Topics: `admin_proposed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `pending_admin` | data | `Address` | — |

#### `budget_deposited`

Struct `BudgetDeposited`; data format `map`.

Topics: `budget_deposited`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `amount` | data | `i128` | What was deposited. |
| `available` | data | `i128` | The sponsor's unused budget after the deposit. |

#### `budget_reclaimed`

Struct `BudgetReclaimed`; data format `map`.

Topics: `budget_reclaimed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `amount` | data | `i128` | What was reclaimed. Only ever the sponsor's unmatched budget; money committed to an open or settled match is never included. |
| `available` | data | `i128` | The sponsor's unused budget after the reclaim. Always zero: the call reclaims everything unmatched at once. |

#### `budget_withdrawn`

Struct `BudgetWithdrawn`; data format `map`.

Topics: `budget_withdrawn`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `amount` | data | `i128` | What was withdrawn. |
| `available` | data | `i128` | The sponsor's unused budget after the withdrawal. |

#### `commitment_cancelled`

Struct `CommitmentCancelled`; data format `map`.

Topics: `commitment_cancelled`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `commitment_id` | topic list | `u64` | — |
| `released` | data | `i128` | What came back to the sponsor's available budget. |

#### `commitment_completed`

Struct `CommitmentCompleted`; data format `map`.

Topics: `commitment_completed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `commitment_id` | topic list | `u64` | — |
| `epochs` | data | `u32` | How many epochs were released in total. |

#### `commitment_created`

Struct `CommitmentCreated`; data format `map`.

Topics: `commitment_created`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `commitment_id` | topic list | `u64` | — |
| `amount_per_epoch` | data | `i128` | What each epoch releases into the matching budget. |
| `epochs` | data | `u32` | How many epochs the commitment covers. |
| `reserved` | data | `i128` | Everything reserved up front, in the same base units. |
| `start_at` | data | `u64` | — |
| `end_at` | data | `u64` | — |

#### `commitment_epoch_released`

Struct `CommitmentEpochReleased`; data format `map`.

Topics: `commitment_epoch_released`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `commitment_id` | topic list | `u64` | — |
| `epoch` | data | `u32` | The epoch whose share was released. |
| `amount` | data | `i128` | What was released into the matching budget. |
| `reserved` | data | `i128` | What is still reserved for later epochs. |

#### `epoch_config_set`

Struct `EpochConfigSet`; data format `map`.

Topics: `epoch_config_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | topic list | `Address` | — |
| `epoch_secs` | data | `u64` | Length of one epoch, in seconds. |
| `epoch_start` | data | `u64` | Ledger time epoch 0 began at. |

#### `geo_rules_set`

Struct `GeoRulesSet`; data format `map`.

Topics: `geo_rules_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `targets` | data | `u32` | How many `(country, region)` targets the sponsor now has. |
| `eligible_regions` | data | `Vec<RegionTarget>` | The targets themselves, so an indexer can answer "who targets Lagos?" without reading storage. |

#### `initialized`

Struct `Initialized`; data format `map`.

Topics: `initialized`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `admin` | data | `Address` | — |

#### `match_created`

Struct `MatchCreated`; data format `map`.

Topics: `match_created`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `original_voucher_id` | topic list | `u64` | — |
| `matched_voucher_id` | data | `u64` | The matching voucher this contract funded. |
| `provider` | data | `Address` | The clinic the care goes to. |
| `service_code` | data | `u32` | The service the care is for. |
| `amount` | data | `i128` | What the match cost the sponsor. |
| `matched_at` | data | `u64` | When the match was made. |

#### `match_refunded`

Struct `MatchRefunded`; data format `map`.

Topics: `match_refunded`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `matched_voucher_id` | data | `u64` | The matching voucher that was refunded. |
| `amount` | data | `i128` | What came back to the sponsor's budget. |

#### `match_settled`

Struct `MatchSettled`; data format `map`.

Topics: `match_settled`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `matched_voucher_id` | data | `u64` | The matching voucher that was settled. |
| `amount` | data | `i128` | What the sponsor's budget was spent on. |

#### `rules_set`

Struct `RulesSet`; data format `map`.

Topics: `rules_set`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `sponsor` | topic list | `Address` | — |
| `match_bps` | data | `u32` | The match ratio, in basis points. |
| `cap_per_voucher` | data | `i128` | The most the sponsor will add for one voucher. |
| `min_voucher_amount` | data | `i128` | The least a voucher may be worth to qualify. |
| `min_voucher_age_secs` | data | `u64` | How long a voucher must have been funded before it qualifies. |
| `starts_at` | data | `u64` | The campaign start time, in ledger seconds since the epoch. |
| `ends_at` | data | `u64` | The campaign end time, in ledger seconds since the epoch. |
| `max_match_share_bps` | data | `u32` | The most a match may be, as a share of the matched voucher's own amount, in basis points. `0` means no percentage cap. |

### Errors

#### `SponsorError`

| Code | Error | Description |
| --- | --- | --- |
| 1 | `AlreadyInitialized` | — |
| 2 | `NotInitialized` | — |
| 3 | `NotAuthorized` | — |
| 4 | `InvalidAmount` | The amount deposited or withdrawn was not positive. |
| 5 | `InvalidRules` | The rules are outside what the desk will accept. |
| 6 | `RulesNotSet` | The sponsor has not set any rules yet, so nothing is eligible. |
| 7 | `VoucherNotFound` | The voucher does not exist in the voucher contract. |
| 8 | `VoucherNotFunded` | The voucher is not `Funded`, so it cannot be matched. |
| 9 | `VoucherExpired` | The voucher has expired. |
| 10 | `AlreadyMatched` | The voucher has already been matched. |
| 11 | `SelfMatchNotAllowed` | The sponsor tried to match a voucher it funded itself, or one this contract funded. |
| 12 | `CountryNotEligible` | The clinic is not registered in one of the sponsor's countries. |
| 13 | `ServiceNotEligible` | The service is not one the sponsor matches. |
| 14 | `VoucherTooNew` | The voucher was funded too recently to qualify. |
| 15 | `VoucherTooSmall` | The voucher is worth less than the sponsor's minimum. |
| 16 | `MatchBelowPrice` | The match works out below the service price, and a voucher cannot be funded below the price of the care it pays for. |
| 17 | `BudgetExhausted` | The sponsor's budget cannot cover this match. |
| 18 | `WithdrawExceedsBudget` | The withdrawal is larger than the sponsor's unused budget. |
| 19 | `TooManyOpenMatches` | The sponsor already has as many open matches as the desk allows. |
| 20 | `Paused` | The desk is paused; deposits and matches are rejected. |
| 21 | `VoucherCallFailed` | The voucher contract refused the matching voucher. |
| 22 | `ProviderNotEligible` | The clinic is not active in the registry, so it cannot be paid. |
| 23 | `ServiceUnavailable` | The clinic has paused this service, so it cannot be funded. |
| 24 | `MatchTooSmall` | The match works out to nothing, because the ratio is small and the voucher is small. |
| 25 | `MathOverflow` | A counter would have to exceed the largest amount the token can represent. |
| 26 | `CapExceeded` | The sponsor has exceeded the per-provider cap set in rules. |
| 27 | `NoPendingAdmin` | There is no admin nomination waiting to be accepted. |
| 28 | `RegionNotEligible` | The clinic does not operate in one of the sponsor's target regions, or it has not declared a region at all. |
| 29 | `InvalidGeoRules` | The geographic targets are outside what the desk accepts, or there are more of them than it will store. |
| 30 | `InvalidEpochConfig` | The epoch length is zero, or longer than the desk allows. |
| 31 | `CommitmentNotFound` | There is no such commitment. |
| 32 | `InvalidSchedule` | The commitment schedule is invalid: a start in the past, an end before the start, or a span outside the limits. |
| 33 | `CommitmentNotActive` | The commitment is cancelled or finished, so it cannot do that. |
| 34 | `TooManyCommitments` | The sponsor has as many commitments as one account may hold. |

#### `VoucherError`

> The voucher contract's error codes, mirrored so this contract can read
> the result of a cross-contract call without sharing types with it.
>
> The voucher contract is a separate deployment with its own numbering.
> Only the codes a sponsorship can run into are listed; anything else comes
> back as `VoucherCallFailed`.

| Code | Error | Description |
| --- | --- | --- |
| 5 | `ProviderNotActive` | `ProviderNotActive` in the voucher contract. |
| 6 | `ServiceNotOffered` | `ServiceNotOffered` in the voucher contract. |
| 7 | `AmountBelowPrice` | `AmountBelowPrice` in the voucher contract. |
| 18 | `ServiceUnavailable` | `ServiceUnavailable` in the voucher contract. |

### Types

#### `Commitment`

Struct.

> A recurring commitment: a sponsor reserves money up front and the desk
> releases one epoch's worth into its matching budget each epoch.
>
> Soroban contracts do not run on a schedule. A commitment is a reservation
> plus an explicit, permissionless `process_commitment` call that releases
> the epochs that have already begun; nothing here executes by itself.

| Field | Type | Description |
| --- | --- | --- |
| `amount_per_epoch` | `i128` | What each epoch releases into the sponsor's matching budget. |
| `cancelled` | `bool` | Set once the sponsor cancels; the rest of the reservation was released. |
| `completed` | `bool` | Set once every epoch has been released. |
| `created_at` | `u64` | When the commitment was created. |
| `end_at` | `u64` | Ledger time the commitment ends, in seconds since the Unix epoch. Always after `start_at`. |
| `epochs` | `u32` | How many epochs the commitment covers. |
| `id` | `u64` | Commitment id, unique per desk. |
| `next_epoch` | `u32` | The next epoch that has not been released yet. |
| `reserved` | `i128` | Money still reserved for epochs that have not been released. |
| `sponsor` | `Address` | The sponsor whose budget is reserved. |
| `start_at` | `u64` | Ledger time the commitment starts, in seconds since the Unix epoch. |
| `start_epoch` | `u32` | The epoch this commitment's first release belongs to. |

#### `CommitmentEntry`

Struct.

> One entry in a sponsor's commitment ledger.
>
> Entries are append-only and record every meaningful move of reserved
> money: the reservation, each epoch release, a cancellation and the final
> completion.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | — |
| `at` | `u64` | Ledger time the entry was written. |
| `commitment_id` | `u64` | — |
| `epoch` | `u32` | The epoch the entry is about; 0 for a reservation or cancellation. |
| `kind` | `u32` | Entry kind: 0 created, 1 epoch released, 2 cancelled, 3 completed. |
| `sponsor` | `Address` | — |

#### `Config`

Struct.

> Addresses and switches this contract works with.

| Field | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | Address allowed to pause the desk and to hand the role on. |
| `paused` | `bool` | While true, deposits and matches are rejected for everyone. The admin can still withdraw: pausing stops money going out, it does not trap money already here. |
| `registry` | `Address` | The provider registry: service prices, service availability and the country a clinic is registered in. |
| `token` | `Address` | The settlement token both contracts move. |
| `voucher` | `Address` | The voucher contract that escrows the money and runs the care lifecycle. A matching voucher is an ordinary voucher, funded by this contract. |

#### `ContractContext`

Struct.

> Authorization context of a single contract call.
>
> This struct corresponds to a `require_auth_for_args` call for an address
> from `contract` function with `fn_name` name and `args` arguments.

| Field | Type | Description |
| --- | --- | --- |
| `args` | `Vec<Val>` | — |
| `contract` | `Address` | — |
| `fn_name` | `Symbol` | — |

#### `ContractExecutableRef`

Struct.

> Executable referenced via a persistent storage entry owned by a contract,
> either this contract or another contract.
>
> The persistent storage entry owned by the `owner` has the `tag` as its key.

| Field | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `tag` | `String` | — |

#### `CreateContractHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.

| Field | Type | Description |
| --- | --- | --- |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `CreateContractWithConstructorHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.
> This is the same as `CreateContractHostFnContext`, but also has
> contract constructor arguments.

| Field | Type | Description |
| --- | --- | --- |
| `constructor_args` | `Vec<Val>` | — |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `EpochConfig`

Struct.

> The length of one sponsorship epoch, and when the first one began.
>
> One definition, used by recurring commitments and by the leaderboard, so
> "this epoch" means the same thing in both.

| Field | Type | Description |
| --- | --- | --- |
| `epoch_secs` | `u64` | Length of one epoch in seconds. Never zero. |
| `epoch_start` | `u64` | Ledger time at which epoch 0 began, in seconds since the Unix epoch. |

#### `EpochStats`

Struct.

> What one sponsor matched in one epoch.

| Field | Type | Description |
| --- | --- | --- |
| `beneficiaries` | `u32` | Distinct beneficiary references the sponsor matched for in the epoch. |
| `matched` | `i128` | Total matched amount in the epoch, in the settlement token's smallest unit. |

#### `GeoRules`

Struct.

> Geographic targeting stored apart from `Rules`.
>
> Kept in its own entry so sponsors whose rules were written before region
> targeting existed keep decoding: their entry is simply absent, and a
> sponsor with no `GeoRules` matches by country only, exactly as before.

| Field | Type | Description |
| --- | --- | --- |
| `eligible_regions` | `Vec<RegionTarget>` | Places the matched clinic may operate in. Empty means no geographic restriction beyond `Rules.eligible_countries`. A clinic qualifies when any target matches: the same country and either the target names the whole country (empty `region`) or the clinic's declared region equals `region`. A clinic that has not declared a region never matches a region-specific target. |

#### `MatchRecord`

Struct.

> A match, and the voucher it produced.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | What the match cost the sponsor. |
| `matched_at` | `u64` | When the match was made. |
| `matched_voucher_id` | `u64` | The matching voucher this contract funded. |
| `original_voucher_id` | `u64` | The voucher that was matched. |
| `provider` | `Address` | The clinic the care goes to. |
| `service_code` | `u32` | The service the care is for. |
| `sponsor` | `Address` | The sponsor whose budget paid for it. |

#### `OpenMatch`

Struct.

> A match the sponsor has made whose matching voucher is still open.
>
> The desk keeps these so it can tell, later, whether the money went to
> the clinic or came back.

| Field | Type | Description |
| --- | --- | --- |
| `amount` | `i128` | What the match cost the sponsor. |
| `matched_voucher_id` | `u64` | The id of the matching voucher this contract funded. |

#### `RegionTarget`

Struct.

> One geographic target: a country and, optionally, a subdivision inside
> it.
>
> `country` is an ISO 3166-1 alpha-2 code (`"NG"`). `region` is the ISO
> 3166-2 subdivision code without the country prefix (`"LA"` for Lagos,
> `NG-LA`). An empty `region` targets the whole country.

| Field | Type | Description |
| --- | --- | --- |
| `country` | `String` | — |
| `region` | `String` | — |

#### `Rules`

Struct.

> The conditions a sponsor sets for the vouchers it will match.
>
> A sponsor picks the rules it wants and the desk honours them on every
> match. The rules are the sponsor's own: one sponsor's cap never applies
> to another's money.

| Field | Type | Description |
| --- | --- | --- |
| `cap_per_provider` | `i128` | The maximum total the sponsor will commit to matches for one clinic. `0` means no cap. When non-zero, the desk tracks the sponsor's committed value per clinic and refuses matches that would exceed it. The cap is reduced when a matched voucher is refunded. |
| `cap_per_voucher` | `i128` | The most the sponsor will add for any one voucher, whatever the ratio works out to. |
| `eligible_countries` | `Vec<String>` | The countries a matched clinic may be registered in, as ISO 3166-1 alpha-2 codes. Empty means any country qualifies. |
| `eligible_providers` | `Vec<Address>` | The providers (clinic addresses) that qualify. Empty means any provider qualifies. Bounded to a reasonable length; duplicated entries are allowed but have no extra effect. |
| `eligible_service_codes` | `Vec<u32>` | The service codes that qualify. Empty means any service qualifies. |
| `ends_at` | `u64` | The campaign end time, in ledger seconds since the epoch. `0` means unbounded in the future; matches after this time are rejected. |
| `match_bps` | `u32` | The match as a share of the matched voucher's amount, in basis points. `10_000` is one-for-one: the sponsor adds as much as the funder put in. `20_000` is two-for-one. |
| `max_match_share_bps` | `u32` | The most a match may be, as a share of the *matched voucher's own amount*, in basis points. `10_000` means the match can never exceed the voucher's own amount, so the original funder always keeps at least half the total funding (skin in the game). `0` means no percentage cap: only `match_bps` and `cap_per_voucher` apply. This is distinct from `cap_per_voucher`, which is a fixed amount: a percentage cap scales with each voucher, a fixed cap does not. Exceeding it is refused with `MatchExceedsShareCap`, not clamped. |
| `min_voucher_age_secs` | `u64` | How long a voucher must have been funded before it qualifies, in seconds. Zero means a voucher can be matched as soon as it exists. This is the anti-farming wait: a voucher that appeared a second ago and is about to be claimed by the clinic that funded it cannot be matched in the same breath. |
| `min_voucher_amount` | `i128` | The least a voucher may be worth to qualify. Zero means no minimum. |
| `starts_at` | `u64` | The campaign start time, in ledger seconds since the epoch. `0` means unbounded in the past; matches before this time are rejected. |

#### `SponsorAccount`

Struct.

> One sponsor's budget and rules.

| Field | Type | Description |
| --- | --- | --- |
| `committed` | `i128` | Everything the sponsor has ever committed to a match. A refunded match stays counted here; the refund is counted in `refunded`. |
| `committed_per_provider` | `Vec<(Address, i128)>` | Committed value per provider, for `cap_per_provider` enforcement. Zero or absent means no per-provider cap. |
| `deposited` | `i128` | Everything the sponsor has ever deposited. |
| `open_matches` | `Vec<OpenMatch>` | Matches whose matching voucher is still open. |
| `refunded` | `i128` | Money that came back from a matching voucher and is available again. |
| `rules` | `Rules` | The rules the sponsor set. A `match_bps` of zero means no rules have been set yet: a ratio of zero is not a rule the desk accepts, so it can stand for "not set" without a second field. |
| `sponsor` | `Address` | The sponsor this account belongs to. |
| `withdrawn` | `i128` | Everything the sponsor has ever withdrawn. |

#### `SponsorRank`

Struct.

> One row of the leaderboard.

| Field | Type | Description |
| --- | --- | --- |
| `beneficiaries` | `u32` | — |
| `matched` | `i128` | — |
| `rank` | `u32` | Position, starting at 1. |
| `sponsor` | `Address` | — |

#### `SubContractInvocation`

Struct.

> Value of contract node in InvokerContractAuthEntry tree.

| Field | Type | Description |
| --- | --- | --- |
| `context` | `ContractContext` | — |
| `sub_invocations` | `Vec<InvokerContractAuthEntry>` | — |

#### `Totals`

Struct.

> The desk's totals across every sponsor.
>
> Kept next to the per-sponsor accounts so the solvency view does not have
> to walk every sponsor.

| Field | Type | Description |
| --- | --- | --- |
| `committed` | `i128` | — |
| `deposited` | `i128` | — |
| `refunded` | `i128` | — |
| `withdrawn` | `i128` | — |

#### `Context`

Union.

> Context of a single authorized call performed by an address.
>
> Custom account contracts that implement `__check_auth` special function
> receive a list of `Context` values corresponding to all the calls that
> need to be authorized.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(ContractContext)` | Contract invocation. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Contract that has a constructor with no arguments is created. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Contract that has a constructor with 1 or more arguments is created. |

#### `ContractExecutable`

Union.

> Contract executable used for creating a new contract and used in
> `CreateContractHostFnContext`.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | Executable specified by the contract instance as a specific Wasm contract code entry identified by its Wasm sha256 hash. |
| `ExternalRef` | `(ContractExecutableRef)` | Executable reference via a persistent storage entry owned by this contract or another contract. |

#### `DataKey`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Config` | `()` | Addresses and switches. |
| `PendingAdmin` | `()` | Address nominated by `propose_admin`, awaiting `accept_admin`. |
| `Sponsor` | `(Address)` | One sponsor's budget and rules. |
| `Match` | `(u64)` | The match a voucher received, keyed by the original voucher id. |
| `OriginalOf` | `(u64)` | The original voucher id a matching voucher belongs to, keyed by the matching voucher id. |
| `Totals` | `()` | Totals across every sponsor. |
| `GeoRules` | `(Address)` | A sponsor's geographic targeting. Absent means country-only matching. |
| `EpochConfig` | `()` | The shared epoch length and start. Absent means the defaults. |
| `CommitmentCount` | `()` | Number of commitments created: the next id. |
| `Commitment` | `(u64)` | One commitment. |
| `SponsorCommitments` | `(Address)` | A sponsor's commitment ids, in creation order. |
| `Reserved` | `(Address)` | Money reserved for a sponsor's commitments. |
| `ReservedTotal` | `()` | Money reserved for every sponsor's commitments. |
| `CommitmentLedgerCount` | `(Address)` | Number of commitment ledger entries a sponsor has. |
| `CommitmentLedger` | `(Address, u32)` | One ledger entry, keyed by sponsor and index. |
| `EpochStats` | `(u32, Address)` | One sponsor's stats for one epoch. |
| `EpochBeneficiary` | `(u32, Address, BytesN<32>)` | Whether a beneficiary has been counted for a sponsor in an epoch. |
| `EpochRanking` | `(u32)` | Sponsors ranked for one epoch, best first. |

#### `Executable`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | — |
| `StellarAsset` | `()` | — |
| `Account` | `()` | — |

#### `InvokerContractAuthEntry`

Union.

> A node in the tree of authorizations performed on behalf of the current
> contract as invoker of the contracts deeper in the call stack.
>
> This is used as an argument of `authorize_as_current_contract` host function.
>
> This tree corresponds `require_auth[_for_args]` calls on behalf of the
> current contract.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(SubContractInvocation)` | Invoke a contract. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Create a contract passing 0 arguments to constructor. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Create a contract passing 0 or more arguments to constructor. |

---

## faucet

10 functions, 1 error enum, 3 events, 11 custom types.

### Functions

#### `drip`

`drip(to: Address) -> Result<i128, FaucetError>`

> Mints the drip amount to `to`, at most once per cooldown, while the
> shared daily cap has not been reached and `to` is under its lifetime
> cap (if one is configured).
>
> `to` must sign, so one wallet cannot drain the faucet on behalf of
> many addresses it does not control. A classic account also needs a
> trustline for the token, as for any Stellar asset.

| Parameter | Type | Description |
| --- | --- | --- |
| `to` | `Address` | — |

#### `get_config`

`get_config() -> Result<FaucetConfig, FaucetError>`

#### `initialize`

`initialize(admin: Address, token: Address, amount: i128, cooldown: u64, daily_cap: i128, lifetime_cap: i128) -> Result<(), FaucetError>`

> Sets the admin, token, drip amount, cooldown, daily cap and lifetime
> cap per address. Callable once.
>
> `daily_cap` is the maximum number of base units the faucet may mint per
> UTC day across all addresses combined. The per-address cooldown still
> applies on top of it. `lifetime_cap` is the maximum number of base units
> one address may ever receive; `0` means unlimited.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `token` | `Address` | — |
| `amount` | `i128` | — |
| `cooldown` | `u64` | — |
| `daily_cap` | `i128` | — |
| `lifetime_cap` | `i128` | — |

#### `is_daily_cap_exempt`

`is_daily_cap_exempt(address: Address) -> bool`

> Whether `address` is exempt from the shared daily cap.

| Parameter | Type | Description |
| --- | --- | --- |
| `address` | `Address` | — |

#### `next_drip_at`

`next_drip_at(to: Address) -> Result<u64, FaucetError>`

> Earliest ledger time `to` may drip again; 0 if it may drip now.

| Parameter | Type | Description |
| --- | --- | --- |
| `to` | `Address` | — |

#### `release_token_admin`

`release_token_admin(admin: Address, new_admin: Address) -> Result<(), FaucetError>`

> Hands administration of the token to `new_admin`, normally back to
> the issuer. The faucet stops working afterwards. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `new_admin` | `Address` | — |

#### `set_daily_cap_exempt`

`set_daily_cap_exempt(admin: Address, address: Address, exempt: bool) -> Result<(), FaucetError>`

> Adds or removes `address` from the daily-cap exemption list. An
> exempt address's drips never count against the shared daily cap, so a
> known automated test account is never blocked by other callers'
> drips; its per-address cooldown and lifetime cap still apply. Admin
> only, and auditable: every change publishes `DailyCapExemptionChanged`.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `address` | `Address` | — |
| `exempt` | `bool` | — |

#### `set_drip`

`set_drip(admin: Address, amount: i128, cooldown: u64) -> Result<(), FaucetError>`

> Changes the drip amount and cooldown. Admin only.
>
> `amount` must be positive and no larger than the shared `daily_cap`,
> so a single drip is never refused forever by the daily cap. `cooldown`
> is bounded by `MAX_COOLDOWN_SECS` (30 days); zero is allowed.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `amount` | `i128` | — |
| `cooldown` | `u64` | — |

#### `set_paused`

`set_paused(admin: Address, paused: bool) -> Result<(), FaucetError>`

> Pauses or unpauses the faucet. While paused, `drip` is rejected for
> everyone. Pausing does not give up the token admin role. Admin only.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `paused` | `bool` | — |

#### `version`

`version() -> String`

> Crate version this contract was built from, e.g. `"0.2.0"`.
>
> Lets integrators and the indexer tell deployments apart without
> comparing wasm hashes.

### Events

#### `daily_cap_exemption_changed`

Struct `DailyCapExemptionChanged`; data format `map`.

> The admin added or removed `address` from the daily-cap exemption list.

Topics: `daily_cap_exemption_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `address` | topic list | `Address` | — |
| `exempt` | data | `bool` | — |

#### `drip_changed`

Struct `DripChanged`; data format `map`.

Topics: `drip_changed`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `amount` | data | `i128` | — |
| `cooldown` | data | `u64` | — |

#### `dripped`

Struct `Dripped`; data format `map`.

Topics: `dripped`

| Field | Location | Type | Description |
| --- | --- | --- | --- |
| `to` | topic list | `Address` | — |
| `amount` | data | `i128` | — |

### Errors

#### `FaucetError`

| Code | Error | Description |
| --- | --- | --- |
| 1 | `AlreadyInitialized` | — |
| 2 | `NotInitialized` | — |
| 3 | `NotAuthorized` | — |
| 4 | `InvalidAmount` | — |
| 5 | `CoolingDown` | — |
| 6 | `DailyCapReached` | The daily minting cap across all addresses has been reached. |
| 7 | `Paused` | The faucet is paused; `drip` is rejected until the admin unpauses. |
| 8 | `LifetimeCapReached` | This address has received its lifetime allowance. |

### Types

#### `ContractContext`

Struct.

> Authorization context of a single contract call.
>
> This struct corresponds to a `require_auth_for_args` call for an address
> from `contract` function with `fn_name` name and `args` arguments.

| Field | Type | Description |
| --- | --- | --- |
| `args` | `Vec<Val>` | — |
| `contract` | `Address` | — |
| `fn_name` | `Symbol` | — |

#### `ContractExecutableRef`

Struct.

> Executable referenced via a persistent storage entry owned by a contract,
> either this contract or another contract.
>
> The persistent storage entry owned by the `owner` has the `tag` as its key.

| Field | Type | Description |
| --- | --- | --- |
| `owner` | `Address` | — |
| `tag` | `String` | — |

#### `CreateContractHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.

| Field | Type | Description |
| --- | --- | --- |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `CreateContractWithConstructorHostFnContext`

Struct.

> Authorization context for `create_contract` host function that creates a
> new contract on behalf of authorizer address.
> This is the same as `CreateContractHostFnContext`, but also has
> contract constructor arguments.

| Field | Type | Description |
| --- | --- | --- |
| `constructor_args` | `Vec<Val>` | — |
| `executable` | `ContractExecutable` | — |
| `salt` | `BytesN<32>` | — |

#### `FaucetConfig`

Struct.

| Field | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | — |
| `amount` | `i128` | Base units minted per drip. |
| `cooldown` | `u64` | Seconds an address must wait between drips. |
| `daily_cap` | `i128` | Base units the faucet may mint per UTC day, across all addresses combined. Resets when the day changes. |
| `lifetime_cap` | `i128` | Base units one address may ever receive from the faucet. Zero means unlimited; any other value is a hard lifetime cap. |
| `paused` | `bool` | While true, `drip` is rejected for everyone. Toggled with `set_paused`; pausing does not give up the token admin role. |
| `token` | `Address` | Stellar Asset Contract of the demo token. This faucet must be its admin. |

#### `SubContractInvocation`

Struct.

> Value of contract node in InvokerContractAuthEntry tree.

| Field | Type | Description |
| --- | --- | --- |
| `context` | `ContractContext` | — |
| `sub_invocations` | `Vec<InvokerContractAuthEntry>` | — |

#### `Context`

Union.

> Context of a single authorized call performed by an address.
>
> Custom account contracts that implement `__check_auth` special function
> receive a list of `Context` values corresponding to all the calls that
> need to be authorized.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(ContractContext)` | Contract invocation. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Contract that has a constructor with no arguments is created. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Contract that has a constructor with 1 or more arguments is created. |

#### `ContractExecutable`

Union.

> Contract executable used for creating a new contract and used in
> `CreateContractHostFnContext`.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | Executable specified by the contract instance as a specific Wasm contract code entry identified by its Wasm sha256 hash. |
| `ExternalRef` | `(ContractExecutableRef)` | Executable reference via a persistent storage entry owned by this contract or another contract. |

#### `DataKey`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Config` | `()` | — |
| `LastDrip` | `(Address)` | Ledger time of an address's last drip. |
| `DailyCap` | `()` | (`day`, `minted`) running total for the current UTC day, shared by every address. Reset when the day changes. |
| `LifetimeDripped` | `(Address)` | Total base units an address has ever received; never reset. |
| `DailyCapExempt` | `(Address)` | Whether an address is exempt from the shared daily cap. Only present for exempt addresses, so the list costs storage in proportion to its size rather than growing a single unbounded value. |

#### `Executable`

Union.

| Case | Payload | Description |
| --- | --- | --- |
| `Wasm` | `(BytesN<32>)` | — |
| `StellarAsset` | `()` | — |
| `Account` | `()` | — |

#### `InvokerContractAuthEntry`

Union.

> A node in the tree of authorizations performed on behalf of the current
> contract as invoker of the contracts deeper in the call stack.
>
> This is used as an argument of `authorize_as_current_contract` host function.
>
> This tree corresponds `require_auth[_for_args]` calls on behalf of the
> current contract.

| Case | Payload | Description |
| --- | --- | --- |
| `Contract` | `(SubContractInvocation)` | Invoke a contract. |
| `CreateContractHostFn` | `(CreateContractHostFnContext)` | Create a contract passing 0 arguments to constructor. |
| `CreateContractWithCtorHostFn` | `(CreateContractWithConstructorHostFnContext)` | Create a contract passing 0 or more arguments to constructor. |
