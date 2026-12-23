//! Dispute lifecycle: storage, events and entry points.
//!
//! Disputes are the one part of the voucher contract where a trusted admin
//! routes already-escrowed funds. Keeping the storage, events and calls in
//! their own module makes that narrow surface easy to audit and test.

use sci_common as common;
use soroban_sdk::{contractevent, contractimpl, token, Address, Env};

use crate::storage::{
    decrease_open_escrow, extend_instance, increase_open_escrow, read_config, read_voucher,
    write_voucher,
};
use crate::types::{Config, DataKey, Voucher, VoucherError, VoucherStatus};
use crate::{VoucherEscrow, VoucherEscrowArgs, VoucherEscrowClient, SECONDS_PER_DAY};

/// Ceiling on the dispute bond. 10% of the voucher: enough to deter a
/// frivolous dispute, never enough to price a funder out of a real one.
pub const MAX_DISPUTE_BOND_BPS: u32 = 1_000;

/// How long an admin has to resolve a dispute before anyone may refund it
/// to the funder. Thirty days.
pub const DISPUTE_RESOLUTION_SECS: u64 = 30 * 24 * 60 * 60;

/// Shortest and longest per-voucher dispute window a funder may choose, until
/// the admin sets others with `set_dispute_window_bounds`: one day to thirty.
///
/// The floor keeps a funder from choosing a window too short to notice a bad
/// attestation in; the ceiling keeps a clinic from waiting indefinitely to be
/// paid for care it delivered.
pub const DEFAULT_DISPUTE_WINDOW_BOUNDS: (u64, u64) = (SECONDS_PER_DAY, 30 * SECONDS_PER_DAY);

// ----- events -----

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherDisputed {
    #[topic]
    pub funder: Address,
    pub voucher_id: u64,
    pub reason_code: u32,
    /// Appended, after the original fields; see `VoucherClaimed`.
    pub service_code: u32,
    pub amount: i128,
}

/// The admin changed the bond a funder posts to dispute. `bps` is 0 when
/// disputing is free.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeBondChanged {
    #[topic]
    pub admin: Address,
    pub bps: u32,
}

/// A funder posted a bond with their dispute.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeBondPosted {
    #[topic]
    pub funder: Address,
    pub voucher_id: u64,
    pub amount: i128,
}

/// A dispute ended and its bond was paid out: `returned` to the funder and
/// `forfeited` to the clinic. The two sum to the bond posted.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeBondReleased {
    #[topic]
    pub funder: Address,
    #[topic]
    pub provider: Address,
    pub voucher_id: u64,
    pub returned: i128,
    pub forfeited: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResponded {
    #[topic]
    pub provider: Address,
    pub voucher_id: u64,
    pub response_code: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolved {
    #[topic]
    pub admin: Address,
    pub voucher_id: u64,
    /// `true` only when the funder received the whole voucher back.
    pub refunded_funder: bool,
    /// Appended: the gross amount awarded to the clinic, before the fee.
    /// Zero on a full refund, the whole voucher on a full payout, and
    /// anything between for `resolve_split`.
    pub to_provider: i128,
    /// Appended: the protocol fee deducted from `to_provider`.
    pub fee: i128,
    /// Appended: the remainder returned to the funder.
    pub to_funder: i128,
}

/// The admin changed the range a funder's per-voucher dispute window must
/// fall in.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeWindowBoundsChanged {
    #[topic]
    pub admin: Address,
    pub min: u64,
    pub max: u64,
}

// ----- storage -----

pub(crate) fn read_dispute_window_bounds(env: &Env) -> (u64, u64) {
    env.storage()
        .instance()
        .get(&DataKey::DisputeWindowBounds)
        .unwrap_or(DEFAULT_DISPUTE_WINDOW_BOUNDS)
}

pub(crate) fn write_dispute_window_bounds(env: &Env, bounds: (u64, u64)) {
    env.storage()
        .instance()
        .set(&DataKey::DisputeWindowBounds, &bounds);
}

/// Dispute bond in basis points of the voucher amount; 0 when never set.
pub(crate) fn read_dispute_bond_bps(env: &Env) -> u32 {
    env.storage()
        .instance()
        .get(&DataKey::DisputeBondBps)
        .unwrap_or(0)
}

pub(crate) fn write_dispute_bond_bps(env: &Env, bps: u32) {
    env.storage().instance().set(&DataKey::DisputeBondBps, &bps);
}

/// The bond held for a voucher's open dispute; 0 when none is.
pub(crate) fn read_dispute_bond(env: &Env, id: u64) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::DisputeBond(id))
        .unwrap_or(0)
}

pub(crate) fn write_dispute_bond(env: &Env, id: u64, amount: i128) {
    let key = DataKey::DisputeBond(id);
    env.storage().persistent().set(&key, &amount);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_dispute_bond(env: &Env, id: u64) {
    env.storage().persistent().remove(&DataKey::DisputeBond(id));
}

// ----- entry points -----

#[contractimpl]
impl VoucherEscrow {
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
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.status != VoucherStatus::Disputed {
            return Err(VoucherError::InvalidStatus);
        }

        let to_provider = if refund_funder { 0 } else { voucher.amount };
        let fee = Self::fee_for(to_provider, config.fee_bps)?;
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
        let config = read_config(&env)?;
        common::require_admin(&config.admin, &admin)?;

        let mut voucher = read_voucher(&env, voucher_id)?;
        if voucher.status != VoucherStatus::Disputed {
            return Err(VoucherError::InvalidStatus);
        }
        if to_provider < 0 || to_provider > voucher.amount {
            return Err(VoucherError::InvalidAmount);
        }

        let fee = Self::fee_for(to_provider, config.fee_bps)?;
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

    /// `(min, max)` seconds a funder's per-voucher dispute window may take.
    pub fn get_dispute_window_bounds(env: Env) -> (u64, u64) {
        read_dispute_window_bounds(&env)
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

        Self::release_service_occupancy(env, voucher);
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
            Self::mint_receipt(env, config, voucher, to_provider)?;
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
    pub(crate) fn release_bond(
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

    /// Counts an upheld dispute against the attester of record, if any.
    fn record_dispute_upheld(env: &Env, config: &Config, voucher: &Voucher) {
        if let Some(attester) = &voucher.attester {
            let _ = crate::RegistryClient::new(env, &config.registry).try_record_dispute_upheld(
                &env.current_contract_address(),
                attester,
                &voucher.id,
            );
        }
    }
}
