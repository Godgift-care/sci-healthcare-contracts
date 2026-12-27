#![no_std]

pub mod events;
pub mod storage;

#[cfg(test)]
mod invariant_test;
#[cfg(test)]
mod lifecycle_proptest;
#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, Address, Bytes, BytesN, Env};

#[allow(unused_imports)]
pub use events::{
    AdminChanged, AdminProposed, AttestationCapChanged, ClaimReleased, CoFunderRefunded,
    DisputeBondChanged, DisputeBondPosted, DisputeBondReleased, DisputeResolved, DisputeResponded,
    DisputeWindowBoundsChanged, EscrowCapChanged, Initialized, PresenceThresholdChanged,
    VoucherAmountReduced, VoucherAttested, VoucherClaimed, VoucherCoFunded, VoucherCreated,
    VoucherDeclined, VoucherDisputed, VoucherReassigned, VoucherRedeemed, VoucherRedirected,
    VoucherRefunded, VoucherSettled,
};
pub use interfaces::{ReceiptClient, RegistryClient};
pub use types::{
    is_valid_outcome_code, Config, DataKey, Exposure, PendingConfig, Voucher, VoucherError,
    VoucherOptions, VoucherStatus, OUTCOME_NO_SHOW, OUTCOME_REFERRED, OUTCOME_TREATED,
    OUTCOME_UNSPECIFIED, UNKNOWN_FEE_BPS,
};

use storage::{
    bump_next_id, decrease_open_escrow, extend_instance, has_config, increase_open_escrow,
    peek_next_id, read_attestation_cap, read_attestations, read_config, read_dispute_bond,
    read_dispute_bond_bps, read_dispute_window_bounds, read_escrow_cap, read_exposure,
    read_open_escrow, read_options, read_pending_max_amount, read_presence_threshold,
    read_redeemed, read_voucher, read_voucher_without_extend, remove_dispute_bond,
    write_attestation_cap, write_attestations, write_config, write_dispute_bond,
    write_dispute_bond_bps, write_dispute_window_bounds, write_escrow_cap, write_exposure,
    write_options, write_pending_max_amount, write_presence_threshold, write_redeemed,
    write_voucher,
};

const BPS_DENOMINATOR: i128 = 10_000;
/// Ceiling on the protocol fee, enforced at initialization and on every
/// proposed configuration change. 10%.
const MAX_FEE_BPS: u32 = 1_000;
/// Delay between `propose_config` and the earliest `apply_config`. 72 hours.
///
/// A fee or fee-account change is a term every future funder relies on, so it
/// is announced first and can only take effect after three days. Funders see
/// the proposal on chain and can choose to fund before it applies; vouchers
/// already funded keep the fee they snapshotted in any case.
pub const CONFIG_CHANGE_DELAY_SECS: u64 = 72 * 60 * 60;
/// Most voucher ids one `settle_batch` call may carry.
///
/// Chosen from measured resources, not guesswork: a single settlement costs
/// about 18 entry reads and 13 writes plus three token transfers and a receipt
/// mint, and a full batch of ten costs 20,260,772 instructions, 45 entry reads
/// and 40 writes in the test environment. The network caps an invocation at
/// 100M instructions, 400 ledger entries and 200 writes, so ten leaves ample
/// headroom while still letting a clinic with fifty settled consultations
/// clear them in five calls instead of fifty. The measurement is asserted by
/// `a_batch_at_the_limit_settles_and_measures_resources` and recorded in the
/// storage-count table.
pub const MAX_SETTLE_BATCH: u32 = 10;
/// Maximum funding overpayment above the listed service price. 20%.
pub const MAX_OVERPAY_BPS: u32 = 2_000;
/// How long past expiry a claimed-but-never-attested voucher stays locked
/// before the funder can take the money back. Seven days.
///
/// Without this, a provider that claims a voucher and never gets an
/// attestation would hold the funder's money in escrow indefinitely unless
/// the funder noticed and disputed. The grace period gives an attester
/// that is merely slow time to confirm care that happened near expiry.
pub const CLAIM_GRACE_SECS: u64 = 7 * 24 * 60 * 60;
/// Ceiling on the dispute bond. 10% of the voucher: enough to deter a
/// frivolous dispute, never enough to price a funder out of a real one.
pub const MAX_DISPUTE_BOND_BPS: u32 = 1_000;
/// How long an admin has to resolve a dispute before anyone may refund it
/// to the funder. Thirty days.
pub const DISPUTE_RESOLUTION_SECS: u64 = 30 * 24 * 60 * 60;
/// Attestations one attester may make per UTC day until the admin sets
/// another cap with `set_attestation_cap`.
///
/// Limits the blast radius of a stolen attester key: it can confirm at most
/// this many vouchers before the day ends, buying the admin time to remove
/// it from the registry.
pub const DEFAULT_MAX_ATTESTATIONS_PER_DAY: u32 = 100;
/// Maximum amount for one voucher in the default testnet deployment: 100 USDC
/// at seven decimals.
pub const DEFAULT_MAX_VOUCHER_AMOUNT: i128 = 1_000_000_000;
/// Minimum notice before a scheduled maximum voucher amount can be activated.
pub const MAX_AMOUNT_CHANGE_DELAY_SECS: u64 = 24 * 60 * 60;
/// Seconds in a UTC day: buckets the per-attester attestation counter.
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
/// Shortest and longest per-voucher dispute window a funder may choose, until
/// the admin sets others with `set_dispute_window_bounds`: one day to thirty.
///
/// The floor keeps a funder from choosing a window too short to notice a bad
/// attestation in; the ceiling keeps a clinic from waiting indefinitely to be
/// paid for care it delivered.
pub const DEFAULT_DISPUTE_WINDOW_BOUNDS: (u64, u64) = (SECONDS_PER_DAY, 30 * SECONDS_PER_DAY);
/// Most voucher ids `statuses` reads in one call. A wallet refreshing a large
/// list pages through it, so one call cannot scan unbounded storage.
pub const MAX_STATUSES_PER_CALL: u32 = 50;
/// Default intervals before expiry at which `check_voucher_expiry` warns:
/// seven days and one day.
pub const DEFAULT_EXPIRY_WARNING_INTERVALS: (u64, u64) = (7 * 24 * 60 * 60, 24 * 60 * 60);
/// Most stale disputes `resolve_stale_disputes` resolves in one call.
/// Bounds the work and the events of a single transaction, so a keeper
/// clearing a backlog pages through it instead of hitting the ledger limits.
pub const MAX_BATCH_RESOLVE: u32 = 20;

/// Feature bit: dispute bonds (`set_dispute_bond_bps`, `get_dispute_bond`).
pub const FEATURE_DISPUTE_BOND: u64 = 1 << 1;
/// Feature bit: settlement hold (`set_settlement_delay`, `get_settlement_delay`).
pub const FEATURE_SETTLEMENT_DELAY: u64 = 1 << 2;
/// Feature bit: dispute urgency score (`dispute_priority`).
pub const FEATURE_DISPUTE_PRIORITY: u64 = 1 << 3;
/// Feature bit: status aggregates (`status_aggregates`, `clinic_aggregates`).
pub const FEATURE_STATUS_AGGREGATES: u64 = 1 << 4;
/// Feature bit: presence commitments (`create_voucher_with_options`,
/// `claim_with_proof`).
pub const FEATURE_PRESENCE_COMMITMENT: u64 = 1 << 5;
/// Feature bit: co-funding (`add_co_funder`).
pub const FEATURE_CO_FUNDING: u64 = 1 << 6;
/// Feature bit: clinic dispute responses (`respond_to_dispute`).
pub const FEATURE_DISPUTE_RESPONSE: u64 = 1 << 7;
/// Feature bit: attester share of the protocol fee.
pub const FEATURE_ATTESTER_SHARE: u64 = 1 << 8;
/// Feature bit: per-clinic escrow cap and exposure views.
pub const FEATURE_ESCROW_CAP: u64 = 1 << 9;
/// Feature bit: per-attester daily attestation cap.
pub const FEATURE_ATTESTATION_CAP: u64 = 1 << 10;
/// Feature bit: clinic capacity check at funding.
pub const FEATURE_PROVIDER_CAPACITY: u64 = 1 << 11;
/// Features enabled in this build, stored in instance storage as a bitfield.
pub const FEATURES: u64 = common::FEATURE_UPGRADE
    | FEATURE_DISPUTE_BOND
    | FEATURE_SETTLEMENT_DELAY
    | FEATURE_DISPUTE_PRIORITY
    | FEATURE_STATUS_AGGREGATES
    | FEATURE_PRESENCE_COMMITMENT
    | FEATURE_CO_FUNDING
    | FEATURE_DISPUTE_RESPONSE
    | FEATURE_ATTESTER_SHARE
    | FEATURE_ESCROW_CAP
    | FEATURE_ATTESTATION_CAP
    | FEATURE_PROVIDER_CAPACITY;

#[contract]
pub struct VoucherContract;

