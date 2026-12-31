#![no_std]
// A panic aborts the whole invocation with an opaque host error. Contract
// code must return a typed error instead, so both are denied outside tests.
// Tests keep them for brevity: they are fail-fast assertions, not contract
// behaviour.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! # SCI Healthcare — Sponsorship desk
//!
//! Lets a sponsor put a budget behind someone else's voucher. The sponsor
//! deposits a budget, sets the rules it wants, and the desk adds a *second*
//! voucher for the same care — funded by the sponsor — whenever a voucher
//! qualifies.
//!
//! ## Why a second voucher and not a bigger one
//!
//! The match is an ordinary voucher, created through the voucher contract
//! and escrowed there. Nothing about the care lifecycle is re-implemented
//! here: the clinic claims it, an attester confirms it, the funder can
//! dispute it, and the money is settled or refunded by the same code that
//! already handles every other voucher. This contract only decides *whether*
//! a match happens and *how much* it costs the sponsor.
//!
//! ## Why the money sits here
//!
//! The matching voucher is funded by this contract, so the sponsor's budget
//! is escrowed by the voucher contract exactly like a funder's own money.
//! The sponsor's budget is the difference between what it deposited and
//! what it has committed to matches; whatever is left can be withdrawn.
//!
//! ## What this contract is not
//!
//! It is not a source of care. A match never creates a claimable right on
//! its own: the money is only ever spent when the clinic delivers and an
//! attester confirms it, exactly as for any other voucher. The abuse cases
//! this design has to answer are written up in
//! the `sponsor` section of `docs/developers/contracts.md`.

mod events;
mod interfaces;
mod storage;
mod types;

#[cfg(test)]
mod test;

use sci_common as common;
use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contractimpl, token, vec, Address, BytesN, Env, IntoVal, MuxedAddress, String,
    Symbol, Vec,
};

pub use events::{
    AdminChanged, AdminProposed, BudgetDeposited, BudgetReclaimed, BudgetWithdrawn, CategoriesSet,
    CommitmentCancelled, CommitmentCompleted, CommitmentCreated, CommitmentEpochReleased,
    EpochConfigSet, GeoRulesSet, Initialized, MatchCreated, MatchRefunded, MatchSettled, RulesSet,
    WithdrawNoticeChanged, WithdrawRequestCancelled, WithdrawRequested,
};
pub use types::{
    Commitment, CommitmentEntry, Config, DataKey, EpochConfig, EpochStats, GeoRules, MatchRecord,
    OpenMatch, RegionTarget, Rules, SponsorAccount, SponsorDashboard, SponsorError, SponsorRank,
    Totals, WithdrawRequest, COMMITMENT_ENTRY_CANCELLED, COMMITMENT_ENTRY_COMPLETED,
    COMMITMENT_ENTRY_CREATED, COMMITMENT_ENTRY_EPOCH,
};

use interfaces::{RegistryClient, VoucherClient, VoucherError};
use storage::{
    append_ledger, available_of, committed_for_country, committed_for_provider, extend_instance,
    has_config, read_account, read_commitment, read_commitment_count, read_config,
    read_epoch_beneficiary, read_epoch_config, read_epoch_ranking, read_epoch_stats,
    read_geo_rules, read_ledger_count, read_ledger_entry, read_match, read_original_of,
    read_reserved, read_reserved_total, read_sponsor_commitments, read_totals,
    read_withdraw_notice, read_withdraw_request, record_movement, reduce_committed_for_country,
    reduce_committed_for_provider, write_account, write_commitment, write_commitment_count,
    write_config, write_epoch_beneficiary, write_epoch_config, write_epoch_ranking,
    write_epoch_stats, write_geo_rules, write_match, write_original_of, write_reserved,
    write_reserved_total, write_sponsor_commitments, write_totals, write_withdraw_notice,
    write_withdraw_request,
};

/// Basis points in one hundred per cent.
pub const BPS_DENOMINATOR: i128 = 10_000;
/// Ceiling on the match ratio: twenty times the matched amount.
pub const MAX_MATCH_BPS: u32 = 200_000;
/// Most matches one sponsor may have open at once.
///
/// An open match is one whose matching voucher has neither settled nor been
/// refunded. The desk checks each of them when the sponsor's books are next
/// touched, so the list is kept short enough for that to stay cheap.
pub const MAX_OPEN_MATCHES: u32 = 20;
/// Most `(country, region)` targets one sponsor may set.
///
/// The list is read on every match, so it is kept short enough for that to
/// stay cheap.
pub const MAX_GEO_TARGETS: u32 = 20;

/// Default length of one sponsorship epoch: seven days. Used until the admin
/// calls `set_epoch_config`.
pub const DEFAULT_EPOCH_SECS: u64 = 7 * 24 * 60 * 60;
/// Shortest epoch the admin may set. Shorter than an hour would let a sponsor
/// turn a commitment into a series of tiny releases faster than a reasonable
/// keeper can follow.
pub const MIN_EPOCH_SECS: u64 = 60 * 60;
/// Longest epoch the admin may set: one year.
pub const MAX_EPOCH_SECS: u64 = 365 * 24 * 60 * 60;

/// Most epochs one commitment may cover.
pub const MAX_COMMITMENT_EPOCHS: u32 = 52;
/// Most commitments one sponsor may hold.
pub const MAX_COMMITMENTS_PER_SPONSOR: u32 = 10;
/// Most epochs one `process_commitment` call may release.
///
/// A commitment that fell many epochs behind is caught up over several calls
/// rather than in one transaction that could exceed the host's limits.
pub const MAX_EPOCHS_PER_PROCESS: u32 = 12;

/// Most sponsors the leaderboard tracks for one epoch.
///
/// The ranking is re-sorted on every match, so it is bounded: past this many
/// sponsors, a new one is still counted in `epoch_stats` but is not ranked.
pub const MAX_LEADERBOARD_ENTRIES: u32 = 100;
/// Most leaderboard rows one call returns.
pub const MAX_LEADERBOARD_PAGE: u32 = 50;
/// Most commitment ledger entries one call returns.
pub const MAX_LEDGER_PAGE: u32 = 50;

/// The voucher's `VoucherStatus` as a number.
const VOUCHER_STATUS_FUNDED: u32 = 0;
const VOUCHER_STATUS_SETTLED: u32 = 3;
const VOUCHER_STATUS_REFUNDED: u32 = 5;

/// Feature bit: pausing deposits and matches (`set_paused`).
pub const FEATURE_PAUSE: u64 = 1 << 0;
/// Feature bit: per-provider sponsorship caps.
pub const FEATURE_PER_PROVIDER_CAP: u64 = 1 << 1;
/// Feature bit: reconciling open matches against the voucher contract.
pub const FEATURE_RECONCILE: u64 = 1 << 2;
/// Features enabled in this build, stored in instance storage as a bitfield.
pub const FEATURES: u64 = FEATURE_PAUSE | FEATURE_PER_PROVIDER_CAP | FEATURE_RECONCILE;

#[contract]
pub struct SponsorDesk;

