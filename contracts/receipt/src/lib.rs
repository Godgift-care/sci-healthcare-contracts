#![no_std]
// A panic aborts the whole invocation with an opaque host error. Contract
// code must return a typed error instead, so both are denied outside tests.
// Tests keep them for brevity: they are fail-fast assertions, not contract
// behaviour.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! # SCI Healthcare — Care Receipts
//!
//! A non-transferable record that a specific care episode was funded and
//! settled. Minted only by the voucher contract, only on settlement.
//!
//! Receipts give a patient a portable, verifiable history of care that was
//! *paid for* — useful for proving standing with a clinic or a future
//! financing partner — without putting any clinical information on chain.
//! A receipt records the service category, the provider, the amount and the
//! date. It never records a diagnosis, a result, or a name.
//!
//! There is deliberately no transfer function. These are bound to the
//! beneficiary reference they were minted against.

extern crate alloc;

mod storage;

use sci_common as common;
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, Address, Bytes, BytesN,
    Env, String, Vec,
};

/// Typed contract events. Field names are part of the public interface:
/// the indexer decodes these by name.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Initialized {
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MinterProposed {
    #[topic]
    pub admin: Address,
    pub pending_minter: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MinterChanged {
    pub minter: Address,
}

pub use sci_common::AdminChanged;
pub use sci_common::AdminProposed;
pub use sci_common_upgrade::Upgraded;

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReceiptMinted {
    #[topic]
    pub beneficiary_ref: BytesN<32>,
    #[topic]
    pub provider: Address,
    pub voucher_id: u64,
    pub service_code: u32,
    pub amount: i128,
    pub settled_at: u64,
}

/// Summary event emitted once when `issue_receipts_batch` mints receipts for
/// a group treatment session. Each minted receipt still emits `ReceiptMinted`
/// so existing indexers continue working without changes.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BatchReceiptsIssued {
    #[topic]
    pub provider: Address,
    pub service_code: u32,
    pub count: u32,
    pub total_amount: i128,
}

/// A receipt issued in error was superseded by a correction. `voucher_id` is
/// the original, now flagged `superseded_by`; `new_voucher_id` is the
/// correction, which carries the right amounts and a `reason`.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReceiptCorrected {
    #[topic]
    pub voucher_id: u64,
    #[topic]
    pub new_voucher_id: u64,
    pub admin: Address,
    pub reason: String,
}

/// Most receipts one `receipts_of_provider` call may return.
///
/// Caps the response so a clinic with a long history cannot make a single
/// read exceed the host's resource limits; callers page with `start`.
pub const MAX_RECEIPTS_PAGE: u32 = 50;
/// Maximum receipt ids one `bump` call may extend.
pub const MAX_RECEIPTS_PER_BUMP: u32 = 50;

/// Most receipts one `get_receipts` call may read.
///
/// A batch read is capped so a caller cannot ask for an unbounded amount of
/// ledger work in one transaction. Ids past the cap are ignored, exactly like
/// ids that do not name a receipt.
pub const MAX_RECEIPTS_PER_CALL: u32 = 50;

/// Maximum receipts one `issue_receipts_batch` call may mint in a single
/// transaction.
///
/// Each minted receipt writes a `Receipt` entry, a `ProviderReceipt` index
/// entry, and up to one `Count` entry. Capping at 20 keeps worst-case ledger
/// footprint writes (~62 entries including shared counters) safely within
/// Soroban's per-transaction resource limits while covering group sessions.
pub const MAX_RECEIPTS_PER_BATCH: u32 = 20;

/// Human-readable name wallets and explorers show for a receipt.
const RECEIPT_NAME: &str = "SCI Care Receipt";
/// Token-style symbol explorers use when listing the receipt.
const RECEIPT_SYMBOL: &str = "SCIREC";
/// Base of the per-receipt URI. Only the voucher id is appended, so the URI
/// carries no patient or beneficiary data.
const RECEIPT_URI_BASE: &str = "https://receipts.sci.health/v1/receipt/";

/// Feature bit: wallet-facing metadata (`name`, `symbol`, `receipt_uri`).
pub const FEATURE_WALLET_METADATA: u64 = 1 << 1;
/// Feature bit: per-provider receipt index and track record.
pub const FEATURE_PROVIDER_TRACK_RECORD: u64 = 1 << 2;
/// Feature bit: batch receipt reads (`get_receipts`).
pub const FEATURE_BATCH_READ: u64 = 1 << 3;
/// Feature bit: batch TTL bump (`bump`).
pub const FEATURE_BATCH_BUMP: u64 = 1 << 4;
/// Feature bit: protocol-wide receipt totals (`totals`).
pub const FEATURE_PROTOCOL_TOTALS: u64 = 1 << 5;
/// Features enabled in this build, stored in instance storage as a bitfield.
pub const FEATURES: u64 = common::FEATURE_UPGRADE
    | FEATURE_WALLET_METADATA
    | FEATURE_PROVIDER_TRACK_RECORD
    | FEATURE_BATCH_READ
    | FEATURE_BATCH_BUMP
    | FEATURE_PROTOCOL_TOTALS;

