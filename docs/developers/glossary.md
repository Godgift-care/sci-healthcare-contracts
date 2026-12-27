---
title: Developer domain glossary
nav_order: 4
---

# Developer domain glossary

How the protocol's domain words map onto contracts, types, storage keys and
entry points. For the user-facing vocabulary start at the [protocol
glossary](../glossary.md); for exact signatures see the [contract
reference](contracts.md).

| Term | Meaning | Contract-level representation |
| --- | --- | --- |
| **Voucher** | One escrowed promise to pay a named clinic for one service. It moves through `Funded -> Claimed -> Attested -> Settled`, or refunds / resolves through a dispute. | `sci_voucher` (`contracts/voucher`): `Voucher` in `src/types.rs`, lifecycle `VoucherStatus`, stored under `DataKey::Voucher(u64)`, created by `create_voucher` / `create_voucher_with_options` / `create_voucher_at_price`. |
| **Attestation** | An authorised attester's confirmation that care was delivered, moving the voucher to `Attested` and opening the dispute window. | `sci_voucher`: `attest`, `attest_with_outcome`, `attest_with_rating`, fields `Voucher.attester`, `attested_at`, `outcome_code`, `dispute_deadline`, event `VoucherAttested` (`voucher_attested`). `sci_registry` counts `record_attestation` into `AttesterStats`. |
| **Settlement** | Converting an attested voucher into payouts after the dispute window closes: clinic net, attester share and fee account. | `sci_voucher::settle`, status `VoucherStatus::Settled`, event `VoucherSettled` (`voucher_settled`). It calls `sci_receipt::mint` (`ReceiptBook`), which stores a `Receipt` under `DataKey::Receipt(u64)`. |
| **Escrow cap** | The most value one clinic may hold across all open vouchers at once. `0` (the default) means unlimited; lowering it affects new vouchers only. Reaching it fails funding with `EscrowCapReached`. | `sci_voucher`: `set_max_escrow_per_provider` / `get_max_escrow_per_provider`, instance key `DataKey::EscrowCap`, current usage `DataKey::Exposure(Address)` returning `Exposure { vouchers, value }`, readable with `get_exposure`. Distinct from the per-voucher limit `Config.max_amount`. |
| **Sponsor match** | A sponsor's budget adding a second, matching voucher alongside a funder's original voucher, under sponsor-defined `Rules`. | `sci_sponsor` (`contracts/sponsor`): `match_voucher`, `Rules { match_bps, cap_per_voucher, ... }`, `SponsorAccount` under `DataKey::Sponsor(Address)`, `MatchRecord` under `DataKey::Match(original_voucher_id)`, reverse index `DataKey::OriginalOf(matched_voucher_id)`, events `MatchCreated` / `MatchSettled` / `MatchRefunded`. |
| **Provider (clinic)** | A registered health business that lists services and receives settlement. | `sci_registry`: `Provider` under `DataKey::Provider(Address)`, `ProviderStatus` (`Pending`, `Active`, `Suspended`, `Retired`), `ProviderCategory`, `ServiceItem` under `DataKey::Service(Address, u32)`. |
| **Attester** | An address appointed by the registry admin to confirm delivery; it may not attest its own provider's voucher. | `sci_registry`: `DataKey::Attester(Address)` and `is_attester`; `sci_voucher` checks it in `attest_inner`. Its track record is `AttesterStats { attestations, disputes_upheld }` under `DataKey::AttesterStats(Address)`. |
| **Provider rating** | An attester's 1-to-5 score for a provider, accumulated as a running total and count. | `sci_voucher::attest_with_rating` forwards to `sci_registry::record_rating`; stored as `ProviderRating { total, count }` under `DataKey::ProviderRating(Address)`, read with `provider_rating`, emitted as `RatingRecorded` (`rating_recorded`). |
| **Receipt** | The permanent record minted at settlement for a beneficiary reference. | `sci_receipt` (`contracts/receipt`): `Receipt` in `src/lib.rs`, minted by `mint` (voucher contract only), stored under `DataKey::Receipt(u64)` and indexed by `DataKey::ProviderCount(Address)` / `Count(BytesN<32>)`. |
| **Dispute** | The funder's challenge to a claim or attestation, holding funds in escrow until the admin resolves it. | `sci_voucher`: `dispute`, `respond_to_dispute`, `resolve_dispute`, `resolve_split`, status `VoucherStatus::Disputed`, stored bond under `DataKey::DisputeBond(u64)`. |