#[contractimpl]
impl SponsorDesk {
    /// Sets the addresses this contract works with and its admin. Callable
    /// exactly once.
    ///
    /// The voucher and registry contracts must already exist and be
    /// initialised: this contract reads prices and countries from the
    /// registry and creates vouchers in the voucher contract.
    pub fn initialize(
        env: Env,
        admin: Address,
        registry: Address,
        voucher: Address,
        token: Address,
    ) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        if has_config(&env) {
            return Err(SponsorError::AlreadyInitialized);
        }
        write_config(
            &env,
            &Config {
                admin: admin.clone(),
                registry,
                voucher,
                token,
                paused: false,
            },
        );
        extend_instance(&env);
        common::write_contract_info(&env, FEATURES);
        Initialized { admin }.publish(&env);
        Ok(())
    }

    /// Adds to a sponsor's budget.
    ///
    /// The money moves from the sponsor's own account under the sponsor's own
    /// signature, into this contract, which holds it on the sponsor's
    /// behalf until it is matched or withdrawn.
    pub fn deposit(env: Env, sponsor: Address, amount: i128) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        let config = Self::read_config(&env)?;
        if config.paused {
            return Err(SponsorError::Paused);
        }
        sponsor.require_auth();
        if amount <= 0 {
            return Err(SponsorError::InvalidAmount);
        }

        // The money moves first: if the transfer fails, nothing is recorded.
        let desk = env.current_contract_address();
        token::Client::new(&env, &config.token).transfer(&sponsor, &desk, &amount);

        let mut account = read_account(&env, &sponsor);
        let mut totals = read_totals(&env);
        record_movement(&mut account, &mut totals, amount, 0, 0, 0)?;
        write_account(&env, &account);
        write_totals(&env, &totals);

        BudgetDeposited {
            sponsor,
            amount,
            available: available_of(&env, &account)?,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets the rules the desk applies to this sponsor's matches.
    ///
    /// The rules are the sponsor's own. They can be changed at any time; a
    /// match already made keeps the rules it was made under.
    pub fn set_rules(env: Env, sponsor: Address, rules: Rules) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        Self::read_config(&env)?;
        sponsor.require_auth();
        Self::check_rules(&rules)?;

        let mut account = read_account(&env, &sponsor);
        account.rules = rules.clone();
        write_account(&env, &account);

        RulesSet {
            sponsor,
            match_bps: rules.match_bps,
            cap_per_voucher: rules.cap_per_voucher,
            min_voucher_amount: rules.min_voucher_amount,
            min_voucher_age_secs: rules.min_voucher_age_secs,
            starts_at: rules.starts_at,
            ends_at: rules.ends_at,
            cap_per_provider: rules.cap_per_provider,
            cap_per_country: rules.cap_per_country,
            max_match_share_bps: rules.max_match_share_bps,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets the places a sponsor will match care in, down to a subdivision.
    ///
    /// Stored apart from `Rules`, so a sponsor whose rules were written before
    /// region targeting existed keeps working: no `GeoRules` means "match by
    /// country, as before". An empty list clears the geographic restriction.
    ///
    /// Each target is an ISO 3166-1 country code and either an ISO 3166-2
    /// subdivision code (`"LA"` for `NG-LA`) or an empty string for the whole
    /// country. A clinic qualifies when any target matches; a clinic that has
    /// not declared a region never matches a region-specific target.
    pub fn set_geo_rules(env: Env, sponsor: Address, rules: GeoRules) -> Result<(), SponsorError> {
        Self::read_config(&env)?;
        sponsor.require_auth();
        Self::check_geo_rules(&rules)?;

        write_geo_rules(&env, &sponsor, &rules);
        GeoRulesSet {
            sponsor,
            targets: rules.eligible_regions.len(),
            eligible_regions: rules.eligible_regions,
        }
        .publish(&env);
        Ok(())
    }

    /// Restricts this sponsor's matches to specific service categories.
    ///
    /// The codes refer to the registry's admin-managed category catalogue
    /// (for example a maternal-care or vaccination category). An empty list
    /// removes the restriction and lets any category qualify. The sponsor
    /// signs for its own rules.
    pub fn set_eligible_categories(
        env: Env,
        sponsor: Address,
        categories: Vec<u32>,
    ) -> Result<(), SponsorError> {
        Self::read_config(&env)?;
        sponsor.require_auth();
        storage::write_eligible_categories(&env, &sponsor, &categories);
        CategoriesSet {
            sponsor,
            categories,
        }
        .publish(&env);
        Ok(())
    }

    /// Matches a voucher: the sponsor's budget pays for a second voucher
    /// for the same care.
    ///
    /// The matching voucher is created by the voucher contract and funded by
    /// this contract, so it is escrowed, claimed, attested and settled like
    /// any other. It carries the same beneficiary, the same clinic and the
    /// same service as the voucher that was matched, and it expires with it.
    ///
    /// The two are linked both ways: `get_match` takes the voucher that was
    /// matched, `get_match_of` takes the matching voucher.
    ///
    /// Errors:
    ///
    /// - `RulesNotSet` — the sponsor has not set any rules.
    /// - `VoucherNotFound` — there is no such voucher.
    /// - `VoucherNotFunded` — the voucher is not `Funded`.
    /// - `VoucherExpired` — the voucher has expired.
    /// - `AlreadyMatched` — the voucher has already been matched.
    /// - `SelfMatchNotAllowed` — the sponsor funded the voucher itself, or
    ///   this contract did.
    /// - `CountryNotEligible`, `ServiceNotEligible` — the clinic or the
    ///   service is outside the sponsor's rules.
    /// - `VoucherTooNew`, `VoucherTooSmall` — the voucher is outside the
    ///   sponsor's rules.
    /// - `MatchBelowPrice` — the match is worth less than the service, and
    ///   a voucher cannot be funded below the price of the care it pays for.
    /// - `MatchExceedsShareCap` — the match would exceed `max_match_share_bps`
    ///   of the matched voucher's own amount.
    /// - `BudgetExhausted` — the sponsor's budget cannot cover the match.
    pub fn match_voucher(env: Env, sponsor: Address, voucher_id: u64) -> Result<u64, SponsorError> {
        let _guard = common::enter(&env)?;
        let config = Self::read_config(&env)?;
        if config.paused {
            return Err(SponsorError::Paused);
        }
        sponsor.require_auth();

        let mut account = read_account(&env, &sponsor);
        let mut totals = read_totals(&env);

        let rules = account.rules.clone();
        if rules.match_bps == 0 {
            return Err(SponsorError::RulesNotSet);
        }

        if read_match(&env, voucher_id).is_some() {
            return Err(SponsorError::AlreadyMatched);
        }

        let vouchers = VoucherClient::new(&env, &config.voucher);
        let (
            beneficiary_ref,
            funder,
            provider,
            service_code,
            amount,
            status,
            created_at,
            expires_at,
        ) = vouchers
            .voucher_summary(&voucher_id)
            .ok_or(SponsorError::VoucherNotFound)?;

        if status != VOUCHER_STATUS_FUNDED {
            return Err(SponsorError::VoucherNotFunded);
        }
        let now = env.ledger().timestamp();
        if expires_at <= now {
            return Err(SponsorError::VoucherExpired);
        }

        // The sponsor may not match a voucher it funded itself, and may not
        // match one this contract funded: either way the match would pay the
        // payer of the match.
        let desk = env.current_contract_address();
        if funder == sponsor || funder == desk {
            return Err(SponsorError::SelfMatchNotAllowed);
        }

        if (rules.starts_at > 0 && now < rules.starts_at)
            || (rules.ends_at > 0 && now > rules.ends_at)
        {
            return Err(SponsorError::CampaignNotActive);
        }
        if now.saturating_sub(created_at) < rules.min_voucher_age_secs {
            return Err(SponsorError::VoucherTooNew);
        }
        if amount < rules.min_voucher_amount {
            return Err(SponsorError::VoucherTooSmall);
        }

        // The clinic has to be in one of the sponsor's countries, and the
        // service has to be one the sponsor matches. What the clinic is
        // allowed to bill for, and what the service costs, is the voucher
        // contract's business: it checks the price and the clinic's status
        // when it creates the matching voucher, and its answer comes back
        // as a typed error.
        let country = RegistryClient::new(&env, &config.registry).get_provider_country(&provider);
        if !rules.eligible_countries.is_empty() && !rules.eligible_countries.contains(&country) {
            return Err(SponsorError::CountryNotEligible);
        }
        // Geographic targeting set with `set_geo_rules` narrows the country
        // filter, down to a subdivision. A sponsor that never set it keeps the
        // country-only behaviour it had before regions existed.
        if let Some(geo) = read_geo_rules(&env, &sponsor) {
            if !geo.eligible_regions.is_empty() {
                Self::require_region_eligible(&env, &config, &geo, &provider)?;
            }
        }
        if !rules.eligible_providers.is_empty() && !rules.eligible_providers.contains(&provider) {
            return Err(SponsorError::ProviderNotEligible);
        }
        if !rules.eligible_service_codes.is_empty()
            && !rules.eligible_service_codes.contains(service_code)
        {
            return Err(SponsorError::ServiceNotEligible);
        }
        // Category restrictions use the registry's service-category metadata:
        // the code must be in the sponsor's list and active in the registry.
        let eligible_categories = storage::read_eligible_categories(&env, &sponsor);
        if !eligible_categories.is_empty() {
            if !eligible_categories.contains(service_code) {
                return Err(SponsorError::ServiceNotEligible);
            }
            if !RegistryClient::new(&env, &config.registry).is_category_active(&service_code) {
                return Err(SponsorError::ServiceNotEligible);
            }
        }

        let match_amount = Self::match_amount(amount, &rules)?;
        if match_amount <= 0 {
            return Err(SponsorError::MatchTooSmall);
        }

        // A match may never exceed the sponsor's configured share of the
        // matched voucher's own amount, so the original funder always keeps
        // at least that much of the total funding. Unlike `cap_per_voucher`
        // (a fixed amount), this scales with the voucher, and exceeding it
        // is refused outright rather than clamped.
        if rules.max_match_share_bps > 0 {
            let share_cap = amount
                .checked_mul(rules.max_match_share_bps as i128)
                .ok_or(SponsorError::MathOverflow)?
                .checked_div(BPS_DENOMINATOR)
                .ok_or(SponsorError::MathOverflow)?;
            if match_amount > share_cap {
                return Err(SponsorError::MatchExceedsShareCap);
            }
        }

        let available = Self::budget_for(&env, &config, &mut account, &mut totals, match_amount)?;
        if available < match_amount {
            return Err(SponsorError::BudgetExhausted);
        }
        if account.open_matches.len() >= MAX_OPEN_MATCHES {
            return Err(SponsorError::TooManyOpenMatches);
        }

        if rules.cap_per_provider > 0 {
            let mut committed = storage::committed_for_provider(&account, &provider);
            let over_cap = match committed.checked_add(match_amount) {
                Some(total) => total > rules.cap_per_provider,
                None => true,
            };
            if over_cap {
                Self::reconcile(&env, &config, &mut account, &mut totals)?;
                committed = storage::committed_for_provider(&account, &provider);
            }
            let next = committed
                .checked_add(match_amount)
                .ok_or(SponsorError::MathOverflow)?;
            if next > rules.cap_per_provider {
                return Err(SponsorError::CapExceeded);
            }
        }
        if rules.cap_per_country > 0 {
            let mut committed = storage::committed_for_country(&account, &country);
            let over_cap = match committed.checked_add(match_amount) {
                Some(total) => total > rules.cap_per_country,
                None => true,
            };
            if over_cap {
                Self::reconcile(&env, &config, &mut account, &mut totals)?;
                committed = storage::committed_for_country(&account, &country);
            }
            let next = committed
                .checked_add(match_amount)
                .ok_or(SponsorError::MathOverflow)?;
            if next > rules.cap_per_country {
                return Err(SponsorError::CountryCapExceeded);
            }
        }
        // Track the committed value per provider and per country.
        // The total `account.committed` is increased by `record_movement` below.
        storage::add_committed_for_provider(&mut account, &env, provider.clone(), match_amount)?;
        storage::add_committed_for_country(&mut account, &env, country.clone(), match_amount)?;

        // The matching voucher, funded by this contract and escrowed by the
        // voucher contract.
        let matched_id = Self::create_matching_voucher(
            &env,
            &config,
            &beneficiary_ref,
            &provider,
            service_code,
            match_amount,
            expires_at,
        )?;

        let record = MatchRecord {
            original_voucher_id: voucher_id,
            matched_voucher_id: matched_id,
            sponsor: sponsor.clone(),
            amount: match_amount,
            provider: provider.clone(),
            service_code,
            matched_at: now,
        };
        write_match(&env, &record);
        write_original_of(&env, matched_id, voucher_id);

        account.open_matches.push_back(OpenMatch {
            matched_voucher_id: matched_id,
            amount: match_amount,
        });
        record_movement(&mut account, &mut totals, 0, match_amount, 0, 0)?;
        write_account(&env, &account);
        write_totals(&env, &totals);

        // Dashboard counters: cumulative matched amount and unique
        // beneficiaries reached by this sponsor.
        let total_matched = storage::read_total_matched(&env, &sponsor)
            .checked_add(match_amount)
            .ok_or(SponsorError::MathOverflow)?;
        storage::write_total_matched(&env, &sponsor, total_matched);
        let mut beneficiaries = storage::read_beneficiaries(&env, &sponsor);
        if !beneficiaries.contains(beneficiary_ref.clone()) {
            beneficiaries.push_back(beneficiary_ref.clone());
            storage::write_beneficiaries(&env, &sponsor, &beneficiaries);
        }

        // Epoch stats and leaderboard: counted once the books are written, so
        // a match that failed above is never ranked.
        Self::record_epoch_match(&env, &sponsor, &beneficiary_ref, match_amount, now)?;

        MatchCreated {
            sponsor,
            original_voucher_id: voucher_id,
            matched_voucher_id: matched_id,
            provider,
            service_code,
            amount: match_amount,
            matched_at: now,
        }
        .publish(&env);
        Ok(matched_id)
    }

    /// Sets how long a sponsor must wait between requesting and completing a
    /// withdrawal. `0` restores immediate withdrawals. Admin only.
    pub fn set_withdraw_notice(
        env: Env,
        admin: Address,
        notice_secs: u64,
    ) -> Result<(), SponsorError> {
        Self::require_admin(&env, &admin)?;
        write_withdraw_notice(&env, notice_secs);
        WithdrawNoticeChanged { admin, notice_secs }.publish(&env);
        Ok(())
    }

    /// Starts the notice period for withdrawing `amount` from the sponsor's
    /// unused budget. The money is still available for matches until the
    /// withdrawal completes; completing it checks the budget again, so a
    /// sponsor cannot pull funds out from under a match made during notice.
    pub fn request_withdraw(env: Env, sponsor: Address, amount: i128) -> Result<(), SponsorError> {
        let config = Self::read_config(&env)?;
        sponsor.require_auth();
        if amount <= 0 {
            return Err(SponsorError::InvalidAmount);
        }
        let mut account = read_account(&env, &sponsor);
        let mut totals = read_totals(&env);
        let mut available = available_of(&env, &account)?;
        if amount > available {
            Self::reconcile(&env, &config, &mut account, &mut totals)?;
            write_account(&env, &account);
            write_totals(&env, &totals);
            available = available_of(&env, &account)?;
        }
        if amount > available {
            return Err(SponsorError::WithdrawExceedsBudget);
        }
        let unlock_at = env
            .ledger()
            .timestamp()
            .checked_add(read_withdraw_notice(&env))
            .ok_or(SponsorError::MathOverflow)?;
        write_withdraw_request(&env, &sponsor, Some(&WithdrawRequest { amount, unlock_at }));
        WithdrawRequested {
            sponsor,
            amount,
            unlock_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Cancels a pending withdrawal request.
    pub fn cancel_withdraw_request(env: Env, sponsor: Address) -> Result<(), SponsorError> {
        sponsor.require_auth();
        if read_withdraw_request(&env, &sponsor).is_none() {
            return Err(SponsorError::NoWithdrawRequest);
        }
        write_withdraw_request(&env, &sponsor, None);
        WithdrawRequestCancelled { sponsor }.publish(&env);
        Ok(())
    }

    /// Gives the sponsor back money it has not matched.
    ///
    /// Only the unused budget can be withdrawn: money that is escrowed in a
    /// matching voucher is not the sponsor's to take back while the care
    /// could still be delivered. When a notice period is configured, the
    /// sponsor must call `request_withdraw` first and wait until `unlock_at`.
    pub fn withdraw(env: Env, sponsor: Address, amount: i128) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        let config = Self::read_config(&env)?;
        sponsor.require_auth();
        if amount <= 0 {
            return Err(SponsorError::InvalidAmount);
        }

        let notice_secs = read_withdraw_notice(&env);
        if notice_secs > 0 {
            let request =
                read_withdraw_request(&env, &sponsor).ok_or(SponsorError::NoWithdrawRequest)?;
            if request.amount != amount {
                return Err(SponsorError::WithdrawAmountMismatch);
            }
            if env.ledger().timestamp() < request.unlock_at {
                return Err(SponsorError::WithdrawNoticeNotElapsed);
            }
        }

        let mut account = read_account(&env, &sponsor);
        let mut totals = read_totals(&env);
        // A refunded match is money that came back: it is unused budget
        // again. The books are brought up to date when the budget looks too
        // small for this withdrawal, which is the only time it can matter.
        let mut available = available_of(&env, &account)?;
        if amount > available {
            Self::reconcile(&env, &config, &mut account, &mut totals)?;
            available = available_of(&env, &account)?;
        }
        if amount > available {
            return Err(SponsorError::WithdrawExceedsBudget);
        }

        let desk = env.current_contract_address();
        token::Client::new(&env, &config.token).transfer(&desk, &sponsor, &amount);

        record_movement(&mut account, &mut totals, 0, 0, 0, amount)?;
        write_account(&env, &account);
        write_totals(&env, &totals);
        if notice_secs > 0 {
            write_withdraw_request(&env, &sponsor, None);
        }

        BudgetWithdrawn {
            sponsor,
            amount,
            available: available_of(&env, &account)?,
        }
        .publish(&env);
        Ok(())
    }

    /// Lets a sponsor pull back whatever of its budget is still unmatched
    /// once its configured campaign expiry (`rules.ends_at`) has passed.
    ///
    /// This is `withdraw` narrowed to a single, auditable sweep for a
    /// finished campaign: it always reclaims everything currently unmatched
    /// (the books are brought up to date first, exactly as `withdraw`
    /// does) and publishes a dedicated `budget_reclaimed` event so the
    /// indexer can tell a campaign wind-down from an ordinary withdrawal.
    /// Money already committed to an open or settled match is untouched —
    /// `available_of` never counts it, so a match made before the expiry
    /// keeps its escrow regardless of what happens to the rest of the
    /// sponsor's budget.
    ///
    /// Errors:
    ///
    /// - `NoExpiryConfigured` — the sponsor has not set `rules.ends_at`
    ///   (it reads `0`, the default for a sponsor with no rules or with
    ///   rules that never set an end).
    /// - `CampaignNotExpired` — `ends_at` has not passed yet.
    pub fn reclaim_expired_budget(env: Env, sponsor: Address) -> Result<i128, SponsorError> {
        let config = Self::read_config(&env)?;
        sponsor.require_auth();

        let mut account = read_account(&env, &sponsor);
        let mut totals = read_totals(&env);

        let ends_at = account.rules.ends_at;
        if ends_at == 0 {
            return Err(SponsorError::NoExpiryConfigured);
        }
        if env.ledger().timestamp() <= ends_at {
            return Err(SponsorError::CampaignNotExpired);
        }

        Self::reconcile(&env, &config, &mut account, &mut totals)?;
        let available = available_of(&env, &account)?;
        if available <= 0 {
            return Ok(0);
        }

        let desk = env.current_contract_address();
        token::Client::new(&env, &config.token).transfer(&desk, &sponsor, &available);

        record_movement(&mut account, &mut totals, 0, 0, 0, available)?;
        write_account(&env, &account);
        write_totals(&env, &totals);

        BudgetReclaimed {
            sponsor,
            amount: available,
            available: 0,
        }
        .publish(&env);
        Ok(available)
    }

    /// Brings a sponsor's books up to date with the matching vouchers that
    /// have since settled or been refunded.
    ///
    /// A settled match is money that became care: it stays spent. A refunded
    /// match is money that came back: it is available again. The desk cannot
    /// see a refund happen, so it checks the matching vouchers themselves.
    ///
    /// Permissionless: anyone may call it, and `match_voucher` and
    /// `withdraw` call it for the sponsor they are acting for.
    pub fn reconcile_sponsor(env: Env, sponsor: Address) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        let config = Self::read_config(&env)?;
        let mut account = read_account(&env, &sponsor);
        let mut totals = read_totals(&env);
        Self::reconcile(&env, &config, &mut account, &mut totals)?;
        write_account(&env, &account);
        write_totals(&env, &totals);
        Ok(())
    }

    /// Sets the length of one sponsorship epoch and when the first began.
    ///
    /// One definition, used by recurring commitments and by the leaderboard.
    /// Changing it does not move money: a commitment records the epoch index
    /// it starts at, and `process_commitment` keeps releasing the epochs it
    /// has left. Admin only.
    pub fn set_epoch_config(
        env: Env,
        admin: Address,
        epoch_secs: u64,
        epoch_start: u64,
    ) -> Result<(), SponsorError> {
        Self::require_admin(&env, &admin)?;
        if !(MIN_EPOCH_SECS..=MAX_EPOCH_SECS).contains(&epoch_secs) {
            return Err(SponsorError::InvalidEpochConfig);
        }
        let config = EpochConfig {
            epoch_secs,
            epoch_start,
        };
        write_epoch_config(&env, &config);
        EpochConfigSet {
            admin,
            epoch_secs,
            epoch_start,
        }
        .publish(&env);
        Ok(())
    }

    /// Creates a recurring commitment and reserves its whole schedule up
    /// front.
    ///
    /// The sponsor reserves `amount_per_epoch * epochs` from its available
    /// budget, where `epochs` is how many epochs fit between `start_at` and
    /// `end_at`. Reserved money is not matchable and not withdrawable until
    /// `process_commitment` releases each epoch, so a commitment can never
    /// spend money twice.
    ///
    /// **Nothing runs on a schedule.** Soroban contracts do not execute by
    /// themselves: an external caller must invoke `process_commitment` after
    /// each epoch boundary. It is permissionless and idempotent, so anyone can
    /// call it as often as needed.
    ///
    /// Errors:
    ///
    /// - `RulesNotSet` — the sponsor has no matching rules yet.
    /// - `InvalidAmount` — `amount_per_epoch` is not positive.
    /// - `InvalidSchedule` — the span is in the past, empty, too long, or
    ///   covers more than `MAX_COMMITMENT_EPOCHS` epochs.
    /// - `BudgetExhausted` — the reservation is larger than the unused budget.
    /// - `TooManyCommitments` — the sponsor already holds
    ///   `MAX_COMMITMENTS_PER_SPONSOR`.
    pub fn create_commitment(
        env: Env,
        sponsor: Address,
        amount_per_epoch: i128,
        start_at: u64,
        end_at: u64,
    ) -> Result<u64, SponsorError> {
        let config = Self::read_config(&env)?;
        if config.paused {
            return Err(SponsorError::Paused);
        }
        sponsor.require_auth();

        let account = read_account(&env, &sponsor);
        if account.rules.match_bps == 0 {
            return Err(SponsorError::RulesNotSet);
        }
        if amount_per_epoch <= 0 {
            return Err(SponsorError::InvalidAmount);
        }

        let now = env.ledger().timestamp();
        if start_at < now || end_at <= start_at {
            return Err(SponsorError::InvalidSchedule);
        }
        let epoch_config = read_epoch_config(&env);
        let start_epoch = epoch_config.epoch_of(start_at);
        // The first release belongs to the epoch `start_at` falls in, so the
        // span is measured from that epoch's start, not from `start_at`.
        let first_epoch_start = epoch_config.starts_at(start_epoch);
        let span = end_at.saturating_sub(first_epoch_start);
        let covered = span / epoch_config.epoch_secs;
        let epochs = if covered == 0 {
            1u64
        } else if !span.is_multiple_of(epoch_config.epoch_secs) {
            covered.saturating_add(1)
        } else {
            covered
        };
        if epochs == 0 || epochs > MAX_COMMITMENT_EPOCHS as u64 {
            return Err(SponsorError::InvalidSchedule);
        }
        let epochs = epochs as u32;

        let total = amount_per_epoch
            .checked_mul(epochs as i128)
            .ok_or(SponsorError::MathOverflow)?;
        let available = available_of(&env, &account)?;
        if total > available {
            return Err(SponsorError::BudgetExhausted);
        }

        let mut commitment_ids = read_sponsor_commitments(&env, &sponsor);
        if commitment_ids.len() >= MAX_COMMITMENTS_PER_SPONSOR {
            return Err(SponsorError::TooManyCommitments);
        }

        let id = read_commitment_count(&env);
        let next_id = id.checked_add(1).ok_or(SponsorError::MathOverflow)?;
        let commitment = Commitment {
            id,
            sponsor: sponsor.clone(),
            amount_per_epoch,
            start_at,
            end_at,
            start_epoch,
            epochs,
            next_epoch: 0,
            reserved: total,
            cancelled: false,
            completed: false,
            created_at: now,
        };
        write_commitment(&env, &commitment);
        write_commitment_count(&env, next_id);

        commitment_ids.push_back(id);
        write_sponsor_commitments(&env, &sponsor, &commitment_ids);

        Self::move_reserved(&env, &sponsor, total)?;
        append_ledger(
            &env,
            &sponsor,
            &CommitmentEntry {
                commitment_id: id,
                sponsor: sponsor.clone(),
                epoch: start_epoch,
                amount: total,
                kind: COMMITMENT_ENTRY_CREATED,
                at: now,
            },
        )?;

        CommitmentCreated {
            sponsor,
            commitment_id: id,
            amount_per_epoch,
            epochs,
            reserved: total,
            start_at,
            end_at,
        }
        .publish(&env);
        Ok(id)
    }

    /// Releases every epoch of a commitment that has already begun.
    ///
    /// Permissionless and idempotent: each epoch is released once, and a
    /// second call in the same epoch releases nothing. At most
    /// `MAX_EPOCHS_PER_PROCESS` epochs are released per call, so a commitment
    /// that fell behind is caught up over several calls instead of one.
    /// Returns how many epochs this call released.
    ///
    /// **A caller has to invoke this.** Soroban has no scheduled execution;
    /// a keeper or the app calls it after each epoch boundary.
    pub fn process_commitment(env: Env, commitment_id: u64) -> Result<u32, SponsorError> {
        let config = Self::read_config(&env)?;
        if config.paused {
            return Err(SponsorError::Paused);
        }
        let mut commitment =
            read_commitment(&env, commitment_id).ok_or(SponsorError::CommitmentNotFound)?;
        if commitment.cancelled || commitment.completed {
            // Nothing to do, and nothing wrong: a keeper that retries a
            // finished commitment must not turn that into an error.
            return Ok(0);
        }

        let now = env.ledger().timestamp();
        if now < commitment.start_at {
            return Ok(0);
        }
        let epoch_config = read_epoch_config(&env);
        let current_epoch = epoch_config.epoch_of(now);
        let sponsor = commitment.sponsor.clone();
        let mut released = 0u32;

        while released < MAX_EPOCHS_PER_PROCESS && commitment.next_epoch < commitment.epochs {
            let epoch = commitment.start_epoch.saturating_add(commitment.next_epoch);
            if epoch > current_epoch {
                break;
            }
            // The money leaves the reservation and becomes available budget:
            // `available_of` subtracts what is reserved, so this single write
            // is what releases it.
            commitment.reserved = commitment
                .reserved
                .checked_sub(commitment.amount_per_epoch)
                .ok_or(SponsorError::MathOverflow)?;
            commitment.next_epoch = commitment.next_epoch.saturating_add(1);
            Self::move_reserved(&env, &sponsor, -commitment.amount_per_epoch)?;
            append_ledger(
                &env,
                &sponsor,
                &CommitmentEntry {
                    commitment_id,
                    sponsor: sponsor.clone(),
                    epoch,
                    amount: commitment.amount_per_epoch,
                    kind: COMMITMENT_ENTRY_EPOCH,
                    at: now,
                },
            )?;
            CommitmentEpochReleased {
                sponsor: sponsor.clone(),
                commitment_id,
                epoch,
                amount: commitment.amount_per_epoch,
                reserved: commitment.reserved,
            }
            .publish(&env);
            released = released.saturating_add(1);
        }

        if commitment.next_epoch >= commitment.epochs && !commitment.completed {
            commitment.completed = true;
            append_ledger(
                &env,
                &sponsor,
                &CommitmentEntry {
                    commitment_id,
                    sponsor: sponsor.clone(),
                    epoch: commitment.start_epoch.saturating_add(commitment.epochs),
                    amount: 0,
                    kind: COMMITMENT_ENTRY_COMPLETED,
                    at: now,
                },
            )?;
            CommitmentCompleted {
                sponsor,
                commitment_id,
                epochs: commitment.epochs,
            }
            .publish(&env);
        }

        write_commitment(&env, &commitment);
        Ok(released)
    }

    /// Cancels a commitment and returns everything it still has reserved to
    /// the sponsor's available budget. Sponsor only.
    pub fn cancel_commitment(
        env: Env,
        sponsor: Address,
        commitment_id: u64,
    ) -> Result<(), SponsorError> {
        Self::read_config(&env)?;
        sponsor.require_auth();

        let mut commitment =
            read_commitment(&env, commitment_id).ok_or(SponsorError::CommitmentNotFound)?;
        if commitment.sponsor != sponsor {
            return Err(SponsorError::NotAuthorized);
        }
        if commitment.cancelled || commitment.completed {
            return Err(SponsorError::CommitmentNotActive);
        }

        let released = commitment.reserved;
        commitment.reserved = 0;
        commitment.cancelled = true;
        Self::move_reserved(&env, &sponsor, -released)?;

        let now = env.ledger().timestamp();
        append_ledger(
            &env,
            &sponsor,
            &CommitmentEntry {
                commitment_id,
                sponsor: sponsor.clone(),
                epoch: commitment.start_epoch.saturating_add(commitment.next_epoch),
                amount: released,
                kind: COMMITMENT_ENTRY_CANCELLED,
                at: now,
            },
        )?;
        write_commitment(&env, &commitment);

        CommitmentCancelled {
            sponsor,
            commitment_id,
            released,
        }
        .publish(&env);
        Ok(())
    }

    /// Nominates a new admin. The nominee has to accept before the role
    /// moves, so a typo cannot hand it to an address nobody controls.
    pub fn propose_admin(env: Env, admin: Address, new_admin: Address) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        Self::require_admin(&env, &admin)?;
        common::propose_admin(&env, &DataKey::PendingAdmin, &new_admin);
        AdminProposed {
            admin,
            pending_admin: new_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// The nominated address accepts and becomes admin.
    pub fn accept_admin(env: Env, new_admin: Address) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        let new_admin = common::take_pending_admin(&env, &DataKey::PendingAdmin, &new_admin)?;
        let mut config = Self::read_config(&env)?;
        config.admin = new_admin.clone();
        write_config(&env, &config);
        AdminChanged { new_admin }.publish(&env);
        Ok(())
    }

    /// Pauses or unpauses the desk. While paused, deposits and matches are
    /// rejected for everyone. Withdrawals keep working: pausing stops money
    /// going out, it does not trap money already here.
    pub fn set_paused(env: Env, admin: Address, paused: bool) -> Result<(), SponsorError> {
        let _guard = common::enter(&env)?;
        let mut config = Self::require_admin(&env, &admin)?;
        config.paused = paused;
        write_config(&env, &config);
        Ok(())
    }

    // ----- views -----

    pub fn get_config(env: Env) -> Result<Config, SponsorError> {
        Self::read_config(&env)
    }

    /// One sponsor's budget and rules.
    ///
    /// A sponsor that has never used the desk reads as an empty account
    /// rather than an error: it simply has no budget and no rules yet.
    pub fn get_sponsor(env: Env, sponsor: Address) -> Result<SponsorAccount, SponsorError> {
        Self::read_config(&env)?;
        Ok(read_account(&env, &sponsor))
    }

    /// The rules a sponsor set, if any.
    pub fn get_rules(env: Env, sponsor: Address) -> Result<Option<Rules>, SponsorError> {
        Self::read_config(&env)?;
        let rules = read_account(&env, &sponsor).rules;
        if rules.match_bps == 0 {
            return Ok(None);
        }
        Ok(Some(rules))
    }

    /// One read for a sponsor dashboard: matched total, remaining budget,
    /// beneficiaries reached and the active rules.
    pub fn get_sponsor_dashboard(
        env: Env,
        sponsor: Address,
    ) -> Result<SponsorDashboard, SponsorError> {
        Self::read_config(&env)?;
        let account = read_account(&env, &sponsor);
        let remaining_budget = available_of(&env, &account)?;
        let beneficiaries = storage::read_beneficiaries(&env, &sponsor);
        Ok(SponsorDashboard {
            total_matched: storage::read_total_matched(&env, &sponsor),
            remaining_budget,
            beneficiaries_reached: beneficiaries.len(),
            active_rules: account.rules,
            eligible_categories: storage::read_eligible_categories(&env, &sponsor),
        })
    }

    /// Alias for `get_sponsor_dashboard`.
    pub fn sponsor_dashboard(env: Env, sponsor: Address) -> Result<SponsorDashboard, SponsorError> {
        Self::get_sponsor_dashboard(env, sponsor)
    }

    /// The service categories this sponsor restricts matches to.
    pub fn get_eligible_categories(env: Env, sponsor: Address) -> Result<Vec<u32>, SponsorError> {
        Self::read_config(&env)?;
        Ok(storage::read_eligible_categories(&env, &sponsor))
    }

    /// The sponsor's unused budget: what it can still match with, or
    /// withdraw.
    pub fn available_budget(env: Env, sponsor: Address) -> Result<i128, SponsorError> {
        Self::read_config(&env)?;
        available_of(&env, &read_account(&env, &sponsor))
    }

    /// The match a voucher received, if any.
    pub fn get_match(
        env: Env,
        original_voucher_id: u64,
    ) -> Result<Option<MatchRecord>, SponsorError> {
        Ok(read_match(&env, original_voucher_id))
    }

    /// The sponsor's committed exposure for a clinic and its country.
    ///
    /// Returns `(committed_to_provider, committed_to_country)`, the running
    /// totals the per-clinic and per-country caps are checked against. The
    /// caps themselves are in `get_rules`.
    pub fn get_exposure(
        env: Env,
        sponsor: Address,
        provider: Address,
    ) -> Result<(i128, i128), SponsorError> {
        let config = Self::read_config(&env)?;
        let account = read_account(&env, &sponsor);
        let country = RegistryClient::new(&env, &config.registry).get_provider_country(&provider);
        Ok((
            committed_for_provider(&account, &provider),
            committed_for_country(&account, &country),
        ))
    }

    /// The match a matching voucher belongs to, if any.
    pub fn get_match_of(
        env: Env,
        matched_voucher_id: u64,
    ) -> Result<Option<MatchRecord>, SponsorError> {
        let Some(original_voucher_id) = read_original_of(&env, matched_voucher_id) else {
            return Ok(None);
        };
        Ok(read_match(&env, original_voucher_id))
    }

    /// Read-only solvency check: `(available_budget, token_balance)`.
    ///
    /// `available_budget` is every sponsor's unused budget added together.
    /// `token_balance` is this contract's actual balance of the settlement
    /// token. The two are equal when the accounting is right; a balance that
    /// is larger means a matching voucher was refunded and the books have
    /// not been reconciled yet.
    ///
    /// No authorisation: anyone may run the check.
    pub fn budget_summary(env: Env) -> Result<(i128, i128), SponsorError> {
        let config = Self::read_config(&env)?;
        let totals = read_totals(&env);
        // Reserved commitment funds are still held here, so they count in
        // the balance; `available` is what is left to match or withdraw.
        let available = totals
            .deposited
            .checked_sub(totals.committed)
            .and_then(|v| v.checked_add(totals.refunded))
            .and_then(|v| v.checked_sub(totals.withdrawn))
            .and_then(|v| v.checked_sub(read_reserved_total(&env)))
            .ok_or(SponsorError::MathOverflow)?;
        let balance =
            token::Client::new(&env, &config.token).balance(&env.current_contract_address());
        Ok((available, balance))
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        common::read_pending_admin(&env, &DataKey::PendingAdmin)
    }

    /// Seconds a sponsor must wait before a requested withdrawal completes.
    pub fn get_withdraw_notice(env: Env) -> u64 {
        read_withdraw_notice(&env)
    }

    /// A sponsor's pending withdrawal request, if any.
    pub fn get_withdraw_request(env: Env, sponsor: Address) -> Option<WithdrawRequest> {
        read_withdraw_request(&env, &sponsor)
    }

    /// One sponsor's matched total and unique beneficiary count for an epoch.
    ///
    /// A sponsor that matched nothing in the epoch reads zero for both, so a
    /// caller never has to tell "no stats" from "no matches".
    pub fn epoch_stats(env: Env, epoch: u32, sponsor: Address) -> Result<EpochStats, SponsorError> {
        Self::read_config(&env)?;
        Ok(read_epoch_stats(&env, epoch, &sponsor))
    }

    /// The epoch the current ledger time falls in.
    pub fn current_epoch(env: Env) -> u32 {
        let now = env.ledger().timestamp();
        read_epoch_config(&env).epoch_of(now)
    }

    /// The configured epoch length and the time epoch 0 began.
    pub fn get_epoch_config(env: Env) -> EpochConfig {
        read_epoch_config(&env)
    }

    /// A sponsor's geographic targets, if it set any.
    pub fn get_geo_rules(env: Env, sponsor: Address) -> Option<GeoRules> {
        read_geo_rules(&env, &sponsor)
    }

    /// One commitment, by id.
    pub fn get_commitment(env: Env, id: u64) -> Option<Commitment> {
        read_commitment(&env, id)
    }

    /// The commitment ids a sponsor holds, oldest first.
    pub fn commitments_of(env: Env, sponsor: Address) -> Vec<u64> {
        read_sponsor_commitments(&env, &sponsor)
    }

    /// Budget a sponsor has reserved for its commitments and not yet
    /// released. It can be neither withdrawn nor matched away.
    pub fn reserved_budget(env: Env, sponsor: Address) -> i128 {
        read_reserved(&env, &sponsor)
    }

    /// The ranked sponsors for one epoch, best first, paged by `start` and
    /// `limit`.
    ///
    /// `limit` is capped at `MAX_LEADERBOARD_PAGE` so one read cannot exceed
    /// host limits. Only the first `MAX_LEADERBOARD_ENTRIES` sponsors of an
    /// epoch are ranked; one that joined after that still reads its own
    /// numbers from `epoch_stats`.
    pub fn leaderboard(
        env: Env,
        epoch: u32,
        start: u32,
        limit: u32,
    ) -> Result<Vec<SponsorRank>, SponsorError> {
        Self::read_config(&env)?;
        let ranking = read_epoch_ranking(&env, epoch);
        let total = ranking.len();
        let mut rows = Vec::new(&env);
        if start >= total {
            return Ok(rows);
        }
        let capped = limit.min(MAX_LEADERBOARD_PAGE);
        let end = start.saturating_add(capped).min(total);
        for index in start..end {
            let sponsor = ranking.get_unchecked(index);
            let stats = read_epoch_stats(&env, epoch, &sponsor);
            rows.push_back(SponsorRank {
                rank: index.saturating_add(1),
                sponsor,
                matched: stats.matched,
                beneficiaries: stats.beneficiaries,
            });
        }
        Ok(rows)
    }

    /// One sponsor's commitment ledger, oldest first, paged by `start` and
    /// `limit`.
    ///
    /// Every reservation, epoch release, cancellation and completion is
    /// recorded, so a sponsor can account for its committed budget without
    /// trusting an indexer. `limit` is capped at `MAX_LEDGER_PAGE`.
    pub fn commitment_ledger(
        env: Env,
        sponsor: Address,
        start: u32,
        limit: u32,
    ) -> Result<Vec<CommitmentEntry>, SponsorError> {
        Self::read_config(&env)?;
        let total = read_ledger_count(&env, &sponsor);
        let mut entries = Vec::new(&env);
        if start >= total {
            return Ok(entries);
        }
        let capped = limit.min(MAX_LEDGER_PAGE);
        let end = start.saturating_add(capped).min(total);
        for index in start..end {
            if let Some(entry) = read_ledger_entry(&env, &sponsor, index) {
                entries.push_back(entry);
            }
        }
        Ok(entries)
    }

    /// How many entries one sponsor's commitment ledger holds.
    pub fn commitment_ledger_count(env: Env, sponsor: Address) -> Result<u32, SponsorError> {
        Self::read_config(&env)?;
        Ok(read_ledger_count(&env, &sponsor))
    }

    /// Crate version this contract was built from, e.g. `"0.2.0"`.
    ///
    /// Lets integrators and the indexer tell deployments apart without
    /// comparing wasm hashes.
    pub fn version(env: Env) -> String {
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    }

    /// Numeric contract version and the bitfield of enabled features.
    ///
    /// Written to instance storage when the desk is initialised. External
    /// tools and the indexer read it to see which build and optional features
    /// a deployment runs. No signature is required.
    pub fn contract_info(env: Env) -> common::ContractInfo {
        common::read_contract_info(&env, FEATURES)
    }

    // ----- internal -----

    fn read_config(env: &Env) -> Result<Config, SponsorError> {
        read_config(env)
    }

    fn require_admin(env: &Env, admin: &Address) -> Result<Config, SponsorError> {
        let config = read_config(env)?;
        if config.admin != *admin {
            return Err(SponsorError::NotAuthorized);
        }
        admin.require_auth();
        Ok(config)
    }

    /// The rules the desk will accept.
    fn check_rules(rules: &Rules) -> Result<(), SponsorError> {
        if rules.match_bps == 0 || rules.match_bps > MAX_MATCH_BPS {
            return Err(SponsorError::InvalidRules);
        }
        if rules.cap_per_voucher <= 0 {
            return Err(SponsorError::InvalidRules);
        }
        // A share cap above `MAX_MATCH_BPS` could never bind, so it is a
        // mistake rather than a permissive setting.
        if rules.max_match_share_bps > MAX_MATCH_BPS {
            return Err(SponsorError::InvalidRules);
        }
        if rules.cap_per_provider < 0 {
            return Err(SponsorError::InvalidRules);
        }
        if rules.cap_per_country < 0 {
            return Err(SponsorError::InvalidRules);
        }
        if rules.min_voucher_amount < 0 {
            return Err(SponsorError::InvalidRules);
        }
        // ISO 3166-1 alpha-2 is exactly two ASCII uppercase letters.
        for country in rules.eligible_countries.iter() {
            let bytes = country.to_bytes();
            if bytes.len() != 2 || !bytes.iter().all(|byte| byte.is_ascii_uppercase()) {
                return Err(SponsorError::InvalidRules);
            }
        }
        // A campaign cannot start after it ends (when both are set).
        if rules.starts_at > 0 && rules.ends_at > 0 && rules.starts_at > rules.ends_at {
            return Err(SponsorError::InvalidRules);
        }
        // eligible_providers is bounded; enforce a reasonable cap.
        if rules.eligible_providers.len() > 20 {
            return Err(SponsorError::InvalidRules);
        }
        Ok(())
    }

    /// The geographic rules the desk will accept.
    fn check_geo_rules(rules: &GeoRules) -> Result<(), SponsorError> {
        if rules.eligible_regions.len() > MAX_GEO_TARGETS {
            return Err(SponsorError::InvalidGeoRules);
        }
        for target in rules.eligible_regions.iter() {
            // ISO 3166-1 alpha-2: two uppercase ASCII letters, exactly as the
            // registry checks a provider's country.
            let country = target.country.to_bytes();
            if country.len() != 2 || !country.iter().all(|byte| byte.is_ascii_uppercase()) {
                return Err(SponsorError::InvalidGeoRules);
            }
            if !target.region.is_empty() && !Self::is_valid_region(&target.region) {
                return Err(SponsorError::InvalidGeoRules);
            }
        }
        Ok(())
    }

    /// Whether `region` has the shape of an ISO 3166-2 subdivision code,
    /// without its country prefix. The same shape the registry enforces.
    fn is_valid_region(region: &String) -> bool {
        let bytes = region.to_bytes();
        let len = bytes.len();
        if len == 0 || len > 6 {
            return false;
        }
        let mut index = 0u32;
        while index < len {
            let byte = bytes.get_unchecked(index);
            let allowed = byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'-';
            if !allowed {
                return false;
            }
            index += 1;
        }
        bytes.get_unchecked(0) != b'-' && bytes.get_unchecked(len - 1) != b'-'
    }

    /// Refuses a clinic that is outside every geographic target.
    ///
    /// The clinic's country and region both have to agree with one target. A
    /// clinic that has not declared a region is treated as ineligible rather
    /// than guessed at, and so is a registry that cannot answer: a sponsor
    /// paying for Lagos only must not pay for Nairobi because the lookup
    /// failed.
    fn require_region_eligible(
        env: &Env,
        config: &Config,
        geo: &GeoRules,
        provider: &Address,
    ) -> Result<(), SponsorError> {
        let country = RegistryClient::new(env, &config.registry).get_provider_country(provider);
        let region =
            match RegistryClient::new(env, &config.registry).try_get_provider_region(provider) {
                Ok(Ok(region)) => region,
                // A registry deployed before regions existed cannot answer. The
                // safe answer is "not eligible".
                _ => return Err(SponsorError::RegionNotEligible),
            };

        let mut matches = false;
        for target in geo.eligible_regions.iter() {
            if target.country != country {
                continue;
            }
            if target.region.is_empty() || target.region == region {
                matches = true;
                break;
            }
        }
        if matches {
            Ok(())
        } else {
            Err(SponsorError::RegionNotEligible)
        }
    }

    /// Moves money in or out of a sponsor's commitment reservation, and the
    /// desk-wide total with it, with checked arithmetic on both.
    fn move_reserved(env: &Env, sponsor: &Address, delta: i128) -> Result<(), SponsorError> {
        let reserved = read_reserved(env, sponsor);
        let next_reserved = reserved
            .checked_add(delta)
            .ok_or(SponsorError::MathOverflow)?;
        if next_reserved < 0 {
            return Err(SponsorError::MathOverflow);
        }
        let total = read_reserved_total(env);
        let next_total = total.checked_add(delta).ok_or(SponsorError::MathOverflow)?;
        if next_total < 0 {
            return Err(SponsorError::MathOverflow);
        }
        write_reserved(env, sponsor, next_reserved);
        write_reserved_total(env, next_total);
        Ok(())
    }

    /// Adds a successful match to the epoch's leaderboard.
    ///
    /// The sponsor's matched total goes up by the match, and its beneficiary
    /// count by one only the first time this beneficiary is seen for this
    /// sponsor in this epoch: five vouchers for one patient are one
    /// beneficiary.
    fn record_epoch_match(
        env: &Env,
        sponsor: &Address,
        beneficiary: &BytesN<32>,
        amount: i128,
        at: u64,
    ) -> Result<(), SponsorError> {
        let epoch = read_epoch_config(env).epoch_of(at);
        let mut stats = read_epoch_stats(env, epoch, sponsor);
        stats.matched = stats
            .matched
            .checked_add(amount)
            .ok_or(SponsorError::MathOverflow)?;

        let seen = read_epoch_beneficiary(env, epoch, sponsor, beneficiary);
        if !seen {
            stats.beneficiaries = stats
                .beneficiaries
                .checked_add(1)
                .ok_or(SponsorError::MathOverflow)?;
            write_epoch_beneficiary(env, epoch, sponsor, beneficiary);
        }
        write_epoch_stats(env, epoch, sponsor, &stats);

        Self::rank_sponsor(env, epoch, sponsor, &stats)
    }

    /// Puts a sponsor in its epoch's ranking, in the place its stats earn.
    ///
    /// Higher matched amount first, then more beneficiaries. Equal stats keep
    /// the order they already had (a stable insertion), so the ranking is the
    /// same on every call rather than depending on an address comparison.
    /// The list is capped at `MAX_LEADERBOARD_ENTRIES`; a sponsor that joins
    /// after that is still counted in `epoch_stats` but does not appear in the
    /// ranking.
    fn rank_sponsor(
        env: &Env,
        epoch: u32,
        sponsor: &Address,
        stats: &EpochStats,
    ) -> Result<(), SponsorError> {
        let current = read_epoch_ranking(env, epoch);
        let mut without: Vec<Address> = Vec::new(env);
        let mut was_ranked = false;
        for entry in current.iter() {
            if entry == *sponsor {
                was_ranked = true;
            } else {
                without.push_back(entry);
            }
        }
        if !was_ranked && without.len() >= MAX_LEADERBOARD_ENTRIES {
            return Ok(());
        }

        // Find the first entry this sponsor outranks; it goes there, and a
        // sponsor that outranks nothing goes at the end.
        let mut position = without.len();
        for index in 0..without.len() {
            let other = without.get_unchecked(index);
            let other_stats = read_epoch_stats(env, epoch, &other);
            if Self::outranks(stats, &other_stats) {
                position = index;
                break;
            }
        }
        without.insert(position, sponsor.clone());
        write_epoch_ranking(env, epoch, &without);
        Ok(())
    }

    /// Whether `a` ranks above `b`: more matched first, then more
    /// beneficiaries. Equal stats do not outrank, so the existing order holds.
    fn outranks(a: &EpochStats, b: &EpochStats) -> bool {
        if a.matched != b.matched {
            return a.matched > b.matched;
        }
        a.beneficiaries > b.beneficiaries
    }

    /// What the sponsor adds for a voucher: their share of the amount, capped.
    ///
    /// Split into whole 10,000s and the remainder so a huge amount at a
    /// small ratio still computes exactly. When the uncapped share would
    /// overflow, it is certainly above the (positive) cap, so the cap is
    /// the answer rather than an error.
    fn match_amount(amount: i128, rules: &Rules) -> Result<i128, SponsorError> {
        if amount < 0 {
            return Err(SponsorError::InvalidAmount);
        }
        let bps = i128::from(rules.match_bps);
        let whole = (amount / BPS_DENOMINATOR).checked_mul(bps);
        let remainder = (amount % BPS_DENOMINATOR) * bps / BPS_DENOMINATOR;
        let share = match whole.and_then(|whole| whole.checked_add(remainder)) {
            Some(share) => share,
            None => return Ok(rules.cap_per_voucher),
        };
        Ok(core::cmp::min(share, rules.cap_per_voucher))
    }

    /// The sponsor's unused budget, bringing the books up to date first when
    /// that can change the answer.
    ///
    /// A matching voucher that was refunded gives the money back, but the
    /// desk cannot see a refund happen: it has to ask the voucher contract
    /// about every open match, one call each. That is only worth paying for
    /// when the budget looks too small for what is about to happen, or when
    /// the desk needs room for another open match. A sponsor with budget to
    /// spare pays nothing for it.
    fn budget_for(
        env: &Env,
        config: &Config,
        account: &mut SponsorAccount,
        totals: &mut Totals,
        needed: i128,
    ) -> Result<i128, SponsorError> {
        let available = available_of(env, account)?;
        if available >= needed && account.open_matches.len() < MAX_OPEN_MATCHES {
            return Ok(available);
        }
        Self::reconcile(env, config, account, totals)?;
        available_of(env, account)
    }

    /// Creates the matching voucher, funded by this contract.
    fn create_matching_voucher(
        env: &Env,
        config: &Config,
        beneficiary_ref: &BytesN<32>,
        provider: &Address,
        service_code: u32,
        amount: i128,
        expires_at: u64,
    ) -> Result<u64, SponsorError> {
        let desk = env.current_contract_address();
        // The voucher contract moves the money out of this contract's
        // balance, so the token call it makes on the way has to be
        // authorised by this contract. The authorisation names that one
        // call and no other: this transfer, of this amount, from this
        // contract to the voucher's escrow.
        Self::authorize_token_transfer(env, config, &desk, amount);

        match VoucherClient::new(env, &config.voucher).try_create_voucher(
            &desk,
            beneficiary_ref,
            provider,
            &service_code,
            &amount,
            &expires_at,
        ) {
            Ok(Ok(id)) => Ok(id),
            Ok(Err(_)) => Err(SponsorError::VoucherCallFailed),
            Err(Ok(VoucherError::AmountBelowPrice)) => Err(SponsorError::MatchBelowPrice),
            Err(Ok(VoucherError::ProviderNotActive)) => Err(SponsorError::ProviderNotEligible),
            Err(Ok(VoucherError::ServiceNotOffered)) => Err(SponsorError::ServiceNotEligible),
            Err(Ok(VoucherError::ServiceUnavailable)) => Err(SponsorError::ServiceUnavailable),
            Err(Err(_)) => Err(SponsorError::VoucherCallFailed),
        }
    }

    /// Authorises the token transfer the voucher contract makes on this
    /// contract's behalf.
    ///
    /// The voucher contract escrows the money by moving it from the funder's
    /// account to its own. When the funder is this contract, that transfer
    /// is made by the voucher contract, not by this one, so this contract
    /// has to authorise it explicitly. The authorisation covers exactly one
    /// call: `transfer` of `amount` from this contract to the voucher
    /// contract, on the configured token.
    fn authorize_token_transfer(env: &Env, config: &Config, from: &Address, amount: i128) {
        // The voucher's escrow is the voucher contract's own address, and
        // the token client takes the destination as a muxed address.
        let escrow = MuxedAddress::from(&config.voucher);
        env.authorize_as_current_contract(vec![
            env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: config.token.clone(),
                    fn_name: Symbol::new(env, "transfer"),
                    args: vec![
                        env,
                        from.clone().into_val(env),
                        escrow.into_val(env),
                        amount.into_val(env),
                    ],
                },
                sub_invocations: vec![env],
            }),
        ]);
    }

    /// Brings a sponsor's books up to date with the matching vouchers that
    /// have since settled or been refunded.
    fn reconcile(
        env: &Env,
        config: &Config,
        account: &mut SponsorAccount,
        totals: &mut Totals,
    ) -> Result<(), SponsorError> {
        if account.open_matches.is_empty() {
            return Ok(());
        }
        let vouchers = VoucherClient::new(env, &config.voucher);
        let registry = RegistryClient::new(env, &config.registry);
        let mut still_open = Vec::new(env);
        let mut refunded = 0i128;

        for open in account.open_matches.iter() {
            // A voucher the voucher contract cannot answer for is kept open.
            // Dropping it here would lose the match -- and the escrowed money
            // with it -- on nothing more than an unavailable read.
            let Some(summary) = vouchers.voucher_summary(&open.matched_voucher_id) else {
                still_open.push_back(open.clone());
                continue;
            };
            let provider = summary.2;
            let status = summary.5;
            match status {
                VOUCHER_STATUS_SETTLED => {
                    // The money became care: it stays spent.
                    MatchSettled {
                        sponsor: account.sponsor.clone(),
                        matched_voucher_id: open.matched_voucher_id,
                        amount: open.amount,
                    }
                    .publish(env);
                }
                VOUCHER_STATUS_REFUNDED => {
                    // The money came back: it is available again.
                    refunded = refunded
                        .checked_add(open.amount)
                        .ok_or(SponsorError::MathOverflow)?;
                    // The per-provider and per-country committed balances
                    // should also decrease.
                    reduce_committed_for_provider(account, env, &provider, open.amount)?;
                    let country = registry.get_provider_country(&provider);
                    reduce_committed_for_country(account, env, &country, open.amount)?;
                    MatchRefunded {
                        sponsor: account.sponsor.clone(),
                        matched_voucher_id: open.matched_voucher_id,
                        amount: open.amount,
                    }
                    .publish(env);
                }
                _ => still_open.push_back(open.clone()),
            }
        }

        account.open_matches = still_open;
        if refunded > 0 {
            record_movement(account, totals, 0, 0, refunded, 0)?;
        }
        Ok(())
    }
}
