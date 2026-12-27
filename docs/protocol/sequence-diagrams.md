---
title: Multi-contract sequence diagrams
nav_order: 6
---

# Multi-contract sequence diagrams

End-to-end call flows across `voucher`, `registry`, `receipt`, `sponsor`, and the SEP-41 settlement `token` for the five core protocol workflows: funding, claiming, attesting, settling, and disputing.

Every participant, entrypoint, `require_auth` check, cross-contract call, token transfer, event, and failure branch below is derived directly from the contract sources on this branch.

---

## 1. Funding

Funding creates an escrowed voucher bound to one active provider and one available service. While still `Funded`, a second address may top up the voucher via `add_co_funder`, and a sponsor can optionally match an existing `Funded` voucher through `SponsorDesk::match_voucher` (which creates a second voucher via `VoucherEscrow::create_voucher`).

```mermaid
sequenceDiagram
    autonumber
    actor Funder
    actor CoFunder
    actor Sponsor
    participant SponsorDesk as "SponsorDesk (sponsor)"
    participant Voucher as "VoucherEscrow (voucher)"
    participant Registry as "Registry (registry)"
    participant Token as "Token (SEP-41)"

    Funder->>+Voucher: "create_voucher / create_voucher_at_price / create_voucher_with_options"
    Note over Voucher: "funder.require_auth()"

    alt "Invalid input or bounds"
        Voucher-->>Funder: "Err: SelfFunded / InvalidAmount / InvalidExpiry / InvalidDisputeWindow / PresenceCommitmentRequired / AmountExceedsMax"
    else "Basic checks pass"
        Voucher->>+Registry: "is_active_provider(provider)"
        Registry-->>-Voucher: "bool"
        alt "Provider not Active"
            Voucher-->>Funder: "Err: ProviderNotActive"
        else "Provider is Active"
            Voucher->>+Registry: "get_service_price(provider, service_code)"
            Registry-->>-Voucher: "price (0 if absent/inactive)"
            alt "Price == 0, changed, or out of [price, 1.2 * price]"
                Voucher-->>Funder: "Err: ServiceNotOffered / PriceChanged / AmountBelowPrice / AmountAboveMaxPrice"
            else "Price valid"
                Voucher->>+Registry: "is_service_available(provider, service_code)"
                Registry-->>-Voucher: "bool"
                alt "Service paused"
                    Voucher-->>Funder: "Err: ServiceUnavailable"
                else "Service available"
                    Voucher->>+Registry: "get_capacity(provider)"
                    Registry-->>-Voucher: "capacity (0 = unlimited)"
                    alt "Exposure exceeds capacity or escrow cap"
                        Voucher-->>Funder: "Err: ProviderAtCapacity / EscrowCapReached"
                    else "Capacity and cap OK"
                        Voucher->>+Token: "balance(voucher_contract)"
                        Token-->>-Voucher: "before"
                        Voucher->>+Token: "transfer(funder, voucher_contract, amount)"
                        Token-->>-Voucher: "()"
                        Voucher->>+Token: "balance(voucher_contract)"
                        Token-->>-Voucher: "after"
                        alt "after - before != amount"
                            Voucher-->>Funder: "Err: TokenAmountMismatch (reverts)"
                        else "Exact escrow received"
                            Note over Voucher: "Increase OpenEscrow & Exposure(provider); store Voucher(id) = Funded & Options(id)"
                            Voucher-->>Funder: "Emit voucher_created; Ok(voucher_id)"
                        end
                    end
                end
            end
        end
    end
    deactivate Voucher

    opt "Optional: Second funder tops up the Funded voucher"
        CoFunder->>+Voucher: "add_co_funder(co_funder, voucher_id, contribution)"
        Note over Voucher: "co_funder.require_auth(); check Funded, no existing co_funder, co_funder != funder & provider"
        Voucher->>+Token: "receive(co_funder, contribution) + balance checks"
        Token-->>-Voucher: "escrowed"
        Note over Voucher: "Increase OpenEscrow, Exposure, voucher.amount & co_funder_share"
        Voucher-->>-CoFunder: "Emit voucher_co_funded; Ok(())"
    end

    opt "Optional: Sponsor matches the Funded voucher"
        Sponsor->>+SponsorDesk: "match_voucher(sponsor, voucher_id)"
        Note over SponsorDesk: "sponsor.require_auth(); check not Paused & RulesSet"
        SponsorDesk->>+Voucher: "voucher_summary(voucher_id)"
        Voucher-->>-SponsorDesk: "(beneficiary_ref, funder, provider, service_code, amount, status, created_at, expires_at)"
        opt "eligible_countries configured"
            SponsorDesk->>+Registry: "get_provider_country(provider)"
            Registry-->>-SponsorDesk: "country"
        end
        alt "Voucher missing, not Funded, expired, self-match, ineligible, or over budget/caps"
            SponsorDesk-->>Sponsor: "Err: VoucherNotFound / VoucherNotFunded / VoucherExpired / AlreadyMatched / SelfMatchNotAllowed / CountryNotEligible / ProviderNotEligible / ServiceNotEligible / VoucherTooNew / VoucherTooSmall / MatchTooSmall / BudgetExhausted / TooManyOpenMatches / CapExceeded"
        else "Eligible match"
            Note over SponsorDesk: "authorize_as_current_contract for Token::transfer(sponsor_desk, voucher, match_amount)"
            SponsorDesk->>+Voucher: "create_voucher(sponsor_desk, beneficiary_ref, provider, service_code, match_amount, expires_at)"
            Voucher->>+Registry: "is_active_provider, get_service_price, is_service_available, get_capacity"
            Registry-->>-Voucher: "validated"
            Voucher->>+Token: "balance / transfer(sponsor_desk, voucher, match_amount) / balance"
            Token-->>-Voucher: "escrowed"
            alt "Voucher contract rejects match"
                Voucher-->>SponsorDesk: "Err: ProviderNotActive / ServiceNotOffered / AmountBelowPrice / ServiceUnavailable / ..."
                SponsorDesk-->>Sponsor: "Err: MatchBelowPrice / ProviderNotEligible / ServiceNotEligible / ServiceUnavailable / VoucherCallFailed"
            else "Matching voucher funded"
                Voucher-->>-SponsorDesk: "Emit voucher_created; Ok(matched_voucher_id)"
                Note over SponsorDesk: "Store MatchRecord, OpenMatch, committed totals"
                SponsorDesk-->>Sponsor: "Emit match_created; Ok(matched_voucher_id)"
            end
        end
        deactivate SponsorDesk
    end
```

