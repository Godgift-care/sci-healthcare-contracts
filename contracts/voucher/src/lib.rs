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

use crate::storage::{DataKey, Voucher, VoucherStatus};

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
    ) -> Result<(), u32> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(100);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage()
            .instance()
            .set(&DataKey::NextVoucherId, &1u64);
        env.storage()
            .instance()
            .set(&DataKey::VoucherBounds, &(min_amount, max_amount));

        events::Initialized {
            admin: admin.clone(),
        }
        .publish(&env);
        Ok(()) 
    }

    pub fn set_voucher_bounds(
        env: Env,
        admin: Address,
        min_amount: i128,
        max_amount: i128,
    ) -> Result<(), u32> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(101)?;
        if admin != stored_admin {
            return Err(102);
        }
        if min_amount < 0 || (max_amount > 0 && min_amount > max_amount) {
            return Err(103);
        }
        env.storage()
            .instance()
            .set(&DataKey::VoucherBounds, &(min_amount, max_amount));
        events::VoucherBoundsChanged {
            admin: admin.clone(),
            min_amount,
            max_amount,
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
        provider: Address,
        beneficiary_ref: BytesN<32>,
        service_code: u32,
        amount: i128,
        expires_at: u64,
        programme_tag: Bytes,
    ) -> Result<u64, u32> {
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

    /// Gives back an overpayment without giving up the voucher.
    ///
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
        Self::claim_voucher(&env, provider, voucher_id, Some(secret))
    }

    /// Releases a claim, returning the voucher to `Funded`.
    ///
    /// A clinic that claimed a voucher it turns out it cannot serve yet can
    /// hand it back without forcing the funder to dispute or wait out the
    /// claim grace period. Only the named provider, and only while the
    /// voucher is `Claimed`: once attested, care is recorded as delivered
    /// and the dispute window governs. A presence commitment, if any, still
    /// applies to the next claim.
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
        provider.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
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
        Self::attest_inner(env, attester, voucher_id, types::OUTCOME_UNSPECIFIED)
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
        if !types::is_valid_outcome_code(outcome_code) {
            return Err(VoucherError::InvalidOutcomeCode);
        }
        Self::attest_inner(env, attester, voucher_id, outcome_code)
    }

    fn attest_inner(
        env: Env,
        attester: Address,
        voucher_id: u64,
        outcome_code: u32,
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
        provider.require_auth();

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.provider != provider {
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

        if amount < min_amount || (max_amount > 0 && amount > max_amount) {
            return Err(105);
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

    /// Sets the bond a funder posts to dispute, in basis points of the voucher
    /// amount. `0`, the default, makes disputing free; the most allowed is
    /// `MAX_DISPUTE_BOND_BPS` (`InvalidDisputeBond`).
    ///
    /// Applies to disputes raised afterwards. A bond already posted keeps the
    /// amount it was posted with.
    pub fn set_dispute_bond_bps(env: Env, admin: Address, bps: u32) -> Result<(), VoucherError> {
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

        let created_at = env.ledger().timestamp();

    /// Migrates the contract storage layout after an upgrade. Admin only.
    ///
    /// Rewrites every legacy positional voucher entry as the current layout,
    /// preserving every field and `updated_ledger`, then bumps the storage
    /// version. Idempotent: current and unexpected entries are left alone.
    pub fn migrate(env: Env, admin: Address) -> Result<(), VoucherError> {
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;
        migrate_legacy_vouchers(&env);
        let current_version = Self::get_storage_version(env.clone());
        let new_version = current_version.saturating_add(1);
        env.storage()
            .instance()
            .set(&DataKey::StorageVersion, &new_version);
        extend_instance(&env);
        Ok(())
    }

    /// Crate version this contract was built from, e.g. `"0.2.0"`.
    ///
    /// Lets integrators and the indexer tell deployments apart without
    /// comparing wasm hashes.
    pub fn version(env: Env) -> String {
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    }

    // ----- internal -----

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

        // A clinic funding its own voucher could claim and settle care it
        // never gave.
        if funder == provider {
            return Err(VoucherError::SelfFunded);
        }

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
        if amount > config.max_amount {
            return Err(VoucherError::AmountExceedsMax);
        }
        let registry = RegistryClient::new(env, &config.registry);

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
            programme_tag: programme_tag.clone(),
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
        if voucher.provider != provider {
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
        if !RegistryClient::new(env, &config.registry).is_active_provider(&provider) {
            return Err(VoucherError::ProviderNotActive);
        }

        let now = env.ledger().timestamp();
        if now >= voucher.expires_at {
            return Err(VoucherError::VoucherExpired);
        }

        voucher.status = VoucherStatus::Claimed;
        voucher.claimed_at = now;
        write_voucher(env, &mut voucher);

        VoucherClaimed {
            provider,
            voucher_id,
            claimed_at: now,
            service_code: voucher.service_code,
            amount: voucher.amount,
        }
        .publish(env);
        Ok(())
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
                } else if !RegistryClient::new(env, &config.registry)
                    .is_active_provider(&voucher.provider)
                {
                    Ok(now)
                } else {
                    Ok(voucher.expires_at)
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
        let fee = Self::fee_for(voucher.amount, config.fee_bps)?;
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
        Self::send(env, &token_client, &voucher.provider, net)?;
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

        Self::mint_receipt(env, config, voucher, voucher.amount, fee)?;

        VoucherSettled {
            provider: voucher.provider.clone(),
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
            Self::send(env, &token_client, &voucher.provider, net)?;
        }
        if fee > 0 {
            Self::send(env, &token_client, &config.fee_account, fee)?;
        }
        if to_funder > 0 {
            Self::send(env, &token_client, &voucher.funder, to_funder)?;
        }
        // The whole voucher has left escrow, whichever way it was split.
        decrease_open_escrow(env, voucher.amount)?;
        Self::release_exposure(env, voucher);

        // No care was paid for when the split sends everything back, so no
        // receipt is minted and the beneficiary's episode count stays put.
        if to_provider > 0 {
            Self::mint_receipt(env, config, voucher, to_provider, fee)?;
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
        Self::ensure_escrow_covers(env, &token_client, bond)?;
        if returned > 0 {
            Self::send(env, &token_client, &voucher.funder, returned)?;
        }
        if forfeited > 0 {
            Self::send(env, &token_client, &voucher.provider, forfeited)?;
        }
        decrease_open_escrow(env, bond)?;

        DisputeBondReleased {
            funder: voucher.funder.clone(),
            provider: voucher.provider.clone(),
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

    /// Mints the care receipt for `amount` gross, or fails with
    /// `ReceiptMintFailed`, which rolls back the payout it belongs to.
    fn mint_receipt(
        env: &Env,
        config: &Config,
        voucher: &Voucher,
        gross: i128,
        fee: i128,
    ) -> Result<(), VoucherError> {
        let net = gross.checked_sub(fee).ok_or(VoucherError::MathOverflow)?;
        match ReceiptClient::new(env, &config.receipt_book).try_mint(
            &env.current_contract_address(),
            &voucher.id,
            &voucher.beneficiary_ref,
            &voucher.provider,
            &voucher.service_code,
            &gross,
            &fee,
            &(amount - fee),
            &None,
        ) {
            Ok(Ok(())) => Ok(()),
            _ => Err(VoucherError::ReceiptMintFailed),
        }
    }

    /// Returns the full escrowed amount to the funder. No fee is taken on
    /// care that never happened.
    fn pay_back(env: &Env, config: &Config, voucher: &mut Voucher) -> Result<(), VoucherError> {
        let token_client = token::Client::new(env, &config.token);
        voucher.status = VoucherStatus::Refunded;
        write_voucher(env, voucher);

        Self::ensure_escrow_covers(env, &token_client, voucher.amount)?;
        let co_funder_share = voucher.co_funder_share;
        let funder_share = voucher.amount - co_funder_share;
        Self::send(env, &token_client, &voucher.funder, funder_share)?;
        if let Some(co_funder) = &voucher.co_funder {
            if co_funder_share > 0 {
                Self::send(env, &token_client, co_funder, co_funder_share)?;
            }
        }
        decrease_open_escrow(env, voucher.amount)?;
        Self::release_exposure(env, voucher);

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