/// A settled care episode.
///
/// `beneficiary_ref` is an opaque 32-byte reference supplied by the client.
/// It is a salted hash of an off-chain patient identifier: the protocol can
/// verify two receipts belong to the same person, and can verify nothing
/// else about them.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    pub voucher_id: u64,
    pub beneficiary_ref: BytesN<32>,
    pub provider: Address,
    pub service_code: u32,
    /// The gross amount the voucher was worth when it settled.
    pub amount: i128,
    /// The protocol fee taken from `amount` at settlement, in the same base
    /// units. Zero on receipts minted before the fee was recorded, which were
    /// written before the protocol recorded the split at all.
    pub fee: i128,
    /// `amount - fee`: what the clinic actually received. A clinic's accounts
    /// read this rather than having to pair a receipt with a settlement
    /// event. On a receipt minted before the fee was recorded it is `amount`,
    /// the only amount that receipt knows. Always `net + fee == amount`.
    pub net: i128,
    /// Optional reference to an off-chain electronic health record identifier.
    ///
    /// Carries no patient health information: it is an opaque pointer supplied
    /// by the funder so a receipt can be linked to an external record. `None`
    /// when no external reference was supplied at funding time.
    pub external_ref: Option<String>,
    pub settled_at: u64,
    /// Ledger time the voucher was funded, copied from the voucher at
    /// settlement. `settled_at - created_at` is the real elapsed time from
    /// funding to settlement, which is what a clinic's average settlement time
    /// is built from.
    ///
    /// Zero means the voucher's creation time was not recorded: the receipt
    /// was minted by a deployment that predates this field, or by a voucher
    /// contract that predates `mint_with_created_at`. Such a receipt is left
    /// out of the average rather than counted as settling instantly.
    pub created_at: u64,
    /// Set once this receipt has been corrected: the voucher id of the
    /// receipt that supersedes it. `None` on every receipt not corrected.
    /// A superseded receipt is kept, never deleted, so the audit trail is
    /// complete; callers that want the current figures follow this link.
    pub superseded_by: Option<u64>,
    /// Set only on a correction receipt: the voucher id of the receipt it
    /// supersedes. `None` on an ordinary receipt.
    pub corrects: Option<u64>,
    /// Set only on a correction receipt: why the original was wrong.
    pub correction_reason: Option<String>,
}

/// A provider's settlement-duration accumulator.
///
/// Stored as a sum and a count rather than a running average, so integer
/// division happens once, on read, and no rounding error accumulates.
#[contracttype]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettlementDuration {
    /// Sum of `settled_at - created_at` over receipts whose creation time is
    /// known, in seconds.
    pub total_secs: i128,
    /// How many receipts that sum covers.
    pub counted: u32,
}

/// What `provider_settlement_stats` reports for one clinic.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderStats {
    /// Receipts minted for this provider.
    pub total_receipts: u32,
    /// Sum of their gross amounts, in the settlement token's smallest unit.
    pub total_settled_amount: i128,
    /// Mean elapsed time from voucher funding to settlement, in seconds.
    ///
    /// Only receipts whose creation time is known are counted. `0` when there
    /// are none: read `timed_receipts` to tell "no measured receipts" from
    /// "measured, and they settled instantly".
    pub average_settlement_secs: u64,
    /// How many receipts the average is built from. Always at most
    /// `total_receipts`: receipts written before creation times were recorded
    /// are excluded, never counted as zero seconds.
    pub timed_receipts: u32,
    /// Receipts whose creation time is unknown and which are therefore left
    /// out of the average. `total_receipts - timed_receipts`.
    pub untimed_receipts: u32,
}

/// One patient receipt inside an `issue_receipts_batch` group-treatment call.
///
/// `provider` and `service_code` are shared across the session at the batch
/// level; each item supplies the voucher id, opaque beneficiary reference, and
/// settlement split.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct BatchReceiptItem {
    pub voucher_id: u64,
    pub beneficiary_ref: BytesN<32>,
    pub amount: i128,
    pub fee: i128,
    pub net: i128,
}

/// A self-contained proof that a receipt is in this book's hash chain.
///
/// `receipt_hash` is the SHA-256 of the canonical encoding documented on
/// `get_receipt_proof`; `previous_hash` is the hash of the receipt minted
/// before it (32 zero bytes for the first proof), and `chain_index` is its
/// position in the chain. A light client that trusts a chain head — read
/// from `get_receipt_chain_head` or anchored elsewhere — can verify a proof
/// offline and detect any tampering with the receipt fields. A proof on its
/// own, with no trusted head to compare against, only proves internal
/// consistency: anyone can fabricate a self-consistent chain.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ReceiptProof {
    pub receipt: Receipt,
    pub chain_index: u64,
    pub previous_hash: BytesN<32>,
    pub receipt_hash: BytesN<32>,
}

/// How a proof is laid out in storage: `(chain_index, previous_hash,
/// receipt_hash)`. The receipt itself is already stored under its own key.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceiptProof(pub u64, pub BytesN<32>, pub BytesN<32>);

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    /// The voucher contract, the only address permitted to mint.
    Minter,
    Receipt(u64),
    /// Running count of settled episodes per beneficiary reference.
    Count(BytesN<32>),
    /// Address nominated by `propose_admin`, awaiting `accept_admin`.
    PendingAdmin,
    /// Address nominated by `propose_minter`, awaiting `accept_minter`.
    PendingMinter,
    /// Number of receipts minted for a provider: the provider index length.
    ProviderCount(Address),
    /// A provider's receipt ids in mint order: `(provider, index) -> voucher_id`.
    ProviderReceipt(Address, u32),
    /// Running total of the amounts of a provider's receipts: the money side
    /// of the clinic's on-chain track record, read by `provider_stats`.
    ProviderTotal(Address),
    /// Running count of all receipts minted.
    TotalCount,
    /// Running total of the amounts of all receipts minted.
    TotalAmount,
    /// Hash-chain proof for one receipt, keyed by voucher id.
    ReceiptProof(u64),
    /// Hash of the most recently minted receipt proof; absent before the
    /// first proof, which reads as 32 zero bytes.
    ChainHead,
    /// Number of proofs in the hash chain; also the next `chain_index`.
    ChainLength,
    /// A provider's settlement-duration sum and count, for
    /// `provider_settlement_stats`.
    ProviderDuration(Address),
    /// Contract storage layout version for upgrades.
    StorageVersion,
}

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ReceiptError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    NotAuthorized = 3,
    ReceiptNotFound = 4,
    ReceiptExists = 5,
    InvalidAmount = 6,
    NoPendingAdmin = 7,
    NoPendingMinter = 8,
    /// A global or provider receipt count or total would have overflowed.
    /// Wrapping one would understate settled care, so the mint is refused.
    MathOverflow = 9,
    /// `fee + net` did not equal `amount`. A receipt whose split does not add
    /// up would tell a clinic's accounts something the voucher never paid, so
    /// the mint is refused instead of storing it.
    AmountSplitMismatch = 10,
    /// A `bump` batch named more ids than `MAX_RECEIPTS_PER_BUMP`.
    /// One call is capped so it cannot exceed the host's resource limits;
    /// split the ids and retry.
    BatchTooLarge = 11,
    /// A state-mutating entry point was re-entered before the outer call
    /// finished.
    Reentrant = 12,
    /// `issue_receipts_batch` was called with an empty item list.
    EmptyBatch = 13,
    /// This receipt has already been superseded by a correction; it cannot
    /// be corrected a second time. Correct the receipt that superseded it.
    AlreadyCorrected = 14,
    /// A correction must name a different voucher id than the receipt it
    /// corrects; re-using the original id would overwrite the audit trail.
    InvalidCorrection = 15,
    /// The receipt exists but was minted before hash-chain proofs, so it
    /// has no proof and none is fabricated for it.
    ProofNotFound = 16,
}