**Derived from:**
- [`contracts/voucher/src/lib.rs`](../../contracts/voucher/src/lib.rs): `VoucherEscrow::create_voucher`, `VoucherEscrow::create_voucher_at_price`, `VoucherEscrow::create_voucher_with_options`, `VoucherEscrow::add_co_funder`, `VoucherEscrow::fund`, `VoucherEscrow::receive`
- [`contracts/voucher/src/interfaces.rs`](../../contracts/voucher/src/interfaces.rs): `RegistryInterface`
- [`contracts/registry/src/lib.rs`](../../contracts/registry/src/lib.rs): `Registry::is_active_provider`, `Registry::get_service_price`, `Registry::is_service_available`, `Registry::get_capacity`, `Registry::get_provider_country`
- [`contracts/sponsor/src/lib.rs`](../../contracts/sponsor/src/lib.rs): `SponsorDesk::match_voucher`, `SponsorDesk::create_matching_voucher`, `SponsorDesk::authorize_token_transfer`

---

## 2. Claiming

When the patient presents at the clinic, the provider claims the `Funded` voucher. Vouchers funded with a `presence_commitment` must be claimed via `claim_with_proof` with the patient's secret; plain vouchers use `claim`. Providers can also `decline` a `Funded` voucher (refunding immediately) or `release_claim` on a `Claimed` voucher if the patient never attended.

