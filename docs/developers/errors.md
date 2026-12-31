---
title: Error code reference
nav_order: 10
---

# Error code reference

Every contract returns its failures as a numbered contract error. A failed
simulation or transaction reports it as `Error(Contract, #N)`; the number alone
does not say which contract raised it, so read it together with the contract
you called (or, for a cross-contract failure, the contract named in the
diagnostic events).

Codes are stable: a variant is never renumbered, new errors take the next free
code, and no two variants within one contract share a code. The pair
`(contract, code)` is what an indexer maps back to a named failure. This page is
checked against the source by
`contracts/common/tests/error_docs.rs`, which fails when a variant of any
contract's error enum is missing here or listed with the wrong code.

Errors that are not in these tables come from somewhere else: the settlement
token (for example `Error(Contract, #13)` from a Stellar asset contract when a
trustline is missing), or the host itself (`Error(Auth, ...)` when a required
signature is absent, `Error(Budget, ...)` when a call runs out of resources).

## registry

Source: `RegistryError` in `contracts/registry/src/types.rs`.

| Code | Name | Meaning | What to do |
| --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | `initialize` was called on a contract that is already set up. | Nothing; use the existing deployment. |
| 2 | `NotInitialized` | The contract has not been initialised yet. | Call `initialize`, or check you are using the right contract id. |
| 3 | `NotAuthorized` | The caller is not the admin (or the provider) this function requires. | Sign with the admin or provider account the function names. |
| 4 | `ProviderNotFound` | No provider is registered at that address. | Check the address, or register the provider first. |
| 5 | `ProviderExists` | A provider is already registered at that address. | Update the existing provider instead of registering again. |
| 6 | `ProviderNotActive` | The provider is pending, suspended or retired. | Wait for the admin to activate or reinstate the clinic. |
| 7 | `ServiceNotFound` | The provider does not list that service code. | Check the code with `get_service`, or `upsert_service` it first. |
| 8 | `InvalidPrice` | The price is zero or negative. | Pass a positive price in the token's smallest unit. |
| 9 | `InvalidCountry` | The country is not a two-letter ISO 3166-1 alpha-2 code. | Pass an upper-case code such as `NG` or `KE`. |
| 10 | `EmptyName` | The provider or service name is empty. | Pass a non-empty name. |
| 11 | `NoPendingAdmin` | `accept_admin` was called with no nomination waiting. | Have the current admin call `propose_admin` first. |
| 12 | `PriceNoticeTooShort` | A scheduled price takes effect sooner than `MIN_PRICE_NOTICE_SECS`. | Choose a later `effective_at`. |
| 13 | `PriceIncreaseNeedsNotice` | `upsert_service` tried to raise a listed price at once. | Raise prices through `schedule_service_price`. |
| 14 | `InvalidTransition` | The status change is not an allowed transition, or would leave `Retired`. | Check the allowed transitions in the contract reference. |
| 15 | `LargePriceJumpNeedsConfirmation` | The scheduled price is `MAX_PRICE_JUMP` times the current one or more. | Fix the typo, or pass `confirm_large_change = true` if it is intended. |
| 16 | `MissingReasonCode` | `set_provider_status` was called with `reason_code` 0. | Pass a non-zero reason code from the trust model. |
| 17 | `InvalidDepositAmount` | The registration deposit is zero or negative. | Pass a positive deposit in the token's smallest unit. |
| 18 | `TokenTransferFailed` | The token refused the registration deposit transfer, typically a frozen account. | Nothing moved; retry once the freeze is lifted. |
| 19 | `TokenAmountMismatch` | The token moved a different amount than the deposit requested (fees or hooks). | Use a standard token such as USDC; the whole call reverted. |
| 20 | `ValueTooLong` | A string value exceeded the maximum allowed length (`MAX_NAME_LEN` or `MAX_LABEL_LEN`). | Shorten the provider name or service label. |
| 21 | `InvalidOperator` | The delegated operator is the provider itself. | Delegate a different address. |
| 22 | `MetadataUriTooLong` | `upsert_service` was given a `metadata_uri` longer than `MAX_METADATA_URI_LEN` (256 bytes). | Shorten the URI, or leave it unset. |
| 23 | `InvalidRegion` | A region is not a valid geohash prefix, or exceeds `MAX_REGION_LEN`. | Pass a valid geohash prefix, or `None` to clear the region. |
| 24 | `RateLimitExceeded` | The address is still inside its `RegistrationCooldown` window. | Wait for the cooldown to pass, then register again. |
| 25 | `InvalidNewOwner` | `propose_owner` was called with the current owner's own address. | Nominate a different address. |
| 26 | `NoPendingOwner` | `accept_owner` found no live nomination for the caller. | Ask the current owner to call `propose_owner` for you first. |
| 27 | `InvalidRating` | A provider feedback score was outside the allowed 1..=5 range. | Pass a score from 1 to 5. |
| 28 | `MathOverflow` | A verification counter would overflow `u32`. | Report it; a counter this large means something is wrong upstream. |
| 29 | `BatchTooLarge` | A provider batch exceeded `MAX_PROVIDERS_PER_BATCH`. | Split the batch into chunks of at most `MAX_PROVIDERS_PER_BATCH`. |
| 90 | `UnknownCategory` | The provider category key has not been registered. | Add the category with `add_category`, or use a known key. |
| 91 | `CategoryDeprecated` | The category has been deprecated and cannot take new providers. | Choose an active category. |
| 92 | `CategoryExists` | `add_category` was called with a key that already exists. | Update the existing category instead. |
| 93 | `InvalidExpiryWarningWindow` | The verification expiry warning window is zero. | Pass a positive window in seconds. |
| 94 | `Reentrant` | A state-mutating entry point was re-entered before the outer call finished. | Do not call back into the same contract from a token or contract hook. |
| 95 | `TooManyTags` | A provider attempted to set more than `MAX_TAGS_PER_PROVIDER` tags. | Pass at most `MAX_TAGS_PER_PROVIDER` tags. |
| 96 | `InvalidTag` | A tag was empty, longer than `MAX_TAG_LEN`, or contained invalid characters. | Use short lower-case tags of letters, digits and `-`. |
| 97 | `DuplicateTag` | Two tags in the same list normalized to the same value. | Remove the repeated tag. |
| 98 | `TagCapacityReached` | The per-tag provider search index reached `MAX_PROVIDERS_PER_TAG`. | Pick a more specific tag; this one is full. |