/// Maps the shared helpers' failures onto this contract's error numbers, so
/// callers keep seeing the same codes they did before the helpers were shared.
impl From<common::CommonError> for ReceiptError {
    fn from(error: common::CommonError) -> Self {
        match error {
            common::CommonError::NotAuthorized => ReceiptError::NotAuthorized,
            common::CommonError::NoPendingAdmin => ReceiptError::NoPendingAdmin,
            common::CommonError::Reentrant => ReceiptError::Reentrant,
        }
    }
}

#[cfg(test)]
mod error_conversion_tests {
    use super::*;

    #[test]
    fn reentrant_maps() {
        let err: ReceiptError = common::CommonError::Reentrant.into();
        assert_eq!(err, ReceiptError::Reentrant);
    }
}

#[contract]
pub struct ReceiptBook;

#[allow(clippy::too_many_arguments)]
#[contractimpl]
impl ReceiptBook {
    /// Sets the admin and the minter. Callable exactly once.
    ///
    /// `minter` is the voucher contract address. Contract instances are
    /// deployed before either is initialised, so the voucher address is known
    /// here; changing it later goes through `propose_minter` and
    /// `accept_minter`.
    pub fn initialize(env: Env, admin: Address, minter: Address) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(ReceiptError::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Minter, &minter);
        common::extend_instance(&env);
        common::write_contract_info(&env, FEATURES);
        Initialized { admin }.publish(&env);
        Ok(())
    }

    /// Nominates a new minter. Takes effect only once they accept.
    ///
    /// Two steps so a typo in the new address cannot let the wrong contract
    /// mint receipts, or stop receipts entirely. Proposing again replaces the
    /// earlier nominee. `minter` is normally a redeployed voucher contract.
    pub fn propose_minter(
        env: Env,
        admin: Address,
        new_minter: Address,
    ) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        Self::require_admin(&env, &admin)?;
        common::propose_admin(&env, &DataKey::PendingMinter, &new_minter);
        MinterProposed {
            admin,
            pending_minter: new_minter,
        }
        .publish(&env);
        Ok(())
    }

    /// The nominated address accepts and becomes the minter.
    pub fn accept_minter(env: Env, new_minter: Address) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        let new_minter =
            match common::take_pending_admin(&env, &DataKey::PendingMinter, &new_minter) {
                Ok(minter) => minter,
                // The shared helper names the missing nomination after the admin
                // slot; for this role callers expect the minter-specific code.
                Err(common::CommonError::NoPendingAdmin) => {
                    return Err(ReceiptError::NoPendingMinter)
                }
                Err(error) => return Err(error.into()),
            };
        env.storage().instance().set(&DataKey::Minter, &new_minter);
        MinterChanged { minter: new_minter }.publish(&env);
        Ok(())
    }

    /// Records a settled care episode. Callable only by the minter.
    ///
    /// `amount` is the gross value of the voucher, `fee` the protocol fee
    /// taken from it and `net` what the provider received. They must add up:
    /// `net + fee == amount`. The voucher contract passes the same three
    /// numbers it paid out, so a receipt can be reconciled without the
    /// settlement event.
    #[allow(clippy::too_many_arguments)]
    pub fn mint(
        env: Env,
        minter: Address,
        voucher_id: u64,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        fee: i128,
        net: i128,
        external_ref: Option<String>,
    ) -> Result<(), ReceiptError> {
        Self::mint_inner(
            env,
            minter,
            voucher_id,
            beneficiary_ref,
            provider,
            service_code,
            amount,
            fee,
            net,
            external_ref,
            0,
        )
    }

    /// Records a settled care episode with the time the voucher was funded.
    ///
    /// Identical to `mint`, and the function the voucher contract calls, so a
    /// receipt can say how long the money waited: `settled_at - created_at`.
    /// The duration is added to the provider's accumulator with checked
    /// arithmetic, which is what `provider_settlement_stats` reports as an
    /// average.
    ///
    /// `created_at` of zero means unknown and is accepted: the receipt is
    /// stored, and it is left out of the average instead of being counted as
    /// a zero-second settlement. A `created_at` after `settled_at` is treated
    /// the same way, so a clock that jumped backwards cannot corrupt a
    /// clinic's statistics. `mint` remains for callers that have no creation
    /// time to give.
    #[allow(clippy::too_many_arguments)]
    pub fn mint_with_created_at(
        env: Env,
        minter: Address,
        voucher_id: u64,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        fee: i128,
        net: i128,
        created_at: u64,
    ) -> Result<(), ReceiptError> {
        Self::mint_inner(
            env,
            minter,
            voucher_id,
            beneficiary_ref,
            provider,
            service_code,
            amount,
            fee,
            net,
            None,
            created_at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn mint_inner(
        env: Env,
        minter: Address,
        voucher_id: u64,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        fee: i128,
        net: i128,
        external_ref: Option<String>,
        created_at: u64,
    ) -> Result<(), ReceiptError> {
        let stored: Address = env
            .storage()
            .instance()
            .get(&DataKey::Minter)
            .ok_or(ReceiptError::NotInitialized)?;
        if stored != minter {
            return Err(ReceiptError::NotAuthorized);
        }
        minter.require_auth();

        let (mut total_count, mut total_amount, mut provider_count, mut provider_total) =
            Self::read_counters(&env, &provider);
        let settled_at = env.ledger().timestamp();
        Self::mint_one_with_counters(
            &env,
            voucher_id,
            beneficiary_ref,
            &provider,
            service_code,
            amount,
            fee,
            net,
            external_ref,
            settled_at,
            created_at,
            &mut total_count,
            &mut total_amount,
            &mut provider_count,
            &mut provider_total,
        )?;
        Self::write_counters(
            &env,
            &provider,
            total_count,
            total_amount,
            provider_count,
            provider_total,
        );
        Ok(())
    }

    /// Issues multiple receipts in one atomic transaction for a group
    /// treatment session sharing one `provider` and `service_code`.
    ///
    /// Callable only by the configured minter (authenticated once per batch).
    /// Reuses the exact per-item validation, receipt storage, index updates,
    /// and `ReceiptMinted` event emission as `mint`, while reading and writing
    /// shared global and per-provider counters once per batch. All-or-nothing:
    /// if any item is invalid or collides (including duplicate `voucher_id`s
    /// within the batch), the entire transaction reverts.
    ///
    /// Returns the issued receipt (`voucher_id`) list in input order.
    pub fn issue_receipts_batch(
        env: Env,
        minter: Address,
        provider: Address,
        service_code: u32,
        items: Vec<BatchReceiptItem>,
    ) -> Result<Vec<u64>, ReceiptError> {
        Self::require_minter(&env, &minter)?;

        if items.is_empty() {
            return Err(ReceiptError::EmptyBatch);
        }
        if items.len() > MAX_RECEIPTS_PER_BATCH {
            return Err(ReceiptError::BatchTooLarge);
        }

        let (mut total_count, mut total_amount, mut provider_count, mut provider_total) =
            Self::read_counters(&env, &provider);
        let settled_at = env.ledger().timestamp();
        let mut issued_ids = Vec::new(&env);
        let mut batch_amount: i128 = 0;

        for item in items.iter() {
            Self::mint_one_with_counters(
                &env,
                item.voucher_id,
                item.beneficiary_ref,
                &provider,
                service_code,
                item.amount,
                item.fee,
                item.net,
                None,
                settled_at,
                0,
                &mut total_count,
                &mut total_amount,
                &mut provider_count,
                &mut provider_total,
            )?;
            batch_amount = batch_amount
                .checked_add(item.amount)
                .ok_or(ReceiptError::MathOverflow)?;
            issued_ids.push_back(item.voucher_id);
        }

        Self::write_counters(
            &env,
            &provider,
            total_count,
            total_amount,
            provider_count,
            provider_total,
        );

        BatchReceiptsIssued {
            provider,
            service_code,
            count: issued_ids.len(),
            total_amount: batch_amount,
        }
        .publish(&env);
        Ok(issued_ids)
    }

    /// Corrects a receipt issued in error. Admin only.
    ///
    /// Receipts are immutable once minted, so a genuine mistake — the wrong
    /// amount, the wrong service code — cannot be edited in place. This
    /// instead mints a new receipt, `new_voucher_id`, carrying the right
    /// `amount`/`fee`/`net` and a `reason`, flags the original `voucher_id`
    /// as `superseded_by` the new one, and leaves both in storage: the full
    /// history stays readable rather than being overwritten or deleted.
    ///
    /// The correction keeps the original's beneficiary, provider and service
    /// code — only the money and the reason change; a correction that also
    /// needs to move beneficiary or provider is a sign the original mint was
    /// wrong in a way this is not meant to paper over.
    ///
    /// The protocol-wide and provider totals are adjusted by the difference
    /// between the original and corrected amounts, so `totals` and
    /// `provider_stats` reflect the corrected figures rather than double
    /// counting the episode. The settled-episode counts are unchanged: this
    /// is the same episode, not a new one.
    ///
    /// Fails with `AlreadyCorrected` if `voucher_id` was corrected before, or
    /// `InvalidCorrection` if `new_voucher_id` repeats the original id.
    #[allow(clippy::too_many_arguments)]
    pub fn correct_receipt(
        env: Env,
        admin: Address,
        voucher_id: u64,
        new_voucher_id: u64,
        amount: i128,
        fee: i128,
        net: i128,
        reason: String,
    ) -> Result<(), ReceiptError> {
        Self::require_admin(&env, &admin)?;

        if voucher_id == new_voucher_id {
            return Err(ReceiptError::InvalidCorrection);
        }
        if amount <= 0 || fee < 0 || net < 0 {
            return Err(ReceiptError::InvalidAmount);
        }
        if fee.checked_add(net) != Some(amount) {
            return Err(ReceiptError::AmountSplitMismatch);
        }

        let mut original = storage::read_receipt(&env, voucher_id)?;
        if original.superseded_by.is_some() {
            return Err(ReceiptError::AlreadyCorrected);
        }

        let new_key = DataKey::Receipt(new_voucher_id);
        if env.storage().persistent().has(&new_key) {
            return Err(ReceiptError::ReceiptExists);
        }

        let chain_index: u64 = env
            .storage()
            .instance()
            .get(&DataKey::ChainLength)
            .unwrap_or(0);
        let next_chain_length = chain_index
            .checked_add(1)
            .ok_or(ReceiptError::MathOverflow)?;
        let previous_hash: BytesN<32> = env
            .storage()
            .instance()
            .get(&DataKey::ChainHead)
            .unwrap_or_else(|| BytesN::from_array(&env, &[0u8; 32]));

        // The correction keeps the original's beneficiary, provider, service
        // code and timings; only the amounts and the reason are new.
        let settled_at = env.ledger().timestamp();
        let correction = Receipt {
            voucher_id: new_voucher_id,
            beneficiary_ref: original.beneficiary_ref.clone(),
            provider: original.provider.clone(),
            service_code: original.service_code,
            amount,
            fee,
            net,
            external_ref: original.external_ref.clone(),
            settled_at,
            created_at: original.created_at,
            superseded_by: None,
            corrects: Some(voucher_id),
            correction_reason: Some(reason.clone()),
        };
        let receipt_hash = Self::receipt_hash(&env, &correction, chain_index, &previous_hash);
        storage::write_receipt(&env, &correction);

        let proof_key = DataKey::ReceiptProof(new_voucher_id);
        env.storage().persistent().set(
            &proof_key,
            &StoredReceiptProof(chain_index, previous_hash, receipt_hash.clone()),
        );
        common::extend_persistent(&env, &proof_key);

        // The original is flagged, never deleted, so the audit trail is whole.
        let original_amount = original.amount;
        let provider = original.provider.clone();
        original.superseded_by = Some(new_voucher_id);
        storage::write_receipt(&env, &original);

        // A correction supersedes rather than adds, so the totals replace the
        // original's amount instead of counting a further receipt.
        let provider_total_key = DataKey::ProviderTotal(provider);
        let provider_total: i128 = env
            .storage()
            .persistent()
            .get(&provider_total_key)
            .unwrap_or(0);
        let adjusted_provider_total = provider_total
            .checked_sub(original_amount)
            .and_then(|value| value.checked_add(amount))
            .ok_or(ReceiptError::MathOverflow)?;
        env.storage()
            .persistent()
            .set(&provider_total_key, &adjusted_provider_total);
        common::extend_persistent(&env, &provider_total_key);

        let total_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAmount)
            .unwrap_or(0);
        let adjusted_total_amount = total_amount
            .checked_sub(original_amount)
            .and_then(|value| value.checked_add(amount))
            .ok_or(ReceiptError::MathOverflow)?;
        env.storage()
            .instance()
            .set(&DataKey::TotalAmount, &adjusted_total_amount);
        env.storage()
            .instance()
            .set(&DataKey::ChainHead, &receipt_hash);
        env.storage()
            .instance()
            .set(&DataKey::ChainLength, &next_chain_length);
        common::extend_instance(&env);

        ReceiptCorrected {
            voucher_id,
            new_voucher_id,
            admin,
            reason,
        }
        .publish(&env);
        Ok(())
    }

    /// Nominates a new admin. Takes effect only once they accept.
    pub fn propose_admin(env: Env, admin: Address, new_admin: Address) -> Result<(), ReceiptError> {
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
    pub fn accept_admin(env: Env, new_admin: Address) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        let new_admin = common::take_pending_admin(&env, &DataKey::PendingAdmin, &new_admin)?;
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        AdminChanged { new_admin }.publish(&env);
        Ok(())
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        common::read_pending_admin(&env, &DataKey::PendingAdmin)
    }

    pub fn get_pending_minter(env: Env) -> Option<Address> {
        common::read_pending_admin(&env, &DataKey::PendingMinter)
    }

    pub fn get_receipt(env: Env, voucher_id: u64) -> Result<Receipt, ReceiptError> {
        let receipt = storage::read_receipt(&env, voucher_id)?;
        common::extend_persistent(&env, &DataKey::Receipt(voucher_id));
        Ok(receipt)
    }

    /// Reads several receipts in one call, in the order the ids were given.
    ///
    /// A care summary reads a patient's history in one simulation instead of
    /// one per receipt. Unknown ids are skipped rather than failing the whole
    /// call, so a page built from an index that has since changed still
    /// returns everything it can. At most `MAX_RECEIPTS_PER_CALL` ids are
    /// read; the rest are ignored, exactly like unknown ids. No signature is
    /// required, and every receipt read is TTL-extended like `get_receipt`.
    pub fn get_receipts(env: Env, ids: Vec<u64>) -> Vec<Receipt> {
        let mut receipts = Vec::new(&env);
        for index in 0..ids.len().min(MAX_RECEIPTS_PER_CALL) {
            let voucher_id = ids.get_unchecked(index);
            if let Ok(receipt) = Self::get_receipt(env.clone(), voucher_id) {
                receipts.push_back(receipt);
            }
        }
        receipts
    }

    /// Extends the storage lifetime of a batch of receipts without touching
    /// their fields.
    ///
    /// Permissionless maintenance: anyone may pay the ledger cost to keep a
    /// clinic's receipts alive, so a long-lived track record is never archived
    /// for want of a signer. Unknown ids are skipped, exactly like
    /// `get_receipts`. A batch larger than `MAX_RECEIPTS_PER_BUMP` is refused
    /// with `BatchTooLarge` so one call cannot exceed the host's resource
    /// limits; split the ids and call again.
    pub fn bump(env: Env, voucher_ids: Vec<u64>) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        if voucher_ids.len() > MAX_RECEIPTS_PER_BUMP {
            return Err(ReceiptError::BatchTooLarge);
        }
        for voucher_id in voucher_ids.iter() {
            let key = DataKey::Receipt(voucher_id);
            if env.storage().persistent().has(&key) {
                common::extend_persistent(&env, &key);
                let proof_key = DataKey::ReceiptProof(voucher_id);
                if env.storage().persistent().has(&proof_key) {
                    common::extend_persistent(&env, &proof_key);
                }
            }
        }
        Ok(())
    }

    /// The downloadable hash-chain proof for one receipt.
    ///
    /// The proof is self-contained: the receipt, its position in the chain,
    /// the previous receipt's hash and its own hash. `receipt_hash` is
    /// SHA-256 over this exact byte layout, so a light client can recompute
    /// it with no network access:
    ///
    /// ```text
    /// "SCI-RECEIPT-PROOF-V1"          domain separator, ASCII
    /// chain_index                     u64 big-endian
    /// voucher_id                      u64 big-endian
    /// beneficiary_ref                 32 bytes
    /// provider length                 u32 big-endian
    /// provider                        StrKey bytes (UTF-8)
    /// service_code                    u32 big-endian
    /// amount, fee, net                i128 big-endian each
    /// settled_at                      u64 big-endian
    /// previous_hash                   32 bytes
    /// ```
    ///
    /// A receipt minted before proofs existed has no chain position and
    /// returns `ProofNotFound` rather than a fabricated proof.
    pub fn get_receipt_proof(env: Env, voucher_id: u64) -> Result<ReceiptProof, ReceiptError> {
        let receipt = storage::read_receipt(&env, voucher_id)?;
        common::extend_persistent(&env, &DataKey::Receipt(voucher_id));
        let proof_key = DataKey::ReceiptProof(voucher_id);
        let stored: StoredReceiptProof = env
            .storage()
            .persistent()
            .get(&proof_key)
            .ok_or(ReceiptError::ProofNotFound)?;
        common::extend_persistent(&env, &proof_key);
        Ok(ReceiptProof {
            receipt,
            chain_index: stored.0,
            previous_hash: stored.1,
            receipt_hash: stored.2,
        })
    }

    /// Hash of the most recent receipt proof, or 32 zero bytes before the
    /// first proof. This is the anchor an offline verifier compares a
    /// proof's chain against.
    pub fn get_receipt_chain_head(env: Env) -> BytesN<32> {
        common::extend_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::ChainHead)
            .unwrap_or_else(|| BytesN::from_array(&env, &[0u8; 32]))
    }

    /// Whether a proof is internally consistent: its split adds up and its
    /// hash recomputes from its fields and previous hash.
    ///
    /// This is the same check a light client runs offline. It does not by
    /// itself prove the receipt was minted here — that needs the proof's
    /// chain to reach a trusted `get_receipt_chain_head`.
    pub fn verify_receipt_proof(env: Env, proof: ReceiptProof) -> bool {
        let receipt = &proof.receipt;
        if receipt.amount <= 0 || receipt.fee < 0 || receipt.net < 0 {
            return false;
        }
        if receipt.fee.checked_add(receipt.net) != Some(receipt.amount) {
            return false;
        }
        Self::receipt_hash(&env, receipt, proof.chain_index, &proof.previous_hash)
            == proof.receipt_hash
    }

    /// How many settled care episodes this beneficiary reference has.
    ///
    /// Extends the counter's TTL like every other persistent read: a patient
    /// who keeps being treated must not have their history archived out from
    /// under them because only the receipt entries were being extended.
    pub fn count_for(env: Env, beneficiary_ref: BytesN<32>) -> u32 {
        let key = DataKey::Count(beneficiary_ref);
        match env.storage().persistent().get::<_, u32>(&key) {
            Some(count) => {
                common::extend_persistent(&env, &key);
                count
            }
            None => 0,
        }
    }

    /// A clinic's on-chain track record: `(count, total_amount)`.
    ///
    /// The count is the receipts minted for this provider and the total is
    /// the sum of their amounts, in the same base units the receipts carry.
    /// Exact and read-only: no signature, no indexer. A provider with no
    /// receipts returns `(0, 0)`. Both entries are TTL-extended on read like
    /// every other persistent entry, so a clinic's record is not archived
    /// out from under it while it is being read.
    pub fn provider_stats(env: Env, provider: Address) -> (u32, i128) {
        let count_key = DataKey::ProviderCount(provider.clone());
        let count: u32 = match env.storage().persistent().get(&count_key) {
            Some(count) => {
                common::extend_persistent(&env, &count_key);
                count
            }
            None => 0,
        };

        let total_key = DataKey::ProviderTotal(provider);
        let total: i128 = match env.storage().persistent().get(&total_key) {
            Some(total) => {
                common::extend_persistent(&env, &total_key);
                total
            }
            None => 0,
        };

        (count, total)
    }

    /// A clinic's full track record: receipts, money and how long payment
    /// took.
    ///
    /// `average_settlement_secs` is the mean of the real elapsed time between a
    /// voucher being funded and being settled, in seconds, over the receipts
    /// whose voucher creation time is known. Receipts written before that time
    /// was recorded are reported in `untimed_receipts` and excluded from the
    /// average: counting them as zero would claim instant settlement that
    /// nobody measured.
    ///
    /// Exact and read-only: no signature, no indexer. A provider with no
    /// receipts returns all zeros. Every entry read is TTL-extended.
    pub fn provider_settlement_stats(env: Env, provider: Address) -> ProviderStats {
        let (total_receipts, total_settled_amount) =
            Self::provider_stats(env.clone(), provider.clone());
        let duration = storage::read_settlement_duration(&env, &provider);
        let average_settlement_secs = if duration.counted == 0 || duration.total_secs <= 0 {
            0
        } else {
            let mean = duration.total_secs / duration.counted as i128;
            if mean > u64::MAX as i128 {
                u64::MAX
            } else {
                mean as u64
            }
        };
        // `counted` can never exceed the receipt count, but the subtraction is
        // guarded anyway so a corrupt entry reads as zero rather than trapping.
        let untimed_receipts = total_receipts.saturating_sub(duration.counted);
        ProviderStats {
            total_receipts,
            total_settled_amount,
            average_settlement_secs,
            timed_receipts: duration.counted,
            untimed_receipts,
        }
    }

    /// Protocol-wide settled receipt count and total amount.
    ///
    /// Both values are maintained on every successful mint with checked
    /// arithmetic. Reading them extends the contract instance TTL.
    pub fn totals(env: Env) -> (u32, i128) {
        common::extend_instance(&env);
        let count = env
            .storage()
            .instance()
            .get(&DataKey::TotalCount)
            .unwrap_or(0);
        let amount = env
            .storage()
            .instance()
            .get(&DataKey::TotalAmount)
            .unwrap_or(0);
        (count, amount)
    }

    /// A clinic's receipts in mint order, newest last.
    ///
    /// `start` is the index of the first receipt to return; `limit` is capped
    /// at `MAX_RECEIPTS_PAGE` so one read cannot exceed host limits. Page by
    /// calling again with `start += returned.len()`. A provider with no
    /// receipts returns an empty list, and one clinic's index never includes
    /// another clinic's receipts.
    pub fn receipts_of_provider(
        env: Env,
        provider: Address,
        start: u32,
        limit: u32,
    ) -> Vec<Receipt> {
        let mut out = Vec::new(&env);

        let count_key = DataKey::ProviderCount(provider.clone());
        let total: u32 = match env.storage().persistent().get(&count_key) {
            Some(total) => total,
            None => return out,
        };
        common::extend_persistent(&env, &count_key);

        let Some((start, end)) = common::page_bounds(start, limit, total, MAX_RECEIPTS_PAGE) else {
            return out;
        };
        for index in start..end {
            let entry_key = DataKey::ProviderReceipt(provider.clone(), index);
            if let Some(voucher_id) = env.storage().persistent().get::<_, u64>(&entry_key) {
                common::extend_persistent(&env, &entry_key);
                // A missing receipt would mean a broken index; skip it rather
                // than failing the whole page.
                if let Ok(receipt) = Self::get_receipt(env.clone(), voucher_id) {
                    out.push_back(receipt);
                }
            }
        }
        out
    }

    /// Human-readable name shown by wallets and explorers.
    ///
    /// Read-only view, no signature required. Receipts are soulbound: there is
    /// no transfer function, so a receipt stays bound to the beneficiary
    /// reference it was minted against.
    pub fn name(env: Env) -> String {
        String::from_str(&env, RECEIPT_NAME)
    }

    /// Token-style symbol shown by wallets and explorers.
    ///
    /// Read-only view, no signature required. Receipts are soulbound.
    pub fn symbol(env: Env) -> String {
        String::from_str(&env, RECEIPT_SYMBOL)
    }

    /// Read-only, per-receipt URI for explorers and wallets.
    ///
    /// The URI is derived only from `voucher_id`. It contains no patient or
    /// beneficiary data — it is an opaque pointer to the receipt, not the
    /// care record itself. No signature required.
    pub fn receipt_uri(env: Env, voucher_id: u64) -> String {
        String::from_str(&env, &alloc::format!("{}{}", RECEIPT_URI_BASE, voucher_id))
    }

    pub fn get_minter(env: Env) -> Result<Address, ReceiptError> {
        env.storage()
            .instance()
            .get(&DataKey::Minter)
            .ok_or(ReceiptError::NotInitialized)
    }

    pub fn get_admin(env: Env) -> Result<Address, ReceiptError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(ReceiptError::NotInitialized)
    }

    /// Storage layout version, or 0 if not yet set.
    pub fn get_storage_version(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::StorageVersion)
            .unwrap_or(0)
    }

    /// Upgrades the contract's Wasm byte-code in place. Admin only.
    pub fn upgrade(
        env: Env,
        admin: Address,
        new_wasm_hash: BytesN<32>,
    ) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        Self::require_admin(&env, &admin)?;
        #[allow(deprecated)]
        env.deployer()
            .update_current_contract_wasm(new_wasm_hash.clone());
        common::extend_instance(&env);
        Upgraded { new_wasm_hash }.publish(&env);
        Ok(())
    }

    /// Migrates the contract storage layout after an upgrade. Admin only.
    pub fn migrate(env: Env, admin: Address) -> Result<(), ReceiptError> {
        let _guard = common::enter(&env)?;
        Self::require_admin(&env, &admin)?;
        let current_version = Self::get_storage_version(env.clone());
        let new_version = current_version.saturating_add(1);
        env.storage()
            .instance()
            .set(&DataKey::StorageVersion, &new_version);
        common::extend_instance(&env);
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
    /// Written to instance storage when the receipt book is initialised and
    /// refreshed by `migrate`. External tools and the indexer read it to see
    /// which build and optional features a deployment runs. No signature is
    /// required.
    pub fn contract_info(env: Env) -> common::ContractInfo {
        common::read_contract_info(&env, FEATURES)
    }

    fn require_admin(env: &Env, admin: &Address) -> Result<(), ReceiptError> {
        let stored: Address =
            common::read_admin(env, &DataKey::Admin).ok_or(ReceiptError::NotInitialized)?;
        common::require_admin(&stored, admin)?;
        Ok(())
    }

    fn require_minter(env: &Env, minter: &Address) -> Result<(), ReceiptError> {
        let stored: Address = env
            .storage()
            .instance()
            .get(&DataKey::Minter)
            .ok_or(ReceiptError::NotInitialized)?;
        if stored != *minter {
            return Err(ReceiptError::NotAuthorized);
        }
        minter.require_auth();
        Ok(())
    }

    fn read_counters(env: &Env, provider: &Address) -> (u32, i128, u32, i128) {
        let total_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalCount)
            .unwrap_or(0);
        let total_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalAmount)
            .unwrap_or(0);
        let provider_count: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::ProviderCount(provider.clone()))
            .unwrap_or(0);
        let provider_total: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::ProviderTotal(provider.clone()))
            .unwrap_or(0);
        (total_count, total_amount, provider_count, provider_total)
    }

    fn write_counters(
        env: &Env,
        provider: &Address,
        total_count: u32,
        total_amount: i128,
        provider_count: u32,
        provider_total: i128,
    ) {
        let provider_count_key = DataKey::ProviderCount(provider.clone());
        env.storage()
            .persistent()
            .set(&provider_count_key, &provider_count);
        common::extend_persistent(env, &provider_count_key);

        let provider_total_key = DataKey::ProviderTotal(provider.clone());
        env.storage()
            .persistent()
            .set(&provider_total_key, &provider_total);
        common::extend_persistent(env, &provider_total_key);

        env.storage()
            .instance()
            .set(&DataKey::TotalCount, &total_count);
        env.storage()
            .instance()
            .set(&DataKey::TotalAmount, &total_amount);
        common::extend_instance(env);
    }

    #[allow(clippy::too_many_arguments)]
    /// Hashes a receipt into the tamper-evident chain.
    ///
    /// The preimage is versioned and length-prefixed where a field is
    /// variable width, so two different receipts cannot hash alike.
    fn receipt_hash(
        env: &Env,
        receipt: &Receipt,
        chain_index: u64,
        previous_hash: &BytesN<32>,
    ) -> BytesN<32> {
        let mut preimage = alloc::vec::Vec::new();
        preimage.extend_from_slice(b"SCI-RECEIPT-PROOF-V1");
        preimage.extend_from_slice(&chain_index.to_be_bytes());
        preimage.extend_from_slice(&receipt.voucher_id.to_be_bytes());
        preimage.extend_from_slice(&receipt.beneficiary_ref.to_array());
        let provider = receipt.provider.to_string();
        let provider_bytes = provider.to_bytes();
        // `Bytes::len` is already `u32`, so the proof preimage is unchanged.
        let provider_len = provider_bytes.len();
        preimage.extend_from_slice(&provider_len.to_be_bytes());
        for byte in provider_bytes.iter() {
            preimage.push(byte);
        }
        preimage.extend_from_slice(&receipt.service_code.to_be_bytes());
        preimage.extend_from_slice(&receipt.amount.to_be_bytes());
        preimage.extend_from_slice(&receipt.fee.to_be_bytes());
        preimage.extend_from_slice(&receipt.net.to_be_bytes());
        preimage.extend_from_slice(&receipt.settled_at.to_be_bytes());
        preimage.extend_from_slice(&previous_hash.to_array());
        env.crypto()
            .sha256(&Bytes::from_slice(env, &preimage))
            .into()
    }

    fn mint_one_with_counters(
        env: &Env,
        voucher_id: u64,
        beneficiary_ref: BytesN<32>,
        provider: &Address,
        service_code: u32,
        amount: i128,
        fee: i128,
        net: i128,
        external_ref: Option<String>,
        settled_at: u64,
        created_at: u64,
        total_count: &mut u32,
        total_amount: &mut i128,
        provider_count: &mut u32,
        provider_total: &mut i128,
    ) -> Result<(), ReceiptError> {
        if amount <= 0 || fee < 0 || net < 0 {
            return Err(ReceiptError::InvalidAmount);
        }
        if fee.checked_add(net) != Some(amount) {
            return Err(ReceiptError::AmountSplitMismatch);
        }

        let key = DataKey::Receipt(voucher_id);
        if env.storage().persistent().has(&key) {
            return Err(ReceiptError::ReceiptExists);
        }

        let next_total_count = total_count
            .checked_add(1)
            .ok_or(ReceiptError::MathOverflow)?;
        let next_total_amount = total_amount
            .checked_add(amount)
            .ok_or(ReceiptError::MathOverflow)?;
        let next_provider_count = provider_count
            .checked_add(1)
            .ok_or(ReceiptError::MathOverflow)?;
        let next_provider_total = provider_total
            .checked_add(amount)
            .ok_or(ReceiptError::MathOverflow)?;

        let chain_index: u64 = env
            .storage()
            .instance()
            .get(&DataKey::ChainLength)
            .unwrap_or(0);
        let next_chain_length = chain_index
            .checked_add(1)
            .ok_or(ReceiptError::MathOverflow)?;
        let previous_hash: BytesN<32> = env
            .storage()
            .instance()
            .get(&DataKey::ChainHead)
            .unwrap_or_else(|| BytesN::from_array(env, &[0u8; 32]));

        let receipt = Receipt {
            voucher_id,
            beneficiary_ref: beneficiary_ref.clone(),
            provider: provider.clone(),
            service_code,
            amount,
            fee,
            net,
            external_ref,
            settled_at,
            // A creation time in the future is not believable, and taking it
            // would understate the clinic's time to payment. It is recorded as
            // unknown instead.
            created_at: if created_at > 0 && created_at <= settled_at {
                created_at
            } else {
                0
            },
            superseded_by: None,
            corrects: None,
            correction_reason: None,
        };
        let receipt_hash = Self::receipt_hash(env, &receipt, chain_index, &previous_hash);
        storage::write_receipt(env, &receipt);

        let proof_key = DataKey::ReceiptProof(voucher_id);
        env.storage().persistent().set(
            &proof_key,
            &StoredReceiptProof(chain_index, previous_hash, receipt_hash.clone()),
        );
        common::extend_persistent(env, &proof_key);
        env.storage()
            .instance()
            .set(&DataKey::ChainHead, &receipt_hash);
        env.storage()
            .instance()
            .set(&DataKey::ChainLength, &next_chain_length);
        common::extend_instance(env);

        // The settlement duration, when it is known, is added to the
        // provider's accumulator. Both counters are checked, so a clinic's
        // history can never wrap.
        if receipt.created_at > 0 {
            let elapsed = settled_at
                .checked_sub(receipt.created_at)
                .ok_or(ReceiptError::MathOverflow)?;
            let mut duration = storage::read_settlement_duration(env, provider);
            duration.total_secs = duration
                .total_secs
                .checked_add(elapsed as i128)
                .ok_or(ReceiptError::MathOverflow)?;
            duration.counted = duration
                .counted
                .checked_add(1)
                .ok_or(ReceiptError::MathOverflow)?;
            storage::write_settlement_duration(env, provider, &duration);
        }

        let count_key = DataKey::Count(beneficiary_ref.clone());
        let count: u32 = env.storage().persistent().get(&count_key).unwrap_or(0);
        let next_count = count.checked_add(1).ok_or(ReceiptError::MathOverflow)?;
        env.storage().persistent().set(&count_key, &next_count);
        common::extend_persistent(env, &count_key);

        let provider_entry_key = DataKey::ProviderReceipt(provider.clone(), *provider_count);
        env.storage()
            .persistent()
            .set(&provider_entry_key, &voucher_id);
        common::extend_persistent(env, &provider_entry_key);

        *total_count = next_total_count;
        *total_amount = next_total_amount;
        *provider_count = next_provider_count;
        *provider_total = next_provider_total;

        ReceiptMinted {
            beneficiary_ref,
            provider: provider.clone(),
            voucher_id,
            service_code,
            amount,
            settled_at,
        }
        .publish(env);
        Ok(())
    }
}

#[cfg(test)]
mod test;