```mermaid
sequenceDiagram
    autonumber
    actor Clinic as "Clinic (provider)"
    actor Funder
    participant Voucher as "VoucherEscrow (voucher)"
    participant Registry as "Registry (registry)"
    participant Token as "Token (SEP-41)"

    alt "Claiming care (claim or claim_with_proof)"
        Clinic->>+Voucher: "claim(provider, voucher_id) or claim_with_proof(provider, voucher_id, secret)"
        Note over Voucher: "provider.require_auth()"
        alt "Voucher missing, wrong provider, or status != Funded"
            Voucher-->>Clinic: "Err: VoucherNotFound / NotAuthorized / InvalidStatus"
        else "Presence commitment check fails"
            Note over Voucher: "Read Options(voucher_id).presence_commitment"
            Voucher-->>Clinic: "Err: PresenceProofRequired / NoPresenceCommitment / InvalidPresenceProof"
        else "Voucher Funded and proof valid (or none required)"
            Voucher->>+Registry: "is_active_provider(provider)"
            Registry-->>-Voucher: "bool"
            alt "Provider suspended or retired"
                Voucher-->>Clinic: "Err: ProviderNotActive"
            else "now >= voucher.expires_at"
                Voucher-->>Clinic: "Err: VoucherExpired"
            else "Valid claim"
                Note over Voucher: "Set status = Claimed, claimed_at = now"
                Voucher-->>Clinic: "Emit voucher_claimed; Ok(())"
            end
        end
        deactivate Voucher
    else "Clinic declines Funded voucher"
        Clinic->>+Voucher: "decline(provider, voucher_id, reason_code)"
        Note over Voucher: "provider.require_auth(); check provider == voucher.provider & status == Funded"
        Voucher->>+Token: "balance(voucher_contract) & try_transfer(voucher_contract, funder, amount)"
        Token-->>-Voucher: "escrow returned"
        Voucher-->>Funder: "Emit voucher_refunded"
        Voucher-->>-Clinic: "Emit voucher_declined; Ok(())"
    else "Clinic releases Claimed voucher back to Funded"
        Clinic->>+Voucher: "release_claim(provider, voucher_id)"
        Note over Voucher: "provider.require_auth(); check provider == voucher.provider & status == Claimed"
        Note over Voucher: "Set status = Funded, claimed_at = 0"
        Voucher-->>-Clinic: "Emit claim_released; Ok(())"
    end
```

**Derived from:**
- [`contracts/voucher/src/lib.rs`](../../contracts/voucher/src/lib.rs): `VoucherEscrow::claim`, `VoucherEscrow::claim_with_proof`, `VoucherEscrow::claim_voucher`, `VoucherEscrow::decline`, `VoucherEscrow::release_claim`, `VoucherEscrow::pay_back`
- [`contracts/registry/src/lib.rs`](../../contracts/registry/src/lib.rs): `Registry::is_active_provider`

---

## 3. Attesting

An independent registry attester confirms care was delivered for a `Claimed` voucher. The contract enforces role membership via `Registry::is_attester` and prohibits self-attestation (`attester == voucher.provider`), even if the clinic also holds an attester role.

```mermaid
sequenceDiagram
    autonumber
    actor Attester
    participant Voucher as "VoucherEscrow (voucher)"
    participant Registry as "Registry (registry)"

    Attester->>+Voucher: "attest(attester, voucher_id) or attest_with_outcome(attester, voucher_id, outcome_code)"
    Note over Voucher: "attester.require_auth()"

    Voucher->>+Registry: "is_attester(attester)"
    Registry-->>-Voucher: "bool"

    alt "Not a registered attester"
        Voucher-->>Attester: "Err: NotAuthorized"
    else "Is attester"
        alt "Voucher missing or invalid outcome_code"
            Voucher-->>Attester: "Err: VoucherNotFound / InvalidOutcomeCode"
        else "attester == voucher.provider"
            Voucher-->>Attester: "Err: NotAuthorized (no self-attestation)"
        else "voucher.status != Claimed"
            Voucher-->>Attester: "Err: InvalidStatus"
        else "attested_today >= attestation_cap"
            Voucher-->>Attester: "Err: AttestationCapReached"
        else "Eligible attestation"
            Note over Voucher: "Increment temporary Attestations(attester, utc_day)"
            Note over Voucher: "Set status = Attested, attested_at = now, attester = Some(attester), outcome_code, dispute_deadline = now + window"
            Voucher->>Registry: "try_record_attestation(voucher_contract, attester, voucher_id) [best-effort]"
            Note over Registry: "If voucher_contract configured, increment AttesterStats.attestations & emit attestation_recorded"
            Voucher-->>Attester: "Emit voucher_attested (with remaining_today, outcome_code); Ok(())"
        end
    end
    deactivate Voucher
```