#[contractimpl]
impl VoucherContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        token: Address,
        min_amount: i128,
        max_amount: i128,
        dispute_window: u64,
        fee_bps: u32,
        attester_share_bps: u32,
        fee_account: Address,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        if has_config(&env) {
            return Err(VoucherError::AlreadyInitialized);
        }
        if max_amount <= 0 {
            return Err(VoucherError::InvalidMaxAmount);
        }
        if fee_bps > MAX_FEE_BPS {
            return Err(VoucherError::InvalidFee);
        }
        // The attester's share is carved out of the protocol fee, so it can
        // never be larger than the fee itself.
        if attester_share_bps > fee_bps {
            return Err(VoucherError::InvalidAttesterShare);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage()
            .instance()
            .set(&DataKey::NextVoucherId, &1u64);
        env.storage()
            .instance()
            .set(&DataKey::VoucherBounds, &(min_amount, max_amount));

        write_config(
            &env,
            &Config {
                admin: admin.clone(),
                registry,
                receipt_book,
                token,
                max_amount,
                dispute_window,
                fee_bps,
                attester_share_bps,
                fee_account,
            },
        );
        extend_instance(&env);
        common::write_contract_info(&env, FEATURES);
        Initialized { admin }.publish(&env);
        Ok(())
    }

    pub fn set_voucher_bounds(
        env: Env,
        funder: Address,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        expires_at: u64,
    ) -> Result<u64, VoucherError> {
        let _guard = common::enter(&env)?;
        Self::fund(
            &env,
            funder,
            beneficiary_ref,
            provider,
            service_code,
            amount,
            expires_at,
            VoucherOptions::default(),
            None,
        )
    }

    /// Escrows `amount` only if the registry still lists `expected_price`.
    ///
    /// Use this when a price was shown to the funder before they signed: if
    /// the clinic changed the price between the quote and this call, the call
    /// fails with `PriceChanged` and nothing is escrowed. `create_voucher`
    /// keeps reading the current price for callers that do not care.
    #[allow(clippy::too_many_arguments)]
    pub fn create_voucher_at_price(
        env: Env,
        funder: Address,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        expires_at: u64,
        expected_price: i128,
    ) -> Result<u64, VoucherError> {
        let _guard = common::enter(&env)?;
        Self::fund(
            &env,
            funder,
            beneficiary_ref,
            provider,
            service_code,
            amount,
            expires_at,
            VoucherOptions::default(),
            Some(expected_price),
        )
    }

    /// `create_voucher` with optional terms chosen by the funder:
    ///
    /// - `presence_commitment`: SHA-256 of a secret the funder gives the
    ///   patient. The clinic must then claim with `claim_with_proof`,
    ///   revealing the secret, so a claim shows the clinic had the patient
    ///   rather than only saying so.
    /// - `dispute_window`: a dispute window for this voucher, within the
    ///   bounds (`InvalidDisputeWindow` otherwise). A funder of expensive care
    ///   can take longer to object; a small voucher can settle sooner.
    ///
    /// A voucher whose amount is above `get_presence_threshold()` must set
    /// `presence_commitment` (`PresenceCommitmentRequired` otherwise). With
    /// the threshold at 0, the protocol imposes no requirement.
    ///
    /// With both options unset and no threshold, this is exactly
    /// `create_voucher`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_voucher_with_options(
        env: Env,
        funder: Address,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        expires_at: u64,
        options: VoucherOptions,
    ) -> Result<u64, VoucherError> {
        let _guard = common::enter(&env)?;
        Self::fund(
            &env,
            funder,
            beneficiary_ref,
            provider,
            service_code,
            amount,
            expires_at,
            options,
            None,
        )
    }

    /// `create_voucher` with an optional 32-byte memo (for example an
    /// external payment reference or invoice id). `None` leaves the field
    /// empty, the same as `create_voucher`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_voucher_with_memo(
        env: Env,
        funder: Address,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        expires_at: u64,
        memo: Option<BytesN<32>>,
    ) -> Result<u64, VoucherError> {
        Self::fund(
            &env,
            funder,
            beneficiary_ref,
            provider,
            service_code,
            amount,
            expires_at,
            VoucherOptions {
                presence_commitment: None,
                dispute_window: None,
                memo,
            },
            None,
        )
    }

    /// Sets or clears the memo on a `Funded` voucher. Only its funder may do
    /// so, and once the clinic has claimed it the memo is fixed.
    pub fn set_memo(
        env: Env,
        funder: Address,
        voucher_id: u64,
        memo: Option<BytesN<32>>,
    ) -> Result<(), VoucherError> {
        funder.require_auth();
        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::MemoNotAllowed);
        }
        voucher.memo = memo;
        write_voucher(&env, &mut voucher);
        VoucherMemoSet { funder, voucher_id }.publish(&env);
        Ok(())
    }

    /// Adds more money to an already `Funded` voucher from another address.
    ///
    /// The voucher keeps its terms and its original funder, and each
    /// contributor's share is recorded so a refund returns money in
    /// proportion to what each address paid.
    pub fn contribute(
        env: Env,
        funder: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<(), VoucherError> {
        funder.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }
        if funder == voucher.provider {
            return Err(VoucherError::SelfFunded);
        }
        if amount <= 0 {
            return Err(VoucherError::InvalidContribution);
        }
        if env.ledger().timestamp() >= voucher.expires_at {
            return Err(VoucherError::VoucherExpired);
        }

        let config = read_config(&env)?;
        let new_total = voucher
            .amount
            .checked_add(amount)
            .ok_or(VoucherError::MathOverflow)?;
        if new_total > config.max_amount {
            return Err(VoucherError::AmountExceedsMax);
        }

        let exposure = read_exposure(&env, &voucher.provider);
        let escrowed = exposure
            .value
            .checked_add(amount)
            .ok_or(VoucherError::MathOverflow)?;
        let escrow_cap = read_escrow_cap(&env);
        if escrow_cap > 0 && escrowed > escrow_cap {
            return Err(VoucherError::EscrowCapReached);
        }

        let token_client = token::Client::new(&env, &config.token);
        Self::receive(&env, &token_client, &funder, amount)?;
        increase_open_escrow(&env, amount)?;
        write_exposure(
            &env,
            &voucher.provider,
            &Exposure {
                vouchers: exposure.vouchers,
                value: escrowed,
            },
        );

        let mut contributions = read_contributions(&env, voucher_id);
        if contributions.is_empty() {
            contributions.push_back((voucher.funder.clone(), voucher.amount));
        }
        let mut merged = false;
        let mut next_list = Vec::new(&env);
        for (addr, share) in contributions.iter() {
            if addr == funder {
                next_list.push_back((
                    addr,
                    share
                        .checked_add(amount)
                        .ok_or(VoucherError::MathOverflow)?,
                ));
                merged = true;
            } else {
                next_list.push_back((addr, share));
            }
        }
        if !merged {
            next_list.push_back((funder.clone(), amount));
        }
        write_contributions(&env, voucher_id, &next_list);

        voucher.amount = new_total;
        write_voucher(&env, &mut voucher);

        VoucherContributed {
            funder,
            voucher_id,
            amount,
            total: new_total,
        }
        .publish(&env);
        Ok(())
    }

    /// Every address that has paid into a voucher and what each one put in.
    /// An empty list means a single funder with no extra contributions.
    pub fn get_contributions(
        env: Env,
        voucher_id: u64,
    ) -> Result<Vec<(Address, i128)>, VoucherError> {
        read_voucher(&env, voucher_id)?;
        let list = read_contributions(&env, voucher_id);
        if list.is_empty() {
            let voucher = read_voucher(&env, voucher_id)?;
            let mut single = Vec::new(&env);
            single.push_back((voucher.funder, voucher.amount));
            return Ok(single);
        }
        Ok(list)
    }

    /// Starts a voucher series from an existing funded voucher. New vouchers
    /// mirror the original's terms and are issued on demand once each
    /// `interval_secs` has passed.
    pub fn create_voucher_series(
        env: Env,
        funder: Address,
        voucher_id: u64,
        interval_secs: u64,
    ) -> Result<u64, VoucherError> {
        funder.require_auth();
        if interval_secs == 0 {
            return Err(VoucherError::InvalidSeriesInterval);
        }
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }
        let now = env.ledger().timestamp();
        let validity_secs = voucher.expires_at.saturating_sub(voucher.created_at);
        let next_issue_at = now
            .checked_add(interval_secs)
            .ok_or(VoucherError::MathOverflow)?;
        let series_id = bump_next_series_id(&env);
        let series = VoucherSeries {
            id: series_id,
            funder: funder.clone(),
            beneficiary_ref: voucher.beneficiary_ref.clone(),
            provider: voucher.provider.clone(),
            service_code: voucher.service_code,
            amount: voucher.amount,
            validity_secs,
            interval_secs,
            next_issue_at,
            original_voucher_id: voucher_id,
            last_voucher_id: voucher_id,
            issued_count: 0,
            active: true,
        };
        write_series(&env, &series);
        write_voucher_series(&env, voucher_id, series_id);
        extend_instance(&env);
        VoucherSeriesCreated {
            funder,
            series_id,
            original_voucher_id: voucher_id,
            interval_secs,
        }
        .publish(&env);
        Ok(series_id)
    }

    /// Issues the next voucher in a series. Callable by the series funder once
    /// `next_issue_at` has been reached; the new voucher is funded from the
    /// same address and linked to the series and its original voucher.
    pub fn issue_series_voucher(
        env: Env,
        funder: Address,
        series_id: u64,
    ) -> Result<u64, VoucherError> {
        let mut series = read_series(&env, series_id)?;
        if series.funder != funder {
            funder.require_auth();
            return Err(VoucherError::NotAuthorized);
        }
        if !series.active {
            return Err(VoucherError::SeriesInactive);
        }
        let now = env.ledger().timestamp();
        if now < series.next_issue_at {
            return Err(VoucherError::SeriesNotDue);
        }
        let expires_at = now
            .checked_add(series.validity_secs)
            .ok_or(VoucherError::MathOverflow)?;
        let voucher_id = Self::fund(
            &env,
            funder.clone(),
            series.beneficiary_ref.clone(),
            series.provider.clone(),
            series.service_code,
            series.amount,
            expires_at,
            VoucherOptions::default(),
            None,
        )?;
        series.last_voucher_id = voucher_id;
        series.issued_count = series.issued_count.saturating_add(1);
        series.next_issue_at = now
            .checked_add(series.interval_secs)
            .ok_or(VoucherError::MathOverflow)?;
        write_series(&env, &series);
        write_voucher_series(&env, voucher_id, series_id);
        VoucherSeriesIssued {
            funder,
            series_id,
            voucher_id,
            issued_count: series.issued_count,
        }
        .publish(&env);
        Ok(voucher_id)
    }

    /// Stops or restarts a voucher series. Only its funder may do so.
    pub fn set_series_active(
        env: Env,
        funder: Address,
        series_id: u64,
        active: bool,
    ) -> Result<(), VoucherError> {
        funder.require_auth();
        let mut series = read_series(&env, series_id)?;
        if series.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        series.active = active;
        write_series(&env, &series);
        Ok(())
    }

    /// A voucher series by id.
    pub fn get_series(env: Env, series_id: u64) -> Result<VoucherSeries, VoucherError> {
        read_series(&env, series_id)
    }

    /// The series a voucher belongs to, if any.
    pub fn get_voucher_series_id(env: Env, voucher_id: u64) -> Option<u64> {
        read_voucher_series(&env, voucher_id)
    }

    /// Lets a second funder top up an unclaimed voucher, recording the
    /// contribution as a distinct share. Only one co-funder is supported per
    /// voucher; a second call fails with `CoFunderAlreadySet`.
    ///
    /// Raises the voucher's `amount` by `contribution`, subject to the same
    /// per-voucher ceiling (`AmountAboveMaxPrice`, `AmountExceedsMax`) and
    /// per-clinic escrow cap (`EscrowCapReached`) a single funder would hit
    /// funding that much outright, since the clinic is paid the combined
    /// total at settlement either way.
    ///
    /// On refund the co-funder gets `contribution` back and the original
    /// funder the rest; on settlement the clinic is paid against the full,
    /// combined amount as always.
    pub fn add_co_funder(
        env: Env,
        co_funder: Address,
        voucher_id: u64,
        contribution: i128,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        co_funder.require_auth();

        if contribution <= 0 {
            return Err(VoucherError::InvalidCoFunderAmount);
        }
        if min_amount < 0 || (max_amount > 0 && min_amount > max_amount) {
            return Err(103);
        }
        if voucher.co_funder.is_some() {
            return Err(VoucherError::CoFunderAlreadySet);
        }
        if co_funder == voucher.funder || co_funder == voucher.provider {
            return Err(VoucherError::InvalidCoFunder);
        }

        let config = read_config(&env)?;
        let new_amount = voucher
            .amount
            .checked_add(contribution)
            .ok_or(VoucherError::MathOverflow)?;
        if new_amount > config.max_amount {
            return Err(VoucherError::AmountExceedsMax);
        }

        let registry = RegistryClient::new(&env, &config.registry);
        let price = registry.get_service_price(&voucher.provider, &voucher.service_code);
        if price > 0 {
            let max_amount = price
                .checked_mul(i128::from(MAX_OVERPAY_BPS))
                .and_then(|overpayment| price.checked_add(overpayment / BPS_DENOMINATOR))
                .ok_or(VoucherError::MathOverflow)?;
            if new_amount > max_amount {
                return Err(VoucherError::AmountAboveMaxPrice);
            }
        }

        let exposure = read_exposure(&env, &voucher.provider);
        let escrowed = exposure
            .value
            .checked_add(contribution)
            .ok_or(VoucherError::MathOverflow)?;
        let escrow_cap = read_escrow_cap(&env);
        if escrow_cap > 0 && escrowed > escrow_cap {
            return Err(VoucherError::EscrowCapReached);
        }

        let token_client = token::Client::new(&env, &config.token);
        Self::receive(&env, &token_client, &co_funder, contribution)?;
        increase_open_escrow(&env, contribution)?;
        write_exposure(
            &env,
            &voucher.provider,
            &Exposure {
                vouchers: exposure.vouchers,
                value: escrowed,
            },
        );

        let mut contributions = read_contributions(&env, voucher_id);
        if contributions.is_empty() {
            contributions.push_back((voucher.funder.clone(), voucher.amount));
        }
        contributions.push_back((co_funder.clone(), contribution));
        write_contributions(&env, voucher_id, &contributions);

        voucher.amount = new_amount;
        voucher.co_funder = Some(co_funder.clone());
        voucher.co_funder_share = contribution;
        write_voucher(&env, &mut voucher);

        VoucherCoFunded {
            co_funder,
            voucher_id,
            amount: contribution,
            total_amount: new_amount,
        }
        .publish(&env);
        Ok(())
    }

    pub fn get_voucher_bounds(env: Env) -> (i128, i128) {
        env.storage()
            .instance()
            .get(&DataKey::VoucherBounds)
            .unwrap_or((0, 0))
    }

    pub fn pause_voucher(env: Env, admin: Address, voucher_id: u64) -> Result<(), u32> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(101)?;
        if admin != stored_admin {
            return Err(102);
        }
        let _voucher: Voucher = env
            .storage()
            .persistent()
            .get(&DataKey::Voucher(voucher_id))
            .ok_or(104)?;
        env.storage()
            .persistent()
            .set(&DataKey::VoucherPaused(voucher_id), &true);
        events::VoucherPaused {
            admin: admin.clone(),
            voucher_id,
        }
        .publish(&env);
        Ok(())
    }

    pub fn unpause_voucher(env: Env, admin: Address, voucher_id: u64) -> Result<(), u32> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(101)?;
        if admin != stored_admin {
            return Err(102);
        }
        let _voucher: Voucher = env
            .storage()
            .persistent()
            .get(&DataKey::Voucher(voucher_id))
            .ok_or(104)?;
        env.storage()
            .persistent()
            .set(&DataKey::VoucherPaused(voucher_id), &false);
        events::VoucherUnpaused {
            admin: admin.clone(),
            voucher_id,
        }
        .publish(&env);
        Ok(())
    }

    pub fn is_voucher_paused(env: Env, voucher_id: u64) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::VoucherPaused(voucher_id))
            .unwrap_or(false)
    }

    pub fn create_voucher(
        env: Env,
        funder: Address,
        voucher_id: u64,
        new_provider: Address,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        funder.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }

        let config = read_config(&env)?;
        let registry = RegistryClient::new(&env, &config.registry);
        if !registry.is_active_provider(&new_provider) {
            return Err(VoucherError::ProviderNotActive);
        }

        let price = registry.get_service_price(&new_provider, &voucher.service_code);
        if price == 0 {
            return Err(VoucherError::ServiceNotOffered);
        }
        if voucher.amount < price {
            return Err(VoucherError::AmountBelowPrice);
        }
        if !registry.is_service_available(&new_provider, &voucher.service_code) {
            return Err(VoucherError::ServiceUnavailable);
        }

        let previous_provider = voucher.provider.clone();
        voucher.provider = new_provider.clone();
        write_voucher(&env, &mut voucher);

        VoucherRedirected {
            funder,
            voucher_id,
            previous_provider,
            new_provider,
            service_code: voucher.service_code,
        }
        .publish(&env);
        Ok(())
    }

    /// Corrects the beneficiary reference on a voucher that is still `Funded`.
    ///
    /// A funder who entered the wrong patient reference can fix it without
    /// waiting for expiry or cancelling and re-funding. Only the reference
    /// changes: provider, service, amount, expiry and escrow stay as they
    /// are. The reference is opaque, so the event carries the old and new
    /// values and nothing about the patient. Once the clinic has claimed the
    /// voucher the reference is what the care is recorded against, so the
    /// change is closed.
    ///
    /// Errors:
    ///
    /// - `NotAuthorized` — the caller is not the voucher's funder.
    /// - `InvalidStatus` — the voucher is no longer `Funded`.
    pub fn reassign(
        env: Env,
        funder: Address,
        voucher_id: u64,
        new_ref: BytesN<32>,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        funder.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }

        let old_ref = voucher.beneficiary_ref.clone();
        voucher.beneficiary_ref = new_ref.clone();
        write_voucher(&env, &mut voucher);

        VoucherReassigned {
            funder,
            voucher_id,
            old_ref,
            new_ref,
        }
        .publish(&env);
        Ok(())
    }

    /// Redeems part of an attested voucher, paying the clinic an instalment.
    ///
    /// The voucher must be `Attested` and its dispute window closed. `amount`
    /// is the gross part of the remaining balance to release now; it must be
    /// positive and no larger than what is left in escrow. The clinic receives
    /// `amount` minus the protocol fee, the fee account receives the fee, and
    /// a care receipt is minted for `amount`. The voucher's `amount` becomes
    /// the remaining balance; once it reaches zero the voucher is `Settled`.
    ///
    /// Permissionless: anyone may trigger a redemption, so a clinic is never
    /// dependent on the funder or an operator to be paid.
    pub fn redeem(env: Env, voucher_id: u64, amount: i128) -> Result<i128, VoucherError> {
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem`, for callers that prefer an explicit "partial" name.
    pub fn redeem_partial(env: Env, voucher_id: u64, amount: i128) -> Result<i128, VoucherError> {
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem`.
    pub fn partial_redeem(env: Env, voucher_id: u64, amount: i128) -> Result<i128, VoucherError> {
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem`.
    pub fn redeem_amount(env: Env, voucher_id: u64, amount: i128) -> Result<i128, VoucherError> {
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem` (American spelling).
    pub fn redeem_installment(
        env: Env,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem` (British spelling).
    pub fn redeem_instalment(
        env: Env,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Clinic-triggered redemption. Authenticates the provider and checks it
    /// is the voucher's clinic, then redeems `amount`.
    pub fn redeem_by(
        env: Env,
        provider: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        provider.require_auth();
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
            return Err(VoucherError::NotAuthorized);
        }
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem_by`.
    pub fn claim_partial(
        env: Env,
        provider: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        provider.require_auth();
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
            return Err(VoucherError::NotAuthorized);
        }
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem_by`.
    pub fn claim_installment(
        env: Env,
        provider: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        provider.require_auth();
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
            return Err(VoucherError::NotAuthorized);
        }
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem_by`.
    pub fn claim_instalment(
        env: Env,
        provider: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        provider.require_auth();
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
            return Err(VoucherError::NotAuthorized);
        }
        Self::redeem_inner(&env, voucher_id, amount)
    }

    /// Alias for `redeem_by`.
    pub fn redeem_partial_by(
        env: Env,
        provider: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, VoucherError> {
        provider.require_auth();
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
            return Err(VoucherError::NotAuthorized);
        }
        Self::redeem_inner(&env, voucher_id, amount)
    }

    // ----- internal -----

    fn redeem_inner(env: &Env, voucher_id: u64, amount: i128) -> Result<i128, VoucherError> {
        if amount <= 0 {
            return Err(VoucherError::InvalidAmount);
        }
        let config = read_config(env)?;
        let mut voucher = read_voucher(env, voucher_id)?;

        if voucher.status != VoucherStatus::Attested {
            return Err(VoucherError::InvalidStatus);
        }
        if env.ledger().timestamp() < voucher.dispute_deadline {
            return Err(VoucherError::DisputeWindowOpen);
        }
        if amount > voucher.amount {
            return Err(VoucherError::InvalidAmount);
        }

        let fee = Self::fee_for(amount, config.fee_bps)?;
        let net = amount - fee;
        let total_redeemed = read_redeemed(env, voucher_id)
            .checked_add(amount)
            .ok_or(VoucherError::MathOverflow)?;

        let token_client = token::Client::new(env, &config.token);

        Self::ensure_escrow_covers(env, &token_client, amount)?;
        Self::send(env, &token_client, &voucher.provider, net)?;
        if fee > 0 {
            Self::send(env, &token_client, &config.fee_account, fee)?;
        }

        voucher.amount -= amount;
        let remaining = voucher.amount;
        let fully = remaining == 0;
        if fully {
            voucher.status = VoucherStatus::Settled;
        }
        write_redeemed(env, voucher_id, total_redeemed);
        write_voucher(env, &mut voucher);

        // The receipt book keeps one receipt per voucher, so the single
        // receipt is minted when the last instalment settles the voucher,
        // and it records the whole amount paid across the instalments.
        if fully {
            Self::mint_receipt(env, &config, &voucher, total_redeemed)?;
        }

        // Keep the running escrow total and the clinic's exposure in step
        // with the instalment that just left escrow.
        decrease_open_escrow(env, amount)?;
        let exposure = read_exposure(env, &voucher.provider);
        let new_vouchers = if fully {
            exposure.vouchers.saturating_sub(1)
        } else {
            exposure.vouchers
        };
        write_exposure(
            env,
            &voucher.provider,
            &Exposure {
                vouchers: new_vouchers,
                value: (exposure.value - amount).max(0),
            },
        );

        VoucherRedeemed {
            provider: voucher.provider.clone(),
            voucher_id: voucher.id,
            amount,
            net,
            fee,
            remaining,
        }
        .publish(env);

        if fully {
            let total_fee = Self::fee_for(total_redeemed, config.fee_bps)?;
            let total_net = total_redeemed - total_fee;
            VoucherSettled {
                provider: voucher.provider.clone(),
                voucher_id: voucher.id,
                net: total_net,
                fee: total_fee,
                attester_share: 0,
                service_code: voucher.service_code,
                amount: total_redeemed,
            }
            .publish(env);
        }

        Ok(remaining)
    }

    /// Returns escrow to the funder when care can no longer happen.
    /// A funder who paid more than the listed price can bring the
    /// escrowed amount down to the service price and keep the voucher.
    /// The difference goes straight back to the funder, and no fee is
    /// taken on money that never became care.
    ///
    /// The floor is the price the registry lists **at call time**, so a
    /// clinic that has raised its price cannot have a funded voucher
    /// reduced below that price, and a clinic that has lowered it frees
    /// the funder to reduce further. Only a `Funded` voucher can be
    /// reduced: once the clinic has claimed it, the escrowed amount is
    /// what the clinic is expecting to be paid.
    ///
    /// Errors:
    ///
    /// - `NotAuthorized` — the caller is not the voucher's funder.
    /// - `InvalidStatus` — the voucher is no longer `Funded`.
    /// - `InvalidAmount` — `new_amount` is not positive.
    /// - `AmountNotReduced` — `new_amount` is not below the escrowed amount.
    /// - `ServiceNotOffered` — the service is no longer listed, so there is
    ///   no price to reduce towards.
    /// - `AmountBelowPrice` — `new_amount` is below the current listed price.
    pub fn reduce_amount(
        env: Env,
        funder: Address,
        voucher_id: u64,
        new_amount: i128,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        funder.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }
        if new_amount <= 0 {
            return Err(VoucherError::InvalidAmount);
        }
        if new_amount >= voucher.amount {
            return Err(VoucherError::AmountNotReduced);
        }

        let config = read_config(&env)?;
        // The price at call time is the floor: whatever is left in escrow
        // must still cover the service.
        let price = RegistryClient::new(&env, &config.registry)
            .get_service_price(&voucher.provider, &voucher.service_code);
        if price == 0 {
            // The service is no longer listed, so there is no price to
            // reduce towards. The funder can still refund the voucher at
            // expiry.
            return Err(VoucherError::ServiceNotOffered);
        }
        if new_amount < price {
            return Err(VoucherError::AmountBelowPrice);
        }

        let difference = voucher.amount - new_amount;
        // Escrow first, record second: if the transfer fails the whole
        // invocation reverts and the escrowed amount is unchanged.
        let token_client = token::Client::new(&env, &config.token);
        Self::ensure_escrow_covers(&env, &token_client, voucher.amount)?;
        Self::send(&env, &token_client, &funder, difference)?;
        // The difference has left escrow, so the running total and the
        // clinic's exposure follow it. The voucher itself stays open.
        decrease_open_escrow(&env, difference)?;
        let exposure = read_exposure(&env, &voucher.provider);
        write_exposure(
            &env,
            &voucher.provider,
            &Exposure {
                vouchers: exposure.vouchers,
                value: (exposure.value - difference).max(0),
            },
        );

        let previous_amount = voucher.amount;
        voucher.amount = new_amount;
        write_voucher(&env, &mut voucher);

        VoucherAmountReduced {
            funder,
            voucher_id,
            service_code: voucher.service_code,
            previous_amount,
            amount: new_amount,
            refunded: difference,
        }
        .publish(&env);
        Ok(())
    }

    /// Provider marks the patient as presented and the service as begun.
    ///
    /// A provider suspended after the voucher was funded cannot claim it;
    /// the voucher can be refunded at once instead of waiting for expiry. A
    /// voucher funded with a presence commitment is refused
    /// (`PresenceProofRequired`): it is claimed with `claim_with_proof`.
    pub fn claim(env: Env, provider: Address, voucher_id: u64) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        Self::claim_voucher(&env, provider, voucher_id, None)
    }

    /// Claims a voucher funded with a presence commitment by revealing the
    /// secret behind it. `sha256(secret)` must equal the commitment
    /// (`InvalidPresenceProof` otherwise); a voucher without one is
    /// `NoPresenceCommitment`.
    ///
    /// The secret becomes public on chain with this call. That is harmless:
    /// it was only ever good for this one voucher, which this claim uses up.
    pub fn claim_with_proof(
        env: Env,
        provider: Address,
        voucher_id: u64,
        secret: Bytes,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        Self::claim_voucher(&env, provider, voucher_id, Some(secret))
    }

    /// Releases a claim the clinic cannot complete, returning the voucher to
    /// `Funded` so it can be claimed again or refunded after expiry.
    pub fn release_claim(env: Env, provider: Address, voucher_id: u64) -> Result<(), VoucherError> {
        provider.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Claimed {
            return Err(VoucherError::InvalidStatus);
        }

        voucher.status = VoucherStatus::Funded;
        voucher.claimed_at = 0;
        voucher.updated_ledger = env.ledger().sequence();
        write_voucher(&env, &mut voucher);

        ClaimReleased {
            provider,
            voucher_id,
        }
        .publish(&env);
        Ok(())
    }

    /// Declines a funded voucher the clinic cannot provide and returns the
    /// full amount to the funder.
    pub fn decline(
        env: Env,
        provider: Address,
        voucher_id: u64,
        reason_code: u32,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        provider.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if !Self::provider_is_caller(&env, &voucher, &provider)? {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }

        let config = read_config(&env)?;
        Self::pay_back(&env, &config, &mut voucher)?;

        VoucherDeclined {
            provider,
            voucher_id,
            reason_code,
            service_code: voucher.service_code,
            amount: voucher.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Lets the provider give up a claim on a voucher whose patient never
    /// attended, returning it to `Funded` so the funder can reclaim or refund.
    ///
    /// Only the voucher's own provider may release it (`NotAuthorized`), and
    /// only while it is `Claimed` (`InvalidStatus`): once an attester has
    /// confirmed delivery there is a real payout to make, and a never-claimed
    /// or already-settled voucher has nothing to release. No money moves — the
    /// amount stays in escrow against the funder's voucher.
    pub fn release_claim(env: Env, provider: Address, voucher_id: u64) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        provider.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if !Self::provider_is_caller(&env, &voucher, &provider)? {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Claimed {
            return Err(VoucherError::InvalidStatus);
        }

        voucher.status = VoucherStatus::Funded;
        voucher.claimed_at = 0;
        write_voucher(&env, &mut voucher);

        ClaimReleased {
            provider,
            voucher_id,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets the value above which a voucher must carry a presence commitment.
    ///
    /// `threshold` must not be negative (`InvalidPresenceThreshold`), and `0`
    /// disables the protocol-level requirement. Vouchers already funded are
    /// unaffected; the check applies when a voucher is created.
    pub fn set_presence_threshold(
        env: Env,
        admin: Address,
        threshold: i128,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if threshold < 0 {
            return Err(VoucherError::InvalidPresenceThreshold);
        }

        write_presence_threshold(&env, threshold);
        extend_instance(&env);
        PresenceThresholdChanged { admin, threshold }.publish(&env);
        Ok(())
    }

    /// Attests that the service was delivered, opening the dispute window.
    ///
    /// Only a registry attester may call this — deliberately *not* the
    /// provider being paid. Separating the party who gets paid from the
    /// party who confirms delivery is the main check in this protocol.
    ///
    /// Each attester may attest at most the attestation cap per UTC day
    /// (`AttestationCapReached` beyond it); the counter resets at midnight.
    pub fn attest(env: Env, attester: Address, voucher_id: u64) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        Self::attest_inner(
            env.clone(),
            attester,
            voucher_id,
            types::OUTCOME_UNSPECIFIED,
        )
    }

    /// Attests like `attest`, additionally recording a bounded clinical
    /// outcome code (`OUTCOME_TREATED`, `OUTCOME_REFERRED` or
    /// `OUTCOME_NO_SHOW`) for off-chain reporting. The code is validated
    /// against that allowed set and carried on both the voucher and the
    /// `VoucherAttested` event.
    pub fn attest_with_outcome(
        env: Env,
        attester: Address,
        voucher_id: u64,
        outcome_code: u32,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        if !types::is_valid_outcome_code(outcome_code) {
            return Err(VoucherError::InvalidOutcomeCode);
        }
        Self::attest_inner(env.clone(), attester, voucher_id, outcome_code)
    }

    fn attest_inner(
        env: Env,
        attester: Address,
        voucher_id: u64,
        outcome_code: u32,
        rating: Option<u32>,
    ) -> Result<(), VoucherError> {
        attester.require_auth();

        let config = read_config(&env)?;
        let registry = RegistryClient::new(&env, &config.registry);
        if !registry.is_attester(&attester) {
            return Err(VoucherError::NotAuthorized);
        }

        let mut voucher = read_voucher(&env, voucher_id)?;
        // A provider cannot sign off on its own payment even if it somehow
        // holds an attester role.
        if attester == voucher.provider {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Claimed {
            return Err(VoucherError::InvalidStatus);
        }

        let now = env.ledger().timestamp();
        let day = now / SECONDS_PER_DAY;
        let cap = read_attestation_cap(&env);
        let attested_today = read_attestations(&env, &attester, day);
        if attested_today >= cap {
            return Err(VoucherError::AttestationCapReached);
        }
        let attested_today = attested_today + 1;
        write_attestations(&env, &attester, day, attested_today);

        voucher.status = VoucherStatus::Attested;
        voucher.attested_at = now;
        voucher.attester = Some(attester.clone());
        voucher.outcome_code = outcome_code;
        let window = read_options(&env, voucher_id)
            .dispute_window
            .unwrap_or(config.dispute_window);
        voucher.dispute_deadline = now.checked_add(window).ok_or(VoucherError::MathOverflow)?;
        write_voucher(&env, &mut voucher);

        VoucherAttested {
            attester,
            voucher_id,
            attested_at: now,
            dispute_deadline: voucher.dispute_deadline,
            service_code: voucher.service_code,
            amount: voucher.amount,
            remaining_today: cap - attested_today,
            outcome_code,
        }
        .publish(&env);
        Self::record_attestation(&env, &config, &voucher);
        if let Some(rating) = rating {
            Self::record_rating(&env, &config, &voucher, rating);
        }
        Ok(())
    }

    /// Funder contests the claim before the dispute window closes.
    ///
    /// When a dispute bond is configured, this also moves the bond —
    /// `get_dispute_bond_bps()` of the voucher amount, rounded down — from the
    /// funder into escrow. It comes back if the dispute is upheld or never
    /// resolved, and goes to the clinic if it is rejected; see
    /// `release_bond`. With no bond configured, disputing is free.
    pub fn dispute(
        env: Env,
        funder: Address,
        voucher_id: u64,
        reason_code: u32,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        funder.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }

        let now = env.ledger().timestamp();
        match voucher.status {
            // Provider took the voucher but never delivered.
            VoucherStatus::Claimed => {}
            // Attested, but the funder says otherwise. Only until the
            // window closes.
            VoucherStatus::Attested => {
                if now >= voucher.dispute_deadline {
                    return Err(VoucherError::DisputeWindowClosed);
                }
            }
            _ => return Err(VoucherError::InvalidStatus),
        }

        voucher.status = VoucherStatus::Disputed;
        voucher.disputed_at = now;
        write_voucher(&env, &mut voucher);

        // Fixed now: a later change of the setting cannot alter a bond that
        // has already been posted.
        let bond = Self::bps_of(voucher.amount, read_dispute_bond_bps(&env))?;
        if bond > 0 {
            let config = read_config(&env)?;
            write_dispute_bond(&env, voucher_id, bond);
            increase_open_escrow(&env, bond)?;
            let token_client = token::Client::new(&env, &config.token);
            Self::receive(&env, &token_client, &funder, bond)?;
            DisputeBondPosted {
                funder: funder.clone(),
                voucher_id,
                amount: bond,
            }
            .publish(&env);
        }

        VoucherDisputed {
            funder,
            voucher_id,
            reason_code,
            service_code: voucher.service_code,
            amount: voucher.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Clinic records its response to a funder's dispute. A nonzero response
    /// code may be submitted once while the voucher is disputed.
    pub fn respond_to_dispute(
        env: Env,
        provider: Address,
        voucher_id: u64,
        response_code: u32,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        provider.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if !Self::provider_is_caller(&env, &voucher, &provider)? {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Disputed {
            return Err(VoucherError::InvalidStatus);
        }
        if voucher.response_code != 0 {
            return Err(VoucherError::DisputeAlreadyResponded);
        }
        if response_code == 0 {
            return Err(VoucherError::InvalidResponseCode);
        }

        voucher.response_code = response_code;
        write_voucher(&env, &mut voucher);

        DisputeResponded {
            provider,
            voucher_id,
            response_code,
        }
        .publish(&env);
        Ok(())
    }

    /// Releases escrow to the provider once the dispute window has closed.
    ///
    /// Permissionless: anyone may trigger settlement of an eligible
    /// voucher, so a provider is never dependent on the funder or an
    /// operator to get paid.
    pub fn settle(env: Env, voucher_id: u64) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        let mut voucher = read_voucher(&env, voucher_id)?;

        Self::settlement_ready(&env, &voucher)?;
        Self::pay_out(&env, &config, &mut voucher)?;
        Ok(())
    }

    /// Settles up to `MAX_SETTLE_BATCH` vouchers in one call and returns the
    /// ids that were settled.
    ///
    /// Permissionless, like `settle`, and it uses exactly the same eligibility
    /// checks. A voucher that is unknown, already settled or refunded, still
    /// inside its dispute window, or otherwise ineligible is skipped rather
    /// than reverting the batch, so a keeper can hand it a wallet's worth of
    /// ids without filtering them first. The returned vector contains only the
    /// ids that settled, in the order given.
    ///
    /// Each settlement keeps its own care receipt and its own
    /// `voucher_settled` event; batching changes how many vouchers one
    /// transaction may trigger, not what a settlement records. Transfers are
    /// not grouped by clinic: each voucher pays its clinic, attester and fee
    /// account separately, so the receipts, events and balance checks stay
    /// per voucher.
    ///
    /// More than `MAX_SETTLE_BATCH` ids fail the whole call with
    /// `BatchTooLarge`; the limit is measured against the network's per
    /// invocation write and ledger-entry caps, not guessed. See the contract
    /// reference for the numbers.
    pub fn settle_batch(env: Env, voucher_ids: Vec<u64>) -> Result<Vec<u64>, VoucherError> {
        if voucher_ids.len() > MAX_SETTLE_BATCH {
            return Err(VoucherError::BatchTooLarge);
        }
        let config = read_config(&env)?;
        let mut settled = Vec::new(&env);
        for voucher_id in voucher_ids.iter() {
            // A duplicate of an id already settled earlier in this batch now
            // reads as `Settled` and is skipped, so each voucher settles once.
            let Ok(mut voucher) = read_voucher(&env, voucher_id) else {
                continue;
            };
            if Self::settlement_ready(&env, &voucher).is_err() {
                continue;
            }
            Self::pay_out(&env, &config, &mut voucher)?;
            settled.push_back(voucher_id);
        }
        Ok(settled)
    }

    /// Returns escrow to the funder when care can no longer happen.
    ///
    /// - A `Funded` voucher is refundable once it expires unclaimed, or
    ///   immediately if its provider is no longer active in the registry.
    ///   A clinic suspended after the voucher was funded cannot serve it,
    ///   so the funder should not have to wait for expiry.
    /// - A `Claimed` voucher that was never attested is refundable once
    ///   `CLAIM_GRACE_SECS` have passed after expiry, so a claim alone can
    ///   never lock the funder's money forever. Suspension does not shorten
    ///   this path: care may already have been given before the clinic was
    ///   suspended, and an attester may still confirm it.
    /// - A `Disputed` voucher is refundable to the funder once
    ///   `DISPUTE_RESOLUTION_SECS` have passed after the dispute, if the
    ///   admin has not resolved it.
    ///
    /// Permissionless for the same reason as `settle`.
    pub fn refund(env: Env, voucher_id: u64) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        let mut voucher = read_voucher(&env, voucher_id)?;

        let refundable_at = Self::refundable_at_for(&env, &config, &voucher)?;
        if env.ledger().timestamp() < refundable_at {
            return Err(VoucherError::NotYetExpired);
        }

        Self::pay_back(&env, &config, &mut voucher)?;
        // A dispute nobody resolved in time was not rejected, so a bond, if
        // any, goes back in full.
        Self::release_bond(&env, &config, &voucher, 0)
    }

    /// Cancels a funded voucher and refunds the funder in full, with no fee.
    ///
    /// Only the voucher's funder may cancel it (`NotAuthorized`), and only
    /// while it is still `Funded` (`InvalidStatus`): after the clinic has
    /// claimed it, the clinic is expecting to be paid for care that may
    /// already have happened, so the refund paths are `decline`, `release`
    /// and `refund` instead. Cancelling twice is refused by the same status
    /// check, because the first cancel leaves the voucher `Refunded`.
    ///
    /// The money moves through `pay_back`, the same path `refund` and
    /// `decline` use, so the running escrow total, the clinic's exposure and
    /// the persistent TTL are handled exactly as they are for any other
    /// refund. The voucher keeps the terminal `Refunded` status: no new
    /// status variant is introduced, so existing indexers, `statuses` callers
    /// and the sponsor desk keep decoding it unchanged. `voucher_cancelled`
    /// records *why* it was refunded.
    pub fn cancel(env: Env, funder: Address, voucher_id: u64) -> Result<(), VoucherError> {
        funder.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.funder != funder {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }

        let config = read_config(&env)?;
        Self::pay_back(&env, &config, &mut voucher)?;

        VoucherCancelled {
            funder,
            voucher_id,
            amount: voucher.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Admin resolves a dispute. `refund_funder` picks the winner.
    ///
    /// This is the protocol's honest weak point and it is not hidden:
    /// resolution is a trusted human decision. It is scoped as narrowly as
    /// possible — the admin can only route already-escrowed funds to one of
    /// the two parties, and can never divert them elsewhere.
    pub fn resolve_dispute(
        env: Env,
        admin: Address,
        voucher_id: u64,
        refund_funder: bool,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.status != VoucherStatus::Disputed {
            return Err(VoucherError::InvalidStatus);
        }

        let to_provider = if refund_funder { 0 } else { voucher.amount };
        let fee = Self::fee_for(to_provider, Self::effective_fee_bps(&voucher, &config))?;
        if refund_funder {
            Self::pay_back(&env, &config, &mut voucher)?;
        } else {
            Self::pay_out(&env, &config, &mut voucher)?;
        }
        Self::release_bond(&env, &config, &voucher, to_provider)?;
        if refund_funder {
            Self::record_dispute_upheld(&env, &config, &voucher);
        }

        // Published last: the event is only emitted for a resolution whose
        // transfers actually landed.
        DisputeResolved {
            admin,
            voucher_id,
            refunded_funder: refund_funder,
            to_provider,
            fee,
            to_funder: voucher.amount - to_provider,
        }
        .publish(&env);
        Ok(())
    }

    /// Admin resolves a dispute by splitting the escrow between the parties.
    ///
    /// `to_provider` is the gross part of the voucher awarded to the clinic,
    /// from `0` to the voucher amount. The clinic receives `to_provider` minus
    /// the protocol fee on that part, the fee account receives the fee, and the
    /// funder receives the rest. The three amounts add up to the voucher amount
    /// exactly, whatever `to_provider` is.
    ///
    /// A split of `0` is a full refund and a split of the whole amount is a
    /// full payout; in between, the voucher ends `Settled` because some care
    /// was paid for. A care receipt is minted only when the clinic receives
    /// something, so no receipt exists for a split that refunds everything.
    ///
    /// Like `resolve_dispute`, this is a trusted admin decision, but it can
    /// still route escrow only to the clinic, the fee account and the funder.
    pub fn resolve_split(
        env: Env,
        admin: Address,
        voucher_id: u64,
        to_provider: i128,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.status != VoucherStatus::Disputed {
            return Err(VoucherError::InvalidStatus);
        }
        if to_provider < 0 || to_provider > voucher.amount {
            return Err(VoucherError::InvalidAmount);
        }

        let fee = Self::fee_for(to_provider, Self::effective_fee_bps(&voucher, &config))?;
        let to_funder = voucher.amount - to_provider;

        Self::pay_split(&env, &config, &mut voucher, to_provider, fee, to_funder)?;
        Self::release_bond(&env, &config, &voucher, to_provider)?;
        if to_provider == 0 {
            Self::record_dispute_upheld(&env, &config, &voucher);
        }

        DisputeResolved {
            admin,
            voucher_id,
            refunded_funder: to_provider == 0,
            to_provider,
            fee,
            to_funder,
        }
        .publish(&env);
        Ok(())
    }

    /// Resolves a batch of stale disputes under the default rule: the whole
    /// voucher goes back to the funder, as the permissionless `refund` does
    /// once a dispute has waited `DISPUTE_RESOLUTION_SECS` (30 days).
    ///
    /// `voucher_ids` must hold between 1 and `MAX_BATCH_RESOLVE` ids
    /// (`EmptyBatch`, `BatchTooLarge`), so a keeper clearing a backlog pays
    /// for a bounded transaction. Every listed voucher must exist, be
    /// `Disputed`, and be at or past its resolution deadline: `disputed_at +
    /// DISPUTE_RESOLUTION_SECS` (`VoucherNotFound`, `InvalidStatus`,
    /// `NotYetExpired`).
    ///
    /// All or nothing: if any id fails, the whole call reverts and no voucher
    /// is resolved. Each resolution emits its own `DisputeResolved` and
    /// `VoucherRefunded` event, exactly as `resolve_dispute(..., true)` does.
    /// Returns how many vouchers were resolved.
    pub fn resolve_stale_disputes(
        env: Env,
        admin: Address,
        voucher_ids: Vec<u64>,
    ) -> Result<u32, VoucherError> {
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if voucher_ids.is_empty() {
            return Err(VoucherError::EmptyBatch);
        }
        if voucher_ids.len() > MAX_BATCH_RESOLVE {
            return Err(VoucherError::BatchTooLarge);
        }

        let now = env.ledger().timestamp();
        let mut resolved: u32 = 0;
        for index in 0..voucher_ids.len() {
            let voucher_id = voucher_ids.get_unchecked(index);
            let mut voucher = read_voucher(&env, voucher_id)?;
            if voucher.status != VoucherStatus::Disputed {
                return Err(VoucherError::InvalidStatus);
            }
            let deadline = voucher
                .disputed_at
                .checked_add(DISPUTE_RESOLUTION_SECS)
                .ok_or(VoucherError::MathOverflow)?;
            if now < deadline {
                return Err(VoucherError::NotYetExpired);
            }

            Self::pay_back(&env, &config, &mut voucher)?;

            // Published after the refund landed, with the same fields as
            // `resolve_dispute(admin, voucher_id, true)`.
            DisputeResolved {
                admin: admin.clone(),
                voucher_id,
                refunded_funder: true,
                to_provider: 0,
                fee: 0,
                to_funder: voucher.amount,
            }
            .publish(&env);
            resolved += 1;
        }
        Ok(resolved)
    }

    // ----- administration -----

    /// Nominates a new admin. Takes effect only once they accept.
    ///
    /// Two steps so a typo in the new address cannot permanently strand
    /// dispute resolution. Proposing again replaces the earlier nominee.
    pub fn propose_admin(env: Env, admin: Address, new_admin: Address) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        common::propose_admin(&env, &DataKey::PendingAdmin, &new_admin);
        AdminProposed {
            admin,
            pending_admin: new_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// The nominated address accepts and becomes admin.
    pub fn accept_admin(env: Env, new_admin: Address) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let new_admin = common::take_pending_admin(&env, &DataKey::PendingAdmin, &new_admin)?;

        let mut config = read_config(&env)?;
        config.admin = new_admin.clone();
        write_config(&env, &config);
        AdminChanged { new_admin }.publish(&env);
        Ok(())
    }

    /// Sets how many attestations one attester may make per UTC day.
    ///
    /// Takes effect at once, including for today's count. Must be at least
    /// 1: to stop an attester entirely, remove it from the registry.
    pub fn set_attestation_cap(env: Env, admin: Address, cap: u32) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if cap == 0 {
            return Err(VoucherError::InvalidAttestationCap);
        }

        write_attestation_cap(&env, cap);
        extend_instance(&env);
        AttestationCapChanged { admin, cap }.publish(&env);
        Ok(())
    }

    /// Sets the range a funder's per-voucher dispute window must fall in.
    ///
    /// `min` must be at least 1 and no more than `max`
    /// (`InvalidDisputeWindow`). Affects vouchers funded afterwards; a voucher
    /// keeps the window it was funded with.
    pub fn set_dispute_window_bounds(
        env: Env,
        admin: Address,
        min: u64,
        max: u64,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if min == 0 || min > max {
            return Err(VoucherError::InvalidDisputeWindow);
        }

        write_dispute_window_bounds(&env, (min, max));
        extend_instance(&env);
        DisputeWindowBoundsChanged { admin, min, max }.publish(&env);
        Ok(())
    }

    /// Sets the intervals before expiry at which `check_voucher_expiry`
    /// warns, in seconds. Each interval must be positive
    /// (`InvalidExpiryWarningInterval` otherwise). An empty list disables
    /// warnings; the default is `DEFAULT_EXPIRY_WARNING_INTERVALS`
    /// (seven days and one day).
    pub fn set_expiry_warning_intervals(
        env: Env,
        admin: Address,
        intervals: Vec<u64>,
    ) -> Result<(), VoucherError> {
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        for interval in intervals.iter() {
            if interval == 0 {
                return Err(VoucherError::InvalidExpiryWarningInterval);
            }
        }

        write_expiry_warning_intervals(&env, &intervals);
        extend_instance(&env);
        Ok(())
    }

    /// Intervals before expiry at which `check_voucher_expiry` warns.
    /// Empty means warnings are disabled.
    pub fn get_expiry_warning_intervals(env: Env) -> Vec<u64> {
        read_expiry_warning_intervals(&env)
    }

    /// Permissionless: fires `VoucherExpiringSoon` for the smallest configured
    /// interval that is due and has not yet been warned for this voucher.
    ///
    /// Returns whether a warning fired on this call. Only a `Funded` or
    /// `Claimed` voucher that has not yet expired is considered, so a settled,
    /// refunded, attested or disputed voucher is never warned. Callers can
    /// poll this like `settle` and `refund`; calling it early, late or again
    /// after a warning has fired does nothing harmful.
    pub fn check_voucher_expiry(env: Env, voucher_id: u64) -> Result<bool, VoucherError> {
        let voucher = read_voucher(&env, voucher_id)?;
        if !matches!(
            voucher.status,
            VoucherStatus::Funded | VoucherStatus::Claimed
        ) {
            return Ok(false);
        }
        let now = env.ledger().timestamp();
        if now >= voucher.expires_at {
            return Ok(false);
        }

        let remaining = voucher.expires_at - now;
        let intervals = read_expiry_warning_intervals(&env);
        let mut chosen: Option<u64> = None;
        for interval in intervals.iter() {
            if remaining <= interval && chosen.is_none_or(|current| interval < current) {
                chosen = Some(interval);
            }
        }
        let Some(interval) = chosen else {
            return Ok(false);
        };

        let mut warned = read_expiry_warned(&env, voucher_id);
        if warned.contains(interval) {
            return Ok(false);
        }
        warned.push_back(interval);
        write_expiry_warned(&env, voucher_id, &warned);

        VoucherExpiringSoon {
            funder: voucher.funder,
            voucher_id,
            provider: voucher.provider,
            service_code: voucher.service_code,
            amount: voucher.amount,
            expires_at: voucher.expires_at,
            interval_secs: interval,
            now,
        }
        .publish(&env);
        Ok(true)
    }

    /// Sets the most value one clinic may hold in escrow at once, across all
    /// its open vouchers. `0` means unlimited, the default.
    ///
    /// A limit on loss while clinic verification is young: if a verified
    /// clinic turns out to be fraudulent, at most this much is exposed to it.
    /// Takes effect for new vouchers only; vouchers already funded settle or
    /// refund as normal even if the clinic is above a lowered cap.
    pub fn set_max_escrow_per_provider(
        env: Env,
        admin: Address,
        max: i128,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if max < 0 {
            return Err(VoucherError::InvalidEscrowCap);
        }

        write_escrow_cap(&env, max);
        extend_instance(&env);
        EscrowCapChanged { admin, max }.publish(&env);
        Ok(())
    }

    /// Proposes a new fee, default dispute window and fee account.
    ///
    /// The change is announced first and can only be activated by
    /// `apply_config` after `CONFIG_CHANGE_DELAY_SECS` (72 hours), so a fee
    /// rise cannot land without warning. The fee must not exceed
    /// `MAX_FEE_BPS` (`InvalidFee`) and must still cover
    /// `attester_share_bps` (`InvalidAttesterShare`), which is carved out of
    /// it. The dispute window must lie within the admin-set bounds
    /// (`InvalidDisputeWindow`).
    ///
    /// A voucher already funded keeps the fee it snapshotted; see `Voucher`.
    /// Proposing again replaces the pending change and restarts the delay.
    pub fn propose_config(
        env: Env,
        admin: Address,
        fee_bps: u32,
        dispute_window: u64,
        fee_account: Address,
    ) -> Result<(), VoucherError> {
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        if fee_bps > MAX_FEE_BPS {
            return Err(VoucherError::InvalidFee);
        }
        if fee_bps < config.attester_share_bps {
            return Err(VoucherError::InvalidAttesterShare);
        }
        let (min_window, max_window) = read_dispute_window_bounds(&env);
        if dispute_window < min_window || dispute_window > max_window {
            return Err(VoucherError::InvalidDisputeWindow);
        }

        let effective_at = env
            .ledger()
            .timestamp()
            .checked_add(CONFIG_CHANGE_DELAY_SECS)
            .ok_or(VoucherError::MathOverflow)?;
        write_pending_config(
            &env,
            Some(PendingConfig {
                fee_bps,
                dispute_window,
                fee_account: fee_account.clone(),
                effective_at,
            }),
        );
        extend_instance(&env);

        ConfigProposed {
            admin,
            fee_bps,
            dispute_window,
            fee_account,
            effective_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Activates the proposed configuration once its delay has passed.
    ///
    /// The admin signs, so activation is a deliberate act rather than
    /// something a keeper can time. Fails with `NoPendingConfig` when nothing
    /// is proposed and `ConfigChangeNotReady` before `effective_at`. Only
    /// `fee_bps`, `dispute_window` and `fee_account` change; the token,
    /// registry, receipt book, maximum amount and attester share do not.
    pub fn apply_config(env: Env, admin: Address) -> Result<(), VoucherError> {
        let mut config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        let pending = read_pending_config(&env).ok_or(VoucherError::NoPendingConfig)?;
        if env.ledger().timestamp() < pending.effective_at {
            return Err(VoucherError::ConfigChangeNotReady);
        }
        // The invariants were checked when proposed; check the one that could
        // only move if the contract were upgraded under a pending proposal.
        if pending.fee_bps < config.attester_share_bps {
            return Err(VoucherError::InvalidAttesterShare);
        }

        config.fee_bps = pending.fee_bps;
        config.dispute_window = pending.dispute_window;
        config.fee_account = pending.fee_account.clone();
        write_config(&env, &config);
        write_pending_config(&env, None);
        extend_instance(&env);

        ConfigChanged {
            admin,
            fee_bps: pending.fee_bps,
            dispute_window: pending.dispute_window,
            fee_account: pending.fee_account,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets the bond a funder posts to dispute, in basis points of the voucher
    /// amount. `0`, the default, makes disputing free; the most allowed is
    /// `MAX_DISPUTE_BOND_BPS` (`InvalidDisputeBond`).
    ///
    /// Applies to disputes raised afterwards. A bond already posted keeps the
    /// amount it was posted with.
    pub fn set_dispute_bond_bps(env: Env, admin: Address, bps: u32) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if bps > MAX_DISPUTE_BOND_BPS {
            return Err(VoucherError::InvalidDisputeBond);
        }

        write_dispute_bond_bps(&env, bps);
        extend_instance(&env);
        DisputeBondChanged { admin, bps }.publish(&env);
        Ok(())
    }

    /// Sets the hold period between the dispute deadline and settlement.
    ///
    /// `delay` is seconds added after `dispute_deadline`; `0`, the default,
    /// restores immediate settlement once the dispute window closes. During the
    /// hold `settle` fails with `SettlementDelayActive`, giving the admin time
    /// to review. The delay is read when `settle` runs, so a change applies to
    /// every attested voucher not yet settled.
    pub fn set_settlement_delay(env: Env, admin: Address, delay: u64) -> Result<(), VoucherError> {
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        write_settlement_delay(&env, delay);
        extend_instance(&env);
        SettlementDelayChanged { admin, delay }.publish(&env);
        Ok(())
    }

    /// Schedules a new maximum voucher amount at least 24 hours in advance.
    ///
    /// Replacing a pending change restarts the notice period. The active cap
    /// remains in force until `activate_max_amount` succeeds.
    pub fn schedule_max_amount(
        env: Env,
        admin: Address,
        max_amount: i128,
        effective_at: u64,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        if max_amount <= 0 {
            return Err(VoucherError::InvalidMaxAmount);
        }
        let earliest = env
            .ledger()
            .timestamp()
            .checked_add(MAX_AMOUNT_CHANGE_DELAY_SECS)
            .ok_or(VoucherError::MathOverflow)?;
        if effective_at < earliest {
            return Err(VoucherError::MaxAmountNoticeTooShort);
        }

        write_pending_max_amount(&env, Some((max_amount, effective_at)));
        extend_instance(&env);
        Ok(())
    }

    /// Activates the scheduled maximum amount once its notice period ends.
    ///
    /// Permissionless so the change does not depend on the admin being online
    /// at the activation time.
    pub fn activate_max_amount(env: Env) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let mut config = read_config(&env)?;
        let (max_amount, effective_at) =
            read_pending_max_amount(&env).ok_or(VoucherError::NoPendingMaxAmount)?;
        if env.ledger().timestamp() < effective_at {
            return Err(VoucherError::MaxAmountChangeNotReady);
        }

        config.max_amount = max_amount;
        write_config(&env, &config);
        write_pending_max_amount(&env, None);
        extend_instance(&env);
        Ok(())
    }

    // ----- views -----

    /// `(min, max)` seconds a funder's per-voucher dispute window may take.
    pub fn get_dispute_window_bounds(env: Env) -> (u64, u64) {
        read_dispute_window_bounds(&env)
    }

    /// The options a voucher was funded with; all off for a plain voucher.
    pub fn get_voucher_options(env: Env, voucher_id: u64) -> Result<VoucherOptions, VoucherError> {
        read_voucher(&env, voucher_id)?;
        Ok(read_options(&env, voucher_id))
    }

    /// Most value one clinic may hold in escrow at once; `0` is unlimited.
    pub fn get_max_escrow_per_provider(env: Env) -> i128 {
        read_escrow_cap(&env)
    }

    /// Value above which a voucher must carry a presence commitment; `0`
    /// means the protocol imposes no requirement.
    pub fn get_presence_threshold(env: Env) -> i128 {
        read_presence_threshold(&env)
    }

    /// Bond a funder posts to dispute, in basis points of the voucher amount;
    /// `0` means disputing is free.
    pub fn get_dispute_bond_bps(env: Env) -> u32 {
        read_dispute_bond_bps(&env)
    }

    /// Bond currently held for a voucher's open dispute; `0` when none is.
    pub fn get_dispute_bond(env: Env, voucher_id: u64) -> i128 {
        read_dispute_bond(&env, voucher_id)
    }

    /// The clinic's open vouchers: how many, and how much they escrow.
    pub fn get_exposure(env: Env, provider: Address) -> Exposure {
        read_exposure(&env, &provider)
    }

    /// Seconds held after `dispute_deadline` before `settle` may run; `0`
    /// means no extra hold.
    pub fn get_settlement_delay(env: Env) -> u64 {
        read_settlement_delay(&env)
    }

    /// Priority score for a disputed voucher: higher is more urgent.
    ///
    /// The score is `amount * (age_seconds + 1)`, where `age_seconds` is the
    /// time since the voucher was disputed (`now - disputed_at`). A larger
    /// voucher, or an older dispute, scores higher. Integers throughout; the
    /// score saturates at `i128::MAX` rather than overflowing.
    ///
    /// Only `Disputed` vouchers have a priority: any other status returns
    /// `InvalidStatus`. The admin UI reads this view and sorts by score.
    pub fn dispute_priority(env: Env, voucher_id: u64) -> Result<i128, VoucherError> {
        let voucher = read_voucher(&env, voucher_id)?;
        if voucher.status != VoucherStatus::Disputed {
            return Err(VoucherError::InvalidStatus);
        }
        let now = env.ledger().timestamp();
        let age = now.saturating_sub(voucher.disputed_at);
        let age_weight = i128::from(age).saturating_add(1);
        Ok(voucher.amount.saturating_mul(age_weight))
    }

    /// Counts and totals of vouchers in each status across all clinics.
    ///
    /// Returned in `VoucherStatus` order (0 `Funded` through 5 `Refunded`),
    /// one row per status including empty buckets. Maintained on every voucher
    /// write, so the indexer can reconcile its event-derived projections
    /// against these totals without scanning vouchers.
    pub fn status_aggregates(env: Env) -> Vec<StatusAggregate> {
        Self::aggregates_for(&env, None)
    }

    /// Counts and totals of one clinic's vouchers in each status.
    ///
    /// Same rows and order as `status_aggregates`, scoped to `provider` across
    /// all its services. A reassigned beneficiary reference does not change
    /// these totals; a redirect moves the voucher from the old clinic's bucket
    /// to the new one.
    pub fn clinic_aggregates(env: Env, provider: Address) -> Vec<StatusAggregate> {
        Self::aggregates_for(&env, Some(provider))
    }

    /// Most attestations one attester may make per UTC day.
    pub fn get_attestation_cap(env: Env) -> u32 {
        read_attestation_cap(&env)
    }

    /// Attestations `attester` may still make today (UTC).
    pub fn attestations_left(env: Env, attester: Address) -> u32 {
        let day = env.ledger().timestamp() / SECONDS_PER_DAY;
        read_attestation_cap(&env).saturating_sub(read_attestations(&env, &attester, day))
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        common::read_pending_admin(&env, &DataKey::PendingAdmin)
    }

    /// Scheduled maximum amount and effective time, if a change is pending.
    pub fn get_pending_max_amount(env: Env) -> Option<(i128, u64)> {
        read_pending_max_amount(&env)
    }

    /// Earliest ledger time at which `refund` will succeed, or
    /// `InvalidStatus` if this voucher can no longer be refunded.
    ///
    /// A funded voucher whose provider is no longer active returns the
    /// current ledger time: it is refundable now, before expiry.
    pub fn refundable_at(env: Env, voucher_id: u64) -> Result<u64, VoucherError> {
        let voucher = read_voucher(&env, voucher_id)?;
        let config = read_config(&env)?;
        Self::refundable_at_for(&env, &config, &voucher)
    }

    pub fn get_voucher(env: Env, voucher_id: u64) -> Result<Voucher, VoucherError> {
        read_voucher(&env, voucher_id)
    }

    /// Current status of up to `MAX_STATUSES_PER_CALL` vouchers, in the order
    /// the ids were given.
    ///
    /// Ids that do not exist are omitted, and ids beyond the cap are ignored,
    /// so page a larger list with repeated calls. This is a view: it never
    /// bumps a voucher's TTL, which is what makes refreshing a wallet cheap.
    pub fn statuses(env: Env, ids: Vec<u64>) -> Vec<(u64, VoucherStatus)> {
        let mut statuses = Vec::new(&env);
        for index in 0..ids.len().min(MAX_STATUSES_PER_CALL) {
            let id = ids.get_unchecked(index);
            if let Ok(voucher) = read_voucher_without_extend(&env, id) {
                statuses.push_back((id, voucher.status));
            }
        }
        statuses
    }

    /// The fields `sponsor` needs to match this voucher, in one call.
    ///
    /// `(beneficiary_ref, funder, provider, service_code, amount, status,
    /// created_at, expires_at)`, where `status` is the voucher's
    /// `VoucherStatus` as a number: 0 `Funded`, 1 `Claimed`, 2 `Attested`,
    /// 3 `Settled`, 4 `Disputed`, 5 `Refunded`. `None` when the voucher
    /// does not exist.
    ///
    /// Declared over primitives so the two contracts share no types and can
    /// be upgraded independently.
    #[allow(clippy::type_complexity)]
    pub fn voucher_summary(
        env: Env,
        voucher_id: u64,
    ) -> Option<(BytesN<32>, Address, Address, u32, i128, u32, u64, u64)> {
        let voucher = read_voucher(&env, voucher_id).ok()?;
        Some((
            voucher.beneficiary_ref,
            voucher.funder,
            voucher.provider,
            voucher.service_code,
            voucher.amount,
            voucher.status as u32,
            voucher.created_at,
            voucher.expires_at,
        ))
    }

    pub fn get_config(env: Env) -> Result<Config, VoucherError> {
        read_config(&env)
    }

    /// The configuration change waiting out its delay, or `None`.
    pub fn get_pending_config(env: Env) -> Option<PendingConfig> {
        read_pending_config(&env)
    }

    pub fn next_voucher_id(env: Env) -> u64 {
        peek_next_id(&env)
    }

    /// Fee and net payout for an amount, without mutating anything.
    /// Lets a client show the provider exactly what will land.
    pub fn quote(env: Env, amount: i128) -> Result<(i128, i128), VoucherError> {
        if amount < 0 {
            return Err(VoucherError::InvalidAmount);
        }
        let config = read_config(&env)?;
        let fee = Self::fee_for(amount, config.fee_bps)?;
        Ok((fee, amount - fee))
    }

    /// Read-only solvency check: `(open_escrow, token_balance)`.
    ///
    /// `open_escrow` is the running total of amounts belonging to vouchers
    /// that have been funded and not yet settled or refunded, plus the bonds
    /// of open disputes. `token_balance`
    /// is the contract's actual balance of the settlement token. The two are
    /// equal when the accounting is correct; anything else is a bug or tokens
    /// sent to the contract outside a voucher.
    ///
    /// No authorisation: anyone may run the check.
    pub fn escrow_summary(env: Env) -> Result<(i128, i128), VoucherError> {
        let config = read_config(&env)?;
        let open_escrow = read_open_escrow(&env);
        let token_balance =
            token::Client::new(&env, &config.token).balance(&env.current_contract_address());
        Ok((open_escrow, token_balance))
    }

        let voucher_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextVoucherId)
            .unwrap_or(1);
        env.storage()
            .instance()
            .set(&DataKey::NextVoucherId, &(voucher_id + 1));

    /// Upgrades the contract's Wasm byte-code in place. Admin only.
    pub fn upgrade(
        env: Env,
        admin: Address,
        new_wasm_hash: BytesN<32>,
    ) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        #[allow(deprecated)]
        env.deployer()
            .update_current_contract_wasm(new_wasm_hash.clone());
        extend_instance(&env);
        events::Upgraded { new_wasm_hash }.publish(&env);
        Ok(())
    }

    /// Migrates the contract storage layout after an upgrade. Admin only.
    ///
    /// Rewrites every legacy positional voucher entry as the current layout,
    /// preserving every field and `updated_ledger`, then bumps the storage
    /// version. Idempotent: current and unexpected entries are left alone.
    pub fn migrate(env: Env, admin: Address) -> Result<(), VoucherError> {
        let _guard = common::enter(&env)?;
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        migrate_legacy_vouchers(&env);
        let current_version = Self::get_storage_version(env.clone());
        let new_version = current_version.saturating_add(1);
        env.storage()
            .instance()
            .set(&DataKey::StorageVersion, &new_version);
        extend_instance(&env);
        common::write_contract_info(&env, FEATURES);
        Ok(())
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
    /// Written to instance storage when the contract is initialised and
    /// refreshed by `migrate`. External tools and the indexer read it to see
    /// which build and optional features a deployment runs. No signature is
    /// required.
    pub fn contract_info(env: Env) -> common::ContractInfo {
        common::read_contract_info(&env, FEATURES)
    }

    // ----- internal -----

    /// Builds the six status rows for the global view (`provider` is `None`)
    /// or for one clinic's view.
    fn aggregates_for(env: &Env, provider: Option<Address>) -> Vec<StatusAggregate> {
        let statuses = [
            VoucherStatus::Funded,
            VoucherStatus::Claimed,
            VoucherStatus::Attested,
            VoucherStatus::Settled,
            VoucherStatus::Disputed,
            VoucherStatus::Refunded,
        ];
        let mut rows = Vec::new(env);
        for status in statuses {
            let key = match &provider {
                Some(address) => DataKey::ClinicStatusAggregate(address.clone(), status),
                None => DataKey::StatusAggregate(status),
            };
            let aggregate = read_aggregate(env, &key);
            rows.push_back(StatusAggregate {
                status,
                count: aggregate.count,
                total: aggregate.total,
            });
        }
        rows
    }

    /// Validates and escrows a new voucher. Shared by `create_voucher` and
    /// `create_voucher_with_options`.
    #[allow(clippy::too_many_arguments)]
    fn fund(
        env: &Env,
        funder: Address,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        expires_at: u64,
        options: VoucherOptions,
        expected_price: Option<i128>,
    ) -> Result<u64, VoucherError> {
        funder.require_auth();

        if amount <= 0 {
            return Err(VoucherError::InvalidAmount);
        }
        let now = env.ledger().timestamp();
        if expires_at <= now {
            return Err(VoucherError::InvalidExpiry);
        }
        if let Some(window) = options.dispute_window {
            let (min, max) = read_dispute_window_bounds(env);
            if window < min || window > max {
                return Err(VoucherError::InvalidDisputeWindow);
            }
        }
        // Above the admin-set value, the patient's secret is mandatory: a
        // clinic cannot take a high-value voucher without the patient present.
        let presence_threshold = read_presence_threshold(env);
        if presence_threshold > 0
            && amount > presence_threshold
            && options.presence_commitment.is_none()
        {
            return Err(VoucherError::PresenceCommitmentRequired);
        }

        let config = read_config(env)?;
        let registry = RegistryClient::new(env, &config.registry);
        // Fund against the clinic that owns the provider today. A voucher
        // funded to an old owner address after a transfer names the current
        // owner, so its exposure, capacity and settlement all follow the
        // clinic rather than a retired address.
        let provider = registry.resolve_provider(&provider);
        // A clinic funding its own voucher could claim and settle care it
        // never gave.
        if funder == provider {
            return Err(VoucherError::SelfFunded);
        }

        if !registry.is_active_provider(&provider) {
            return Err(VoucherError::ProviderNotActive);
        }

        // Zero means the provider does not offer this service, or has
        // deactivated it.
        let price = registry.get_service_price(&provider, &service_code);
        if price == 0 {
            return Err(VoucherError::ServiceNotOffered);
        }
        // The funder signed a specific price. Reject before any money moves
        // if the clinic has changed it since, in either direction.
        if let Some(expected) = expected_price {
            if price != expected {
                return Err(VoucherError::PriceChanged);
            }
        }
        if amount < price {
            return Err(VoucherError::AmountBelowPrice);
        }
        let max_amount = price
            .checked_add(Self::bps_of(price, MAX_OVERPAY_BPS)?)
            .ok_or(VoucherError::MathOverflow)?;
        if amount > config.max_amount {
            return Err(VoucherError::AmountExceedsMax);
        }
        if amount > max_amount {
            return Err(VoucherError::AmountAboveMaxPrice);
        }
        // Listed, but paused by the clinic (e.g. out of test kits).
        if !registry.is_service_available(&provider, &service_code) {
            return Err(VoucherError::ServiceUnavailable);
        }

        // The clinic's own capacity, then the protocol's per-clinic cap.
        let exposure = read_exposure(env, &provider);
        let capacity = registry.get_capacity(&provider);
        if capacity > 0 && exposure.vouchers >= capacity {
            return Err(VoucherError::ProviderAtCapacity);
        }
        let escrowed = exposure
            .value
            .checked_add(amount)
            .ok_or(VoucherError::MathOverflow)?;
        let escrow_cap = read_escrow_cap(env);
        if escrow_cap > 0 && escrowed > escrow_cap {
            return Err(VoucherError::EscrowCapReached);
        }

        // Escrow first, record second: if the transfer fails the whole
        // invocation reverts and no voucher is written.
        let token_client = token::Client::new(env, &config.token);
        Self::receive(env, &token_client, &funder, amount)?;
        increase_open_escrow(env, amount)?;

        write_exposure(
            env,
            &provider,
            &Exposure {
                vouchers: exposure
                    .vouchers
                    .checked_add(1)
                    .ok_or(VoucherError::MathOverflow)?,
                value: escrowed,
            },
        );

        let id = bump_next_id(env)?;
        let mut voucher = Voucher {
            id,
            funder: funder.clone(),
            provider: provider.clone(),
            beneficiary_ref: beneficiary_ref.clone(),
            service_code,
            amount,
            created_at,
            expires_at,
            status: VoucherStatus::Active,
            dispute_deadline: 0,
            dispute_reason: 0,
            response_code: 0,
            memo: options.memo.clone(),
            outcome_code: types::OUTCOME_UNSPECIFIED,
            co_funder: None,
            co_funder_share: 0,
            fee_bps: config.fee_bps,
        };

        env.storage()
            .persistent()
            .set(&DataKey::Voucher(voucher_id), &voucher);

        events::VoucherCreated {
            funder,
            provider,
            beneficiary_ref,
            voucher_id,
            service_code,
            amount,
            created_at,
            expires_at,
            programme_tag,
        }
        .publish(&env);

        Ok(voucher_id)
    }

    /// Claims a voucher, with the presence secret when it has a commitment.
    fn claim_voucher(
        env: &Env,
        provider: Address,
        voucher_id: u64,
        secret: Option<Bytes>,
    ) -> Result<(), VoucherError> {
        provider.require_auth();

        let mut voucher = read_voucher(env, voucher_id)?;
        if !Self::provider_is_caller(env, &voucher, &provider)? {
            return Err(VoucherError::NotAuthorized);
        }
        if voucher.status != VoucherStatus::Funded {
            return Err(VoucherError::InvalidStatus);
        }

        match (read_options(env, voucher_id).presence_commitment, secret) {
            (None, None) => {}
            (Some(_), None) => return Err(VoucherError::PresenceProofRequired),
            (None, Some(_)) => return Err(VoucherError::NoPresenceCommitment),
            (Some(commitment), Some(secret)) => {
                let digest: BytesN<32> = env.crypto().sha256(&secret).into();
                if digest != commitment {
                    return Err(VoucherError::InvalidPresenceProof);
                }
            }
        }

        let config = read_config(env)?;
        let now = env.ledger().timestamp();
        let registry = RegistryClient::new(env, &config.registry);
        let grace_until = if registry.is_active_provider(&provider) {
            0
        } else {
            let until = registry.deactivation_grace_until(&provider);
            if until == 0 || now >= until {
                return Err(VoucherError::ProviderNotActive);
            }
            until
        };
        if now >= voucher.expires_at {
            return Err(VoucherError::VoucherExpired);
        }

        voucher.status = VoucherStatus::Claimed;
        voucher.claimed_at = now;
        write_voucher(env, &mut voucher);

        VoucherClaimed {
            provider: provider.clone(),
            voucher_id,
            claimed_at: now,
            service_code: voucher.service_code,
            amount: voucher.amount,
        }
        .publish(env);
        if grace_until > 0 {
            VoucherRedeemedInGrace {
                provider,
                voucher_id,
                grace_until,
            }
            .publish(env);
        }
        Ok(())
    }

    /// Whether `caller` is the clinic that owns this voucher's provider
    /// today.
    ///
    /// Vouchers funded before a clinic changed owner store the old address.
    /// The registry's permanent alias resolves it, so the new owner can claim,
    /// decline, release, respond and be paid. The old owner cannot: the
    /// comparison is always against the resolved address, never against the
    /// stored one, so handing the clinic over also hands over its open
    /// vouchers.
    fn provider_is_caller(
        env: &Env,
        voucher: &Voucher,
        caller: &Address,
    ) -> Result<bool, VoucherError> {
        let config = read_config(env)?;
        let owner = RegistryClient::new(env, &config.registry).resolve_provider(&voucher.provider);
        Ok(owner == *caller)
    }

    /// Whether a voucher may settle now: it must be attested, and its
    /// dispute window must have closed. `settle` and `settle_batch` share
    /// this check so batch eligibility cannot drift from single settlement.
    fn settlement_ready(env: &Env, voucher: &Voucher) -> Result<(), VoucherError> {
        if voucher.status != VoucherStatus::Attested {
            return Err(VoucherError::InvalidStatus);
        }
        if env.ledger().timestamp() < voucher.dispute_deadline {
            return Err(VoucherError::DisputeWindowOpen);
        }
        Ok(())
    }

    /// The fee basis points this voucher settles at.
    ///
    /// A voucher funded since the snapshot was introduced carries its own
    /// `fee_bps`. One written before that settles at the current configured
    /// fee, which is exactly the pre-snapshot behaviour.
    fn effective_fee_bps(voucher: &Voucher, config: &Config) -> u32 {
        if voucher.fee_bps == types::UNKNOWN_FEE_BPS {
            config.fee_bps
        } else {
            voucher.fee_bps
        }
    }

    /// Takes a voucher that is leaving escrow off its clinic's exposure.
    /// Saturating, so a voucher funded before tracking existed cannot
    /// underflow the record.
    fn release_exposure(env: &Env, voucher: &Voucher) {
        let exposure = read_exposure(env, &voucher.provider);
        write_exposure(
            env,
            &voucher.provider,
            &Exposure {
                vouchers: exposure.vouchers.saturating_sub(1),
                value: (exposure.value - voucher.amount).max(0),
            },
        );
    }

    fn refundable_at_for(
        env: &Env,
        config: &Config,
        voucher: &Voucher,
    ) -> Result<u64, VoucherError> {
        match voucher.status {
            VoucherStatus::Funded => {
                let now = env.ledger().timestamp();
                // Keep the ordinary expiry path free of a cross-contract
                // call, so a registry problem can never block a refund that
                // was already due. Only a voucher still inside its validity
                // needs the registry to decide whether the clinic can serve
                // it at all.
                if now >= voucher.expires_at {
                    Ok(voucher.expires_at)
                } else {
                    let registry = RegistryClient::new(env, &config.registry);
                    if registry.is_active_provider(&voucher.provider) {
                        Ok(voucher.expires_at)
                    } else {
                        let grace_until = registry.deactivation_grace_until(&voucher.provider);
                        if grace_until > now {
                            Ok(grace_until.min(voucher.expires_at))
                        } else {
                            Ok(now)
                        }
                    }
                }
            }
            VoucherStatus::Claimed => voucher
                .expires_at
                .checked_add(CLAIM_GRACE_SECS)
                .ok_or(VoucherError::MathOverflow),
            VoucherStatus::Disputed => voucher
                .disputed_at
                .checked_add(DISPUTE_RESOLUTION_SECS)
                .ok_or(VoucherError::MathOverflow),
            _ => Err(VoucherError::InvalidStatus),
        }
    }

    /// Basis-point fee. Integer math throughout; truncation favours the
    /// provider, never the protocol.
    fn fee_for(amount: i128, fee_bps: u32) -> Result<i128, VoucherError> {
        Self::bps_of(amount, fee_bps)
    }

    /// Share of `amount` in basis points, rounded down.
    ///
    /// Split into whole 10,000s and the remainder so the multiplication
    /// cannot overflow for any non-negative `amount` and `bps` up to
    /// 10,000: `i128::MAX` at the 1,000 bps fee cap has an exact fee even
    /// though `amount * bps` does not fit. Truncation favours the provider.
    fn bps_of(amount: i128, bps: u32) -> Result<i128, VoucherError> {
        if amount < 0 {
            return Err(VoucherError::InvalidAmount);
        }
        let bps = i128::from(bps);
        let whole = (amount / BPS_DENOMINATOR)
            .checked_mul(bps)
            .ok_or(VoucherError::MathOverflow)?;
        let remainder = (amount % BPS_DENOMINATOR) * bps / BPS_DENOMINATOR;
        whole
            .checked_add(remainder)
            .ok_or(VoucherError::MathOverflow)
    }

    /// Fails with `EscrowShortfall` when the contract holds less of the token
    /// than `amount`.
    ///
    /// Escrow is one token balance shared by every open voucher, so this can
    /// only happen if the issuer clawed funds back from the contract. Checking
    /// first turns what would be a host panic deep inside the token into a
    /// defined error, and the whole invocation reverts: nothing is half-paid.
    fn ensure_escrow_covers(
        env: &Env,
        token_client: &token::Client,
        amount: i128,
    ) -> Result<(), VoucherError> {
        if token_client.balance(&env.current_contract_address()) < amount {
            return Err(VoucherError::EscrowShortfall);
        }
        Ok(())
    }

    /// Pulls `amount` from `from` into escrow and checks the escrow balance
    /// rose by exactly `amount`.
    ///
    /// Every voucher's escrow is one shared token balance, and `open_escrow`
    /// counts what was requested. A token that skims a transfer fee or runs
    /// a hook that redirects part of it would otherwise leave the voucher
    /// recording more than the contract holds, and the shortfall would land
    /// silently on whichever voucher pays out last. Measuring the balance
    /// makes such a token fail closed with `TokenAmountMismatch` instead.
    fn receive(
        env: &Env,
        token_client: &token::Client,
        from: &Address,
        amount: i128,
    ) -> Result<(), VoucherError> {
        let escrow = env.current_contract_address();
        let before = token_client.balance(&escrow);
        token_client.transfer(from, &escrow, &amount);
        let after = token_client.balance(&escrow);
        Self::require_moved(before, after, amount)
    }

    /// Moves `amount` out of escrow, turning a refused transfer — a frozen
    /// (deauthorized) escrow or recipient — into `TokenTransferFailed`.
    ///
    /// It then checks the escrow fell by exactly `amount` (a token that
    /// debits more would eat into other vouchers' escrow) and the recipient
    /// rose by exactly `amount` (a token that delivers less would short the
    /// clinic, attester or funder). Either mismatch is `TokenAmountMismatch`.
    fn send(
        env: &Env,
        token_client: &token::Client,
        to: &Address,
        amount: i128,
    ) -> Result<(), VoucherError> {
        let escrow = env.current_contract_address();
        let escrow_before = token_client.balance(&escrow);
        let to_before = token_client.balance(to);
        match token_client.try_transfer(&escrow, to, &amount) {
            Ok(Ok(())) => {}
            _ => return Err(VoucherError::TokenTransferFailed),
        }
        let escrow_after = token_client.balance(&escrow);
        let to_after = token_client.balance(to);
        Self::require_moved(escrow_after, escrow_before, amount)?;
        Self::require_moved(to_before, to_after, amount)
    }

    /// `TokenAmountMismatch` unless `after - before == amount`.
    fn require_moved(before: i128, after: i128, amount: i128) -> Result<(), VoucherError> {
        match after.checked_sub(before) {
            Some(moved) if moved == amount => Ok(()),
            _ => Err(VoucherError::TokenAmountMismatch),
        }
    }

    /// Mints the care receipt, turning a refusal by the receipt book into
    /// `ReceiptMintFailed` so the whole settlement rolls back.
    fn mint_receipt(
        env: &Env,
        config: &Config,
        voucher: &Voucher,
        amount: i128,
    ) -> Result<(), VoucherError> {
        let fee = Self::fee_for(amount, config.fee_bps)?;
        let net = amount - fee;
        let minted = ReceiptClient::new(env, &config.receipt_book).try_mint(
            &env.current_contract_address(),
            &voucher.id,
            &voucher.beneficiary_ref,
            &voucher.provider,
            &voucher.service_code,
            &amount,
            &fee,
            &net,
        );
        match minted {
            Ok(Ok(())) => Ok(()),
            _ => Err(VoucherError::ReceiptMintFailed),
        }
    }

    /// Pays the provider, splits the fee between the attester and the fee
    /// account, and mints the care receipt.
    ///
    /// `Config` guarantees `attester_share_bps <= fee_bps`, so the attester
    /// share can never exceed the fee and the three payouts always sum to the
    /// voucher amount exactly:
    ///
    /// ```text
    /// net             = amount - fee
    /// attester_share  = amount * attester_share_bps / 10_000
    /// fee_account     = fee - attester_share
    /// ```
    ///
    /// A voucher attested before attesters were stored has no attester to pay,
    /// so the whole fee goes to the fee account, as it did before.
    fn pay_out(env: &Env, config: &Config, voucher: &mut Voucher) -> Result<(), VoucherError> {
        // The clinic that owns the provider today. A voucher funded before an
        // ownership transfer stores the old address; the registry alias points
        // it at the new owner so the money follows the clinic.
        let payee = RegistryClient::new(env, &config.registry).resolve_provider(&voucher.provider);
        let fee = Self::fee_for(voucher.amount, Self::effective_fee_bps(voucher, config))?;
        let net = voucher.amount - fee;
        let attester_share = match &voucher.attester {
            Some(_) => Self::bps_of(voucher.amount, config.attester_share_bps)?,
            None => 0,
        };
        let fee_account_share = fee - attester_share;

        let token_client = token::Client::new(env, &config.token);

        // Effects first: a token or provider contract that re-enters from
        // inside a transfer sees a settled voucher and cannot be paid twice.
        // Any error below rolls the whole call back, status included.
        voucher.status = VoucherStatus::Settled;
        write_voucher(env, voucher);

        Self::ensure_escrow_covers(env, &token_client, voucher.amount)?;
        Self::send(env, &token_client, &payee, net)?;
        if let Some(attester) = &voucher.attester {
            if attester_share > 0 {
                Self::send(env, &token_client, attester, attester_share)?;
            }
        }
        if fee_account_share > 0 {
            Self::send(env, &token_client, &config.fee_account, fee_account_share)?;
        }
        decrease_open_escrow(env, voucher.amount)?;
        Self::release_exposure(env, voucher);

        Self::mint_receipt(env, config, voucher, &payee, voucher.amount)?;

        VoucherSettled {
            provider: payee,
            voucher_id: voucher.id,
            net,
            fee,
            attester_share,
            service_code: voucher.service_code,
            amount: voucher.amount,
        }
        .publish(env);
        Ok(())
    }

    /// Pays a resolved dispute in parts: `to_provider` gross to the clinic
    /// (minus its fee), the fee to the fee account and `to_funder` back to the
    /// funder. The caller has already checked that the parts add up.
    fn pay_split(
        env: &Env,
        config: &Config,
        voucher: &mut Voucher,
        to_provider: i128,
        fee: i128,
        to_funder: i128,
    ) -> Result<(), VoucherError> {
        let payee = RegistryClient::new(env, &config.registry).resolve_provider(&voucher.provider);
        let net = to_provider - fee;
        let token_client = token::Client::new(env, &config.token);

        voucher.status = if to_provider == 0 {
            VoucherStatus::Refunded
        } else {
            VoucherStatus::Settled
        };
        write_voucher(env, voucher);

        Self::ensure_escrow_covers(env, &token_client, voucher.amount)?;
        if net > 0 {
            Self::send(env, &token_client, &payee, net)?;
        }
        if fee > 0 {
            Self::send(env, &token_client, &config.fee_account, fee)?;
        }
        if to_funder > 0 {
            Self::refund_funders(env, config, voucher, to_funder)?;
        }
        // The whole voucher has left escrow, whichever way it was split.
        decrease_open_escrow(env, voucher.amount)?;
        Self::release_exposure(env, voucher);

        // No care was paid for when the split sends everything back, so no
        // receipt is minted and the beneficiary's episode count stays put.
        if to_provider > 0 {
            Self::mint_receipt(env, config, voucher, &payee, to_provider)?;
        }
        Ok(())
    }

    /// Pays out the bond of a dispute that has just ended, if one was posted.
    ///
    /// The clinic receives the share of the bond that matches its share of the
    /// voucher, and the funder the rest: all of it back when the dispute is
    /// upheld in full, none when it is rejected, and pro rata on a split
    /// (rounded in the funder's favour). A forfeited bond goes to the clinic,
    /// which waited for its money, and not to the protocol, whose admin
    /// decides the dispute and must not profit from rejecting it.
    fn release_bond(
        env: &Env,
        config: &Config,
        voucher: &Voucher,
        to_provider: i128,
    ) -> Result<(), VoucherError> {
        let bond = read_dispute_bond(env, voucher.id);
        if bond == 0 {
            return Ok(());
        }
        let forfeited = bond
            .checked_mul(to_provider)
            .and_then(|share| share.checked_div(voucher.amount))
            .ok_or(VoucherError::MathOverflow)?;
        let returned = bond - forfeited;

        // Removed before any transfer, so it can never be paid out twice.
        remove_dispute_bond(env, voucher.id);
        let token_client = token::Client::new(env, &config.token);
        let payee = RegistryClient::new(env, &config.registry).resolve_provider(&voucher.provider);
        Self::ensure_escrow_covers(env, &token_client, bond)?;
        if returned > 0 {
            Self::send(env, &token_client, &voucher.funder, returned)?;
        }
        if forfeited > 0 {
            Self::send(env, &token_client, &payee, forfeited)?;
        }
        decrease_open_escrow(env, bond)?;

        DisputeBondReleased {
            funder: voucher.funder.clone(),
            provider: payee,
            voucher_id: voucher.id,
            returned,
            forfeited,
        }
        .publish(env);
        Ok(())
    }

    /// Counts an attestation in the registry.
    ///
    /// Best effort, like `record_dispute_upheld`: a registry that has not
    /// named this contract refuses the call, and statistics must never stop
    /// care from being attested or a funder from being refunded.
    fn record_attestation(env: &Env, config: &Config, voucher: &Voucher) {
        if let Some(attester) = &voucher.attester {
            let _ = RegistryClient::new(env, &config.registry).try_record_attestation(
                &env.current_contract_address(),
                attester,
                &voucher.id,
            );
        }
    }

    /// Forwards the attester's provider score to the registry, best effort:
    /// a registry failure must not block attestation or the voucher write.
    fn record_rating(env: &Env, config: &Config, voucher: &Voucher, rating: u32) {
        if let Some(attester) = &voucher.attester {
            let _ = RegistryClient::new(env, &config.registry).try_record_rating(
                &env.current_contract_address(),
                attester,
                &voucher.provider,
                &voucher.id,
                &rating,
            );
        }
    }

    /// Counts an upheld dispute against the attester of record, if any.
    fn record_dispute_upheld(env: &Env, config: &Config, voucher: &Voucher) {
        if let Some(attester) = &voucher.attester {
            let _ = RegistryClient::new(env, &config.registry).try_record_dispute_upheld(
                &env.current_contract_address(),
                attester,
                &voucher.id,
            );
        }
    }

    /// Mints the care receipt for `amount` gross to `payee`, or fails with
    /// `ReceiptMintFailed`, which rolls back the payout it belongs to.
    ///
    /// `payee` is the clinic that owns the provider today, which may differ
    /// from the address stored on a voucher funded before an ownership
    /// transfer. The receipt names the clinic that was paid, so the
    /// beneficiary's history follows the clinic. `amount` is the care paid
    /// for and the fee is the voucher's snapshotted fee, so `fee + net` always
    /// equals `amount`.
    fn mint_receipt(
        env: &Env,
        config: &Config,
        voucher: &Voucher,
        payee: &Address,
        amount: i128,
    ) -> Result<(), VoucherError> {
        let fee = Self::fee_for(amount, Self::effective_fee_bps(voucher, config))?;
        match ReceiptClient::new(env, &config.receipt_book).try_mint(
            &env.current_contract_address(),
            &voucher.id,
            &voucher.beneficiary_ref,
            payee,
            &voucher.service_code,
            &amount,
            &fee,
            &(amount - fee),
        ) {
            Ok(Ok(())) => Ok(()),
            _ => Err(VoucherError::ReceiptMintFailed),
        }
        let mut total: i128 = 0;
        for (_, share) in contributions.iter() {
            total = total.checked_add(share).ok_or(VoucherError::MathOverflow)?;
        }
        if total <= 0 {
            return Self::send(env, &token_client, &voucher.funder, amount);
        }
        let count = contributions.len();
        let mut paid: i128 = 0;
        for index in 0..count {
            let (addr, share) = contributions.get_unchecked(index);
            let payout = if index + 1 == count {
                amount.checked_sub(paid).ok_or(VoucherError::MathOverflow)?
            } else {
                amount
                    .checked_mul(share)
                    .and_then(|value| value.checked_div(total))
                    .ok_or(VoucherError::MathOverflow)?
            };
            if payout > 0 {
                Self::send(env, &token_client, &addr, payout)?;
                paid = paid.checked_add(payout).ok_or(VoucherError::MathOverflow)?;
            }
        }
        Ok(())
    }

    /// Returns the full escrowed amount to the funder. No fee is taken on
    /// care that never happened.
    fn pay_back(env: &Env, config: &Config, voucher: &mut Voucher) -> Result<(), VoucherError> {
        let token_client = token::Client::new(env, &config.token);
        voucher.status = VoucherStatus::Refunded;
        write_voucher(env, voucher);

        Self::ensure_escrow_covers(env, &token_client, voucher.amount)?;
        Self::refund_funders(env, config, voucher, voucher.amount)?;
        decrease_open_escrow(env, voucher.amount)?;
        Self::release_exposure(env, voucher);

        let co_funder_share = voucher.co_funder_share;
        let funder_share = voucher.amount - co_funder_share;
        VoucherRefunded {
            funder: voucher.funder.clone(),
            voucher_id: voucher.id,
            amount: funder_share,
            service_code: voucher.service_code,
        }
        .publish(env);
        if let Some(co_funder) = &voucher.co_funder {
            if co_funder_share > 0 {
                CoFunderRefunded {
                    co_funder: co_funder.clone(),
                    voucher_id: voucher.id,
                    amount: co_funder_share,
                }
                .publish(env);
            }
        }
        Ok(())
    }
}