## voucher

Source: `VoucherError` in `contracts/voucher/src/types.rs`.

| Code | Name | Meaning | What to do |
| --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | `initialize` was called on a contract that is already set up. | Nothing; use the existing deployment. |
| 2 | `NotInitialized` | The contract has not been initialised yet. | Call `initialize`, or check the contract id. |
| 3 | `NotAuthorized` | The caller is not the party this function requires (admin, funder, provider or attester). | Sign with the account the function names; a provider cannot attest its own voucher. |
| 4 | `VoucherNotFound` | No voucher has that id. | Check the id returned by `create_voucher`. |
| 5 | `ProviderNotActive` | The clinic is not active in the registry. | Choose an active clinic, or wait until it is reinstated. |
| 6 | `ServiceNotOffered` | The clinic does not list that service code. | Pick a service from the clinic's registry listing. |
| 7 | `AmountBelowPrice` | The amount is below the service's registry price. | Fund at least the listed price. |
| 8 | `InvalidAmount` | The amount is zero or negative. | Pass a positive amount. |
| 9 | `InvalidExpiry` | The expiry is in the past or outside the allowed range. | Choose an expiry within the allowed range. |
| 10 | `InvalidStatus` | The voucher is not in the status this call needs. | Read the voucher's status and follow the lifecycle. |
| 11 | `VoucherExpired` | The voucher's expiry has passed. | Refund it instead. |
| 12 | `NotYetExpired` | A refund was attempted before the voucher is refundable. | Wait until `refundable_at`. |
| 13 | `DisputeWindowOpen` | Settlement was attempted while the dispute window is still open. | Wait until the dispute deadline has passed. |
| 14 | `DisputeWindowClosed` | A dispute was raised after the window closed. | The voucher can only settle now. |
| 15 | `InvalidFee` | The fee is above the allowed maximum. | Pass a fee within the documented bound. |
| 16 | `MathOverflow` | A counter or amount would overflow. | Use a smaller amount; report it if it happens with normal values. |
| 17 | `NoPendingAdmin` | `accept_admin` was called with no nomination waiting. | Have the current admin call `propose_admin` first. |
| 18 | `ServiceUnavailable` | The clinic has paused this service. | Wait until it is made available again, or pick another service. |
| 19 | `AttestationCapReached` | The attester has used up today's attestations. | Try again tomorrow (UTC) or ask the admin to raise the cap. |
| 20 | `InvalidAttestationCap` | The attestation cap is below 1. | Pass a cap of at least 1. |
| 21 | `InvalidAttesterShare` | `attester_share_bps` is greater than `fee_bps`. | Keep the attester share within the protocol fee. |
| 22 | `AmountNotReduced` | The new amount is not lower than the amount escrowed. | Pass a lower amount, or leave the voucher as it is. |
| 23 | `EscrowShortfall` | The contract holds less of the token than this voucher escrows (issuer clawback). | Contact the admin; see the trust model on the token's issuer. |
| 24 | `TokenTransferFailed` | The token refused the payment, typically because the issuer froze an account. | Nothing moved; retry once the freeze is lifted. |
| 25 | `ProviderAtCapacity` | The clinic already has as many outstanding vouchers as its declared capacity. | Wait for vouchers to settle, or choose another clinic. |
| 26 | `EscrowCapReached` | Funding would take the clinic's escrow above the per-clinic cap. | Fund a smaller amount later, or choose another clinic. |
| 27 | `InvalidEscrowCap` | The per-clinic escrow cap is negative. | Pass zero or a positive cap. |
| 28 | `PresenceProofRequired` | The voucher has a presence commitment, so it must be claimed with proof. | Call `claim_with_proof` with the patient's secret. |
| 29 | `InvalidPresenceProof` | The secret does not hash to the presence commitment. | Ask the patient for the correct secret. |
| 30 | `NoPresenceCommitment` | `claim_with_proof` on a voucher funded without a commitment. | Call `claim` instead. |
| 31 | `InvalidDisputeWindow` | The dispute window, or the bounds themselves, are out of range. | Choose a window between the admin-set minimum and maximum. |
| 35 | `AmountAboveMaxPrice` | The amount is more than the allowed overpayment (`MAX_OVERPAY_BPS`, 20%) above the listed price. | Fund closer to the listed service price. |
| 36 | `InvalidMaxAmount` | A configured maximum voucher amount was zero or negative. | Pass a positive maximum. |
| 37 | `MaxAmountNoticeTooShort` | A scheduled maximum-amount change gives less than the required notice. | Choose a later effective time. |
| 38 | `NoPendingMaxAmount` | `activate_max_amount` ran with no maximum-amount change pending. | Schedule a change first. |
| 39 | `MaxAmountChangeNotReady` | A pending maximum-amount change has not reached its effective time. | Wait until the effective time. |
| 40 | `DisputeAlreadyResponded` | The clinic already responded to this dispute. | Read the existing response; a dispute is answered once. |
| 41 | `InvalidResponseCode` | The clinic submitted a dispute response with code 0. | Submit a non-zero response code. |
| 42 | `SelfFunded` | The voucher was funded by the clinic that would be paid for it. | Fund from a different account. |
| 43 | `PresenceCommitmentRequired` | The amount is above the presence threshold but has no commitment. | Fund it with a `presence_commitment`. |
| 44 | `AmountExceedsMax` | The amount is above the configured maximum voucher amount. | Fund at most the maximum. |
| 45 | `PriceChanged` | The registry price changed between the quote and this call. | Re-quote and sign again; nothing was escrowed. |
| 46 | `TokenAmountMismatch` | The token moved a different amount than requested (fees or hooks). | Use a standard token such as USDC; the whole call reverted. |
| 47 | `InvalidPresenceThreshold` | The presence threshold is negative. | Pass zero or a positive threshold. |
| 48 | `InvalidOutcomeCode` | `attest_with_outcome` was called with a code outside the allowed set. | Pass `OUTCOME_TREATED`, `OUTCOME_REFERRED` or `OUTCOME_NO_SHOW`. |
| 49 | `CoFunderAlreadySet` | `add_co_funder` was called on a voucher that already has one. | Only one co-funder is supported per voucher. |
| 50 | `InvalidCoFunderAmount` | A co-funder contribution was zero or negative. | Pass a positive contribution. |
| 51 | `InvalidCoFunder` | The co-funder is the same address as the funder or the provider. | Co-fund from a different account. |
| 52 | `ReceiptMintFailed` | The receipt contract refused to mint, so nothing was paid. | Check that the voucher contract is the receipt minter. |
| 53 | `InvalidDisputeBond` | The dispute bond is above `MAX_DISPUTE_BOND_BPS` (10%). | Pass 0 to 1000 basis points. |
| 54 | `InvalidExpiryWarningInterval` | An expiry warning interval was zero. | Pass positive intervals in seconds, or an empty list to disable warnings. |
| 55 | `InvalidEscrowCapWarnBps` | `set_escrow_cap_warn_bps` was given a value above 10_000 (100%). | Pass 0 to 10_000 basis points. |
| 56 | `TransfersDisabled` | Beneficiary transfers are disabled by the admin. | Ask the admin to call `set_transfer_enabled`. |
| 57 | `Reentrant` | A shared helper refused a re-entrant call (sci-common's guard). | Do not call back into the voucher contract from a token or hook. |
| 58 | `NoPendingConfig` | `apply_config` ran with no configuration change proposed. | Call `propose_config` first. |
| 59 | `ConfigChangeNotReady` | A proposed configuration change has not reached its effective time. | Wait until the change's effective time, then apply it. |
| 60 | `BatchTooLarge` | `settle_batch` was given more vouchers than `MAX_SETTLE_BATCH`. | Split the batch into chunks of at most `MAX_SETTLE_BATCH`. |
| 61 | `MemoNotAllowed` | The memo can only be set or cleared while the voucher is still `Funded`: once the clinic has claimed it, the terms are fixed. | Set the memo before the clinic claims the voucher. |
| 62 | `AddressSanctioned` | The address is blocked by the optional sanctioned-address hook. | Do not transact with this address. |
| 63 | `InvalidClaimGracePeriod` | The configured claim grace period is outside the allowed bounds. | Pass a period between `MIN_CLAIM_GRACE_SECS` and `MAX_CLAIM_GRACE_SECS`. |
| 64 | `InvalidRecurringVoucher` | The recurring template or its remaining instalments are invalid. | Check the template's amount, interval and instalment count. |
| 65 | `RecurringVoucherCancelled` | The recurring template is cancelled or no longer has instalments. | Create a new recurring template. |
| 66 | `EmptyBatch` | `resolve_stale_disputes` was called with an empty list of ids. | Pass at least one id. |
| 67 | `SettlementDelayActive` | `settle` was called during the admin-configured hold period after the dispute window closed, while the admin still has time to review. | Wait for the hold period to end, then settle. |
| 68 | `ServiceAtCapacity` | The clinic already has as many active vouchers for this service as the per-service capacity it declared in the registry. | Wait for an active voucher to settle, or ask the clinic to raise its capacity. |
| 69 | `InvalidRating` | A provider rating given to `attest_with_rating` is outside 1..=5. | Pass a score from 1 to 5. |

## receipt

Source: `ReceiptError` in `contracts/receipt/src/lib.rs`.

| Code | Name | Meaning | What to do |
| --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | `initialize` was called on a contract that is already set up. | Nothing; use the existing deployment. |
| 2 | `NotInitialized` | The contract has not been initialised yet. | Call `initialize`, or check the contract id. |
| 3 | `NotAuthorized` | The caller is not the admin or the minter. | Only the voucher contract mints; sign admin calls with the admin. |
| 4 | `ReceiptNotFound` | No receipt exists for that voucher id. | Check the id; receipts exist only for settled vouchers. |
| 5 | `ReceiptExists` | A receipt for that voucher was already minted. | Nothing; read the existing receipt. |
| 6 | `InvalidAmount` | The amount is zero or negative. | Pass a positive amount. |
| 7 | `NoPendingAdmin` | `accept_admin` was called with no nomination waiting. | Have the current admin call `propose_admin` first. |
| 8 | `NoPendingMinter` | `accept_minter` was called with no minter nomination waiting. | Have the admin call `propose_minter` first. |
| 9 | `MathOverflow` | A provider's receipt count or total would overflow. | The mint is refused; report it. |
| 10 | `AmountSplitMismatch` | `fee + net` did not equal `amount`. | The receipt would misstate what the clinic received; mint again with the split the settlement paid. |
| 11 | `BatchTooLarge` | A `bump` batch exceeded `MAX_RECEIPTS_PER_BUMP`. | Split the voucher ids into smaller batches. |
| 12 | `Reentrant` | A state-mutating entry point was re-entered before the outer call finished. | Do not call back into the same contract from a token or contract hook. |
| 13 | `EmptyBatch` | `issue_receipts_batch` was called with an empty item list. | Pass at least one item. |
| 14 | `AlreadyCorrected` | This receipt has already been superseded by a correction; it cannot be corrected a second time. Correct the receipt that superseded it. | Correct the receipt that superseded this one. |
| 15 | `InvalidCorrection` | A correction must name a different voucher id than the receipt it corrects; re-using the original id would overwrite the audit trail. | Use a new voucher id for the correction. |
| 16 | `ProofNotFound` | The receipt exists but was minted before hash-chain proofs, so it has no proof and none is fabricated for it. | Verify the receipt by its record alone; it predates proofs. |

## faucet (testnet only)

Source: `FaucetError` in `contracts/faucet/src/lib.rs`.

| Code | Name | Meaning | What to do |
| --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | `initialize` was called on a contract that is already set up. | Nothing; use the existing deployment. |
| 2 | `NotInitialized` | The contract has not been initialised yet. | Call `initialize`, or check the contract id. |
| 3 | `NotAuthorized` | The caller is not the admin. | Sign with the faucet admin. |
| 4 | `InvalidAmount` | The drip amount or cooldown is invalid. | Pass an amount in `1..=daily_cap` and a cooldown up to 30 days (`MAX_COOLDOWN_SECS`). |
| 5 | `CoolingDown` | This address dripped too recently. | Wait until `next_drip_at`. |
| 6 | `DailyCapReached` | Today's minting cap across all addresses is used up. | Try again tomorrow (UTC). |
| 7 | `Paused` | The faucet is paused. | Wait for the admin to unpause it. |
| 8 | `LifetimeCapReached` | This address has received its lifetime allowance. | Use another testnet account. |
| 9 | `Reentrant` | A state-mutating entry point was re-entered before the outer call finished. | Do not call back into the same contract from a token or contract hook. |

## sponsor

Source: `SponsorError` in `contracts/sponsor/src/types.rs`.

| Code | Name | Meaning | What to do |
| --- | --- | --- | --- |
| 1 | `AlreadyInitialized` | `initialize` was called on a contract that is already set up. | Nothing; use the existing deployment. |
| 2 | `NotInitialized` | The contract has not been initialised yet. | Call `initialize`, or check the contract id. |
| 3 | `NotAuthorized` | The caller is not the sponsor or admin this function requires. | Sign with the account the function names. |
| 4 | `InvalidAmount` | The deposit or withdrawal is not positive. | Pass a positive amount. |
| 5 | `InvalidRules` | The rules are outside what the desk accepts. | Check `match_bps`, the cap and the lists against the limits. |
| 6 | `RulesNotSet` | The sponsor has not set any rules yet. | Call `set_rules` first. |
| 7 | `VoucherNotFound` | The voucher does not exist in the voucher contract. | Check the voucher id. |
| 8 | `VoucherNotFunded` | The voucher is not `Funded`. | Only funded vouchers can be matched. |
| 9 | `VoucherExpired` | The voucher has expired. | Pick a voucher that is still open. |
| 10 | `AlreadyMatched` | The voucher has already been matched. | Nothing; each voucher is matched once. |
| 11 | `SelfMatchNotAllowed` | The sponsor funded the voucher itself, or this contract did. | Match vouchers funded by someone else. |
| 12 | `CountryNotEligible` | The clinic is not in one of the sponsor's countries. | Pick an eligible voucher, or widen the rules. |
| 13 | `ServiceNotEligible` | The service is not one the sponsor matches. | Pick an eligible voucher, or widen the rules. |
| 14 | `VoucherTooNew` | The voucher was funded too recently to qualify. | Wait until `min_voucher_age_secs` has passed. |
| 15 | `VoucherTooSmall` | The voucher is below the sponsor's minimum. | Pick a larger voucher, or lower the minimum. |
| 16 | `MatchBelowPrice` | The match works out below the service price. | Raise the ratio or the per-voucher cap. |
| 17 | `BudgetExhausted` | The sponsor's budget cannot cover this match. | Deposit more budget. |
| 18 | `WithdrawExceedsBudget` | The withdrawal is larger than the unused budget. | Withdraw at most the available amount. |
| 19 | `TooManyOpenMatches` | The sponsor has as many open matches as the desk allows. | Wait for open matches to settle or refund. |
| 20 | `Paused` | The desk is paused. | Wait for the admin to unpause it. |
| 21 | `VoucherCallFailed` | The voucher contract refused the matching voucher. | Read the voucher contract's diagnostic event for its own error. |
| 22 | `ProviderNotEligible` | The clinic is not active in the registry. | Pick a voucher at an active clinic. |
| 23 | `ServiceUnavailable` | The clinic has paused this service. | Wait until the service is available again. |
| 24 | `MatchTooSmall` | The match works out to nothing. | Raise the ratio, or match a larger voucher. |
| 25 | `MathOverflow` | A counter would exceed what the token can represent. | Use smaller amounts; report it. |
| 26 | `CapExceeded` | The match would exceed the per-provider cap set in rules. | Lower the amount, raise the cap, or pick another clinic. |
| 27 | `NoPendingAdmin` | `accept_admin` was called with no nomination waiting. | Have the current admin call `propose_admin` first. |
| 28 | `RegionNotEligible` | The clinic does not operate in one of the sponsor's target regions, or it has not declared a region. | Pick a voucher at a clinic in a target region, or update the clinic's region. |
| 29 | `InvalidGeoRules` | The geographic targets are outside what the desk accepts, or there are too many to store. | Use supported geographic targets and stay within the desk's target limit. |
| 30 | `InvalidEpochConfig` | The epoch length is zero or longer than the desk allows. | Set an epoch length within the allowed range. |
| 31 | `CommitmentNotFound` | There is no commitment with that id. | Check the commitment id. |
| 32 | `InvalidSchedule` | The commitment schedule starts in the past, ends before it starts, or spans outside the allowed limits. | Provide a future start, a later end, and a span within the allowed limits. |
| 33 | `CommitmentNotActive` | The commitment is cancelled or finished, so it cannot be used. | Use an active commitment. |
| 34 | `TooManyCommitments` | The sponsor has as many commitments as one account may hold. | Wait for a commitment to finish or be cancelled before adding another. |
| 35 | `Reentrant` | A state-mutating entry point was re-entered before the outer call finished. | Do not call back into the sponsor contract from a token or hook. |
| 36 | `CampaignNotActive` | The match falls outside the campaign's `starts_at`/`ends_at` window. | Match only between the campaign's `starts_at` and `ends_at`. |
| 37 | `MatchExceedsShareCap` | The match would exceed `max_match_share_bps` of the matched voucher's own amount. | Match a smaller amount. |
| 38 | `NoWithdrawRequest` | `withdraw` was called during a notice period with no live request, or `cancel_withdraw_request` with nothing to cancel. | Call `request_withdraw` first and wait out the notice. |
| 39 | `WithdrawAmountMismatch` | The amount withdrawn does not match the amount requested. | Withdraw exactly the requested amount. |
| 40 | `WithdrawNoticeNotElapsed` | The withdrawal's notice period has not elapsed yet. | Wait until the notice period has passed. |
| 41 | `NoExpiryConfigured` | `reclaim_budget` was called on a campaign with no `ends_at`. | Set an `ends_at` on the campaign, or withdraw instead. |
| 42 | `CampaignNotExpired` | `reclaim_budget` was called before the campaign's `ends_at`. | Wait until after `ends_at`. |
| 43 | `CountryCapExceeded` | The sponsor has exceeded the per-country cap set in rules. | Fund vouchers in another country, or raise the cap. |