**Derived from:**
- [`contracts/voucher/src/lib.rs`](../../contracts/voucher/src/lib.rs): `VoucherEscrow::attest`, `VoucherEscrow::attest_with_outcome`, `VoucherEscrow::attest_inner`, `VoucherEscrow::record_attestation`
- [`contracts/registry/src/lib.rs`](../../contracts/registry/src/lib.rs): `Registry::is_attester`, `Registry::record_attestation`

---

## 4. Settling

Once `dispute_deadline` has passed on an `Attested` voucher, anyone can call `settle` (permissionless). `VoucherEscrow` marks the voucher `Settled` first (re-entrancy guard), verifies escrow coverage, splits payouts between the clinic (`net`), the attester (`attester_share`), and `fee_account` (`fee - attester_share`), and calls `ReceiptBook::mint`. Sponsors can also call `reconcile_sponsor` to mark settled matches off their open list.

```mermaid
sequenceDiagram
    autonumber
    actor Anyone as "Anyone (e.g. Keeper / Clinic)"
    participant Voucher as "VoucherEscrow (voucher)"
    participant Token as "Token (SEP-41)"
    participant Receipt as "ReceiptBook (receipt)"
    participant SponsorDesk as "SponsorDesk (sponsor)"

    Anyone->>+Voucher: "settle(voucher_id)"
    Note over Voucher: "No require_auth() — permissionless"

    alt "Voucher missing or status != Attested"
        Voucher-->>Anyone: "Err: VoucherNotFound / InvalidStatus"
    else "now < voucher.dispute_deadline"
        Voucher-->>Anyone: "Err: DisputeWindowOpen"
    else "Ready to settle"
        Note over Voucher: "Effects first: set status = Settled; compute fee, net, attester_share, fee_account_share"
        Voucher->>+Token: "balance(voucher_contract)"
        Token-->>-Voucher: "escrow_balance"
        alt "escrow_balance < voucher.amount"
            Voucher-->>Anyone: "Err: EscrowShortfall (reverts)"
        else "Escrow covers amount"
            Voucher->>+Token: "try_transfer(voucher_contract, provider, net) + balance checks"
            opt "attester_share > 0"
                Voucher->>Token: "try_transfer(voucher_contract, attester, attester_share) + balance checks"
            end
            opt "fee_account_share > 0"
                Voucher->>Token: "try_transfer(voucher_contract, fee_account, fee_account_share) + balance checks"
            end
            Token-->>-Voucher: "transfers verified"
            alt "Token transfer refused or balance mismatch"
                Voucher-->>Anyone: "Err: TokenTransferFailed / TokenAmountMismatch (reverts)"
            else "All payouts landed"
                Note over Voucher: "Decrease OpenEscrow & Exposure(provider)"
                Voucher->>+Receipt: "mint(voucher_contract, voucher_id, beneficiary_ref, provider, service_code, amount, fee, net)"
                Note over Receipt: "stored_minter == voucher_contract & minter.require_auth()"
                alt "Receipt validation or overflow failure"
                    Receipt-->>Voucher: "Err: NotAuthorized / InvalidAmount / AmountSplitMismatch / ReceiptExists / MathOverflow (reverts tx)"
                else "Receipt stored & counters updated"
                    Receipt-->>-Voucher: "Emit receipt_minted; Ok(())"
                    Voucher-->>Anyone: "Emit voucher_settled; Ok(())"
                end
            end
        end
    end
    deactivate Voucher

    opt "Optional: Sponsor reconciles settled match"
        Anyone->>+SponsorDesk: "reconcile_sponsor(sponsor)"
        SponsorDesk->>+Voucher: "voucher_summary(matched_voucher_id)"
        Voucher-->>-SponsorDesk: "status = Settled (3)"
        Note over SponsorDesk: "Remove from open_matches"
        SponsorDesk-->>-Anyone: "Emit match_settled; Ok(())"
    end
```

**Derived from:**
- [`contracts/voucher/src/lib.rs`](../../contracts/voucher/src/lib.rs): `VoucherEscrow::settle`, `VoucherEscrow::pay_out`, `VoucherEscrow::mint_receipt`, `VoucherEscrow::ensure_escrow_covers`, `VoucherEscrow::send`
- [`contracts/receipt/src/lib.rs`](../../contracts/receipt/src/lib.rs): `ReceiptBook::mint`
- [`contracts/sponsor/src/lib.rs`](../../contracts/sponsor/src/lib.rs): `SponsorDesk::reconcile_sponsor`, `SponsorDesk::reconcile`

---

## 5. Disputing

The funder can contest a `Claimed` voucher or an `Attested` voucher (before `dispute_deadline`); when a dispute bond rate is configured (`dispute_bond_bps > 0`), `dispute` also escrows the refundable bond. The clinic can record a single nonzero response code via `respond_to_dispute`. The admin resolves the dispute either all-or-nothing (`resolve_dispute`) or via a custom split (`resolve_split`), releasing any bond and updating attester stats in `Registry` if upheld; if unresolved after 30 days (`DISPUTE_RESOLUTION_SECS`), anyone can trigger a permissionless `refund`.

```mermaid
sequenceDiagram
    autonumber
    actor Funder
    actor Clinic as "Clinic (provider)"
    actor Admin
    actor Anyone
    participant Voucher as "VoucherEscrow (voucher)"
    participant Registry as "Registry (registry)"
    participant Token as "Token (SEP-41)"
    participant Receipt as "ReceiptBook (receipt)"

    Funder->>+Voucher: "dispute(funder, voucher_id, reason_code)"
    Note over Voucher: "funder.require_auth()"
    alt "Not voucher.funder, wrong status, or now >= dispute_deadline"
        Voucher-->>Funder: "Err: NotAuthorized / InvalidStatus / DisputeWindowClosed"
    else "Claimed, or Attested within window"
        Note over Voucher: "Set status = Disputed, disputed_at = now"
        opt "dispute_bond_bps > 0 (bond > 0)"
            Voucher->>+Token: "receive(funder, bond) + balance checks"
            Token-->>-Voucher: "bond escrowed"
            Note over Voucher: "Store DisputeBond(id), increase OpenEscrow, emit dispute_bond_posted"
        end
        Voucher-->>Funder: "Emit voucher_disputed; Ok(())"
    end
    deactivate Voucher

    opt "Clinic submits one response while Disputed"
        Clinic->>+Voucher: "respond_to_dispute(provider, voucher_id, response_code)"
        Note over Voucher: "provider.require_auth(); check provider, Disputed, response_code != 0, not yet responded"
        alt "Invalid caller, status, or response_code"
            Voucher-->>Clinic: "Err: NotAuthorized / InvalidStatus / DisputeAlreadyResponded / InvalidResponseCode"
        else "Recorded"
            Voucher-->>Clinic: "Emit dispute_responded; Ok(())"
        end
        deactivate Voucher
    end

    alt "Admin resolves all-or-nothing"
        Admin->>+Voucher: "resolve_dispute(admin, voucher_id, refund_funder)"
        Note over Voucher: "admin == config.admin & admin.require_auth(); status == Disputed"
        alt "refund_funder = true"
            Voucher->>+Token: "ensure_escrow_covers & send(funder/co_funder, amount) + release_bond(to_funder)"
            Token-->>-Voucher: "full refund (+ bond to funder) transferred"
            Note over Voucher: "Set status = Refunded; decrease OpenEscrow & Exposure"
            Voucher->>Registry: "try_record_dispute_upheld(voucher_contract, attester, voucher_id) [best-effort]"
            Voucher-->>Admin: "Emit voucher_refunded & dispute_resolved; Ok(())"
        else "refund_funder = false"
            Voucher->>+Token: "ensure_escrow_covers & send(provider net, attester_share, fee_account_share) + release_bond(to_provider)"
            Token-->>-Voucher: "payouts (+ bond to clinic) transferred"
            Voucher->>+Receipt: "mint(voucher_contract, voucher_id, beneficiary_ref, provider, service_code, amount, fee, net)"
            Receipt-->>-Voucher: "Emit receipt_minted; Ok(())"
            Voucher-->>Admin: "Emit voucher_settled & dispute_resolved; Ok(())"
        end
        deactivate Voucher
    else "Admin resolves with split"
        Admin->>+Voucher: "resolve_split(admin, voucher_id, to_provider)"
        Note over Voucher: "admin.require_auth(); check 0 <= to_provider <= amount"
        Voucher->>+Token: "send(provider net, fee_account fee, funder/co_funder) + pro-rata release_bond"
        Token-->>-Voucher: "split transferred"
        opt "to_provider > 0"
            Voucher->>+Receipt: "mint(voucher_contract, voucher_id, beneficiary_ref, provider, service_code, to_provider, fee, net)"
            Receipt-->>-Voucher: "Emit receipt_minted; Ok(())"
        end
        opt "to_provider == 0"
            Voucher->>Registry: "try_record_dispute_upheld(voucher_contract, attester, voucher_id) [best-effort]"
        end
        Voucher-->>-Admin: "Emit dispute_resolved; Ok(())"
    else "Unresolved after 30 days (DISPUTE_RESOLUTION_SECS)"
        Anyone->>+Voucher: "refund(voucher_id)"
        Note over Voucher: "No require_auth() — permissionless"
        alt "now < disputed_at + DISPUTE_RESOLUTION_SECS"
            Voucher-->>Anyone: "Err: NotYetExpired"
        else "Dispute resolution window elapsed"
            Voucher->>+Token: "ensure_escrow_covers & send(funder/co_funder, amount) + release_bond(to_funder)"
            Token-->>-Voucher: "full refund (+ bond) transferred"
            Voucher-->>Anyone: "Emit voucher_refunded; Ok(())"
        end
        deactivate Voucher
    end
```

**Derived from:**
- [`contracts/voucher/src/lib.rs`](../../contracts/voucher/src/lib.rs): `VoucherEscrow::dispute`, `VoucherEscrow::respond_to_dispute`, `VoucherEscrow::resolve_dispute`, `VoucherEscrow::resolve_split`, `VoucherEscrow::refund`, `VoucherEscrow::refundable_at_for`, `VoucherEscrow::pay_out`, `VoucherEscrow::pay_back`, `VoucherEscrow::pay_split`, `VoucherEscrow::release_bond`, `VoucherEscrow::record_dispute_upheld`, `VoucherEscrow::mint_receipt`
- [`contracts/receipt/src/lib.rs`](../../contracts/receipt/src/lib.rs): `ReceiptBook::mint`
- [`contracts/registry/src/lib.rs`](../../contracts/registry/src/lib.rs): `Registry::record_dispute_upheld`

---

## Workflow notes

- **Refunds outside disputes:** Permissionless `VoucherEscrow::refund(voucher_id)` also handles `Funded` vouchers that have passed `expires_at` or whose provider is no longer `Active` in `Registry`, and `Claimed` vouchers past `expires_at + CLAIM_GRACE_SECS` (7 days).
- **Pre-claim adjustments:** While a voucher is `Funded`, the funder can call `reduce_amount` (returns overpayment to `funder` above the current registry price), `redirect` (moves to another active clinic offering the service), or `reassign` (updates `beneficiary_ref`).
