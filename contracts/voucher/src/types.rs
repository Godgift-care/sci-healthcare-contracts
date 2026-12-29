use soroban_sdk::{contracterror, contracttype, Address, BytesN};

/// Lifecycle of a single care voucher.
///
/// ```text
///                  claim            attest          settle
///   Funded ──────────────> Claimed ────────> Attested ──────> Settled
///     │                       │                  │
///     │ refund                │ dispute          │ dispute
///     │ (expired or           ▼                  ▼
///     │  clinic inactive)  Disputed <────────────┘
///     ▼                       │                       │
///  Refunded  <──── resolve ───┴──── resolve ────> Settled
///     ▲                       │
///     └── refund (claimed grace or disputed for 30 days)
/// ```
///
/// `Settled` and `Refunded` are terminal.
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoucherStatus {
    Funded = 0,
    Claimed = 1,
    Attested = 2,
    Settled = 3,
    Disputed = 4,
    Refunded = 5,
}

/// An escrowed commitment to pay one provider for one service.
///
/// The funder is whoever paid — the patient themselves, or a family member
/// sending from abroad. `beneficiary_ref` is an opaque salted hash of an
/// off-chain patient identifier; it carries no clinical meaning and cannot
/// be reversed into an identity from on-chain data alone.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Voucher {
    pub id: u64,
    pub funder: Address,
    pub beneficiary_ref: BytesN<32>,
    pub provider: Address,
    pub service_code: u32,
    pub amount: i128,
    pub status: VoucherStatus,
    pub created_at: u64,
    pub expires_at: u64,
    pub claimed_at: u64,
    pub attested_at: u64,
    /// Earliest ledger time at which `settle` may run. Zero until attested.
    pub dispute_deadline: u64,
    /// Ledger time when `dispute` moved this voucher to `Disputed`. Zero
    /// until disputed.
    pub disputed_at: u64,
    /// Attester who confirmed delivery, recorded by `attest`.
    ///
    /// `None` until attestation. Settlement pays this address its share of
    /// the protocol fee, which is why it is stored on the voucher rather than
    /// looked up later: the attester of record is the one who did the work.
    pub attester: Option<Address>,
    /// Ledger sequence of the last write to this voucher: funding, claim,
    /// attestation, dispute, settlement, refund, redirect or reduction.
    ///
    /// Indexers reconcile against ledger sequence rather than ledger time,
    /// which is only approximate. Vouchers written before this field existed
    /// decode with `0`, meaning the ledger is unknown.
    pub updated_ledger: u32,
    /// Clinic's response to a dispute; zero means no response was submitted.
    pub response_code: u32,
    /// Clinical outcome code recorded by the attester alongside attestation;
    /// zero (`OUTCOME_UNSPECIFIED`) means `attest` was used instead of
    /// `attest_with_outcome`, or no outcome was given.
    pub outcome_code: u32,
    /// A second funder who topped up this voucher with `add_co_funder`
    /// while it was still `Funded`. `None` until one does.
    pub co_funder: Option<Address>,
    /// The co-funder's share of `amount`, set once by `add_co_funder` and
    /// never afterwards. Zero while `co_funder` is `None`. On refund, this
    /// much goes back to `co_funder` and `amount - co_funder_share` to
    /// `funder`; on settlement the clinic is paid against the combined
    /// `amount` as always.
    pub co_funder_share: i128,
    /// The protocol fee, in basis points, in force when this voucher was
    /// funded.
    ///
    /// Settlement uses this stored value, not the current global `fee_bps`,
    /// so a later configuration change cannot alter the terms a funder was
    /// quoted. `quote` still uses the current configuration because it prices
    /// new vouchers.
    ///
    /// A voucher written before this field existed decodes with
    /// `UNKNOWN_FEE_BPS` and settles at the fee in force at settlement time,
    /// exactly as it did before the snapshot existed.
    pub fee_bps: u32,
    /// Optional 32-byte memo the funder attached, for example an external
    /// payment reference or an invoice id. The contract never reads it; it is
    /// there so a funder's own books and the ledger can be reconciled without
    /// a side channel.
    ///
    /// A voucher written before this field existed decodes with `None`.
    pub memo: Option<BytesN<32>>,
}

/// `Voucher.fee_bps` value used by vouchers written before the fee was
/// snapshotted at funding. Such a voucher settles at the current configured
/// fee.
pub const UNKNOWN_FEE_BPS: u32 = u32::MAX;

/// Optional terms a funder can attach to a voucher with
/// `create_voucher_with_options`. Both default to off, and a voucher funded
/// with `create_voucher` behaves exactly as before.
#[contracttype]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoucherOptions {
    /// SHA-256 of a secret the funder gives the patient. When set, the clinic
    /// can only claim with `claim_with_proof`, revealing the secret, which
    /// shows it had the patient in front of it.
    pub presence_commitment: Option<BytesN<32>>,
    /// Seconds the funder has to dispute after attestation, in place of the
    /// protocol-wide `Config.dispute_window`. Must lie within the dispute
    /// window bounds.
    pub dispute_window: Option<u64>,
    /// Optional 32-byte memo stored on the voucher. See `Voucher::memo`.
    pub memo: Option<BytesN<32>>,
}

/// Protocol-level settings, fixed at initialization.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub admin: Address,
    pub registry: Address,
    pub receipt_book: Address,
    /// Settlement token. USDC on Stellar in production.
    pub token: Address,
    /// Maximum amount accepted for one voucher, in the settlement token's
    /// smallest unit.
    pub max_amount: i128,
    /// Seconds a funder has to dispute after attestation.
    pub dispute_window: u64,
    /// Protocol fee in basis points. 100 = 1%.
    pub fee_bps: u32,
    /// Share of the voucher amount paid to the attester, in basis points.
    ///
    /// Carved out of `fee_bps`, so it can never exceed the protocol fee:
    /// the clinic's net is unchanged, the attester receives
    /// `amount * attester_share_bps / 10_000`, and the fee account receives
    /// the rest. Zero means attesters are not paid at settlement, which is
    /// exactly the pre-attester-share behaviour.
    pub attester_share_bps: u32,
    pub fee_account: Address,
}
/// A fee, dispute window and fee account proposed by `propose_config` and
/// waiting out `CONFIG_CHANGE_DELAY_SECS` before `apply_config` may activate
/// it.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingConfig {
    pub fee_bps: u32,
    pub dispute_window: u64,
    pub fee_account: Address,
    /// Earliest ledger time at which `apply_config` may activate this change.
    pub effective_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Config,
    NextId,
    /// The band `set_fee_bps` must keep the protocol fee inside. Absent
    /// means `(0, MAX_FEE_BPS)`: the protocol-wide ceiling, unnarrowed.
    FeeBounds,
    Voucher(u64),
    /// Address nominated by `propose_admin`, awaiting `accept_admin`.
    PendingAdmin,
    /// The pending voucher amount cap and the earliest time it may be activated.
    PendingMaxAmount,
    /// Most attestations one attester may make per UTC day. Unset means
    /// `DEFAULT_MAX_ATTESTATIONS_PER_DAY`.
    AttestationCap,
    /// Attestations made by an attester on a UTC day (`timestamp / 86400`).
    /// Temporary storage: it only has to outlive the day it counts.
    Attestations(Address, u64),
    /// A voucher's `VoucherOptions`. Written only for vouchers that set one,
    /// so a plain voucher pays for no extra storage.
    Options(u64),
    /// Shortest and longest per-voucher dispute window a funder may choose.
    /// Unset means `DEFAULT_DISPUTE_WINDOW_BOUNDS`.
    DisputeWindowBounds,
    /// Total amount held in escrow by vouchers that are not yet settled or
    /// refunded. Kept in instance storage and updated on every movement of
    /// funds, so `escrow_summary` can report it without scanning vouchers.
    OpenEscrow,
    /// What a clinic currently has in escrow: see `Exposure`.
    Exposure(Address),
    /// Most value one clinic may hold in escrow at once. Unset or 0 means
    /// unlimited.
    EscrowCap,
    /// Value above which a voucher must carry a presence commitment. Unset
    /// or 0 means no protocol-level requirement.
    PresenceThreshold,
    /// Configurable grace period after expiry for a claimed, unattested voucher.
    ClaimGracePeriod,
    /// Whether the optional address screening hook is on. Off when absent.
    AddressScreeningEnabled,
    /// Addresses blocked by the optional screening hook.
    SanctionedAddress(Address),
    /// A recurring voucher template.
    RecurringVoucher(u64),
    /// Next recurring template id.
    NextRecurringId,
    /// Fraction of `EscrowCap`, in basis points, at which a clinic crossing
    /// it fires `EscrowCapWarning`. Unset or 0 disables the warning.
    EscrowCapWarnBps,
    /// Whether a clinic is currently above `EscrowCapWarnBps` of its cap, so
    /// the warning fires once per crossing instead of on every funding call
    /// while it stays above the threshold.
    ExposureWarned(Address),
    /// Count and total amount of vouchers currently in a status, across every
    /// clinic. Maintained on every voucher write, so an indexer can cross-check
    /// its own projection cheaply instead of only trusting a full event replay.
    StatusAggregate(VoucherStatus),
    /// The same count and total, scoped to one clinic.
    ClinicStatusAggregate(Address, VoucherStatus),
    /// Vouchers the clinic has claimed for one service and not yet settled or
    /// refunded. Checked against the registry's per-service capacity at claim.
    ActiveServiceVouchers(Address, u32),
    /// Seconds between the dispute deadline and when `settle` may release
    /// funds. Unset means 0 (no extra hold).
    SettlementDelay,
    /// Contract code / schema version for migrations.
    StorageVersion,
    /// A proposed fee and dispute-window change awaiting `apply_config`.
    PendingConfig,
    /// Bond a funder posts to dispute, in basis points of the voucher
    /// amount. Unset or 0 means disputing is free.
    DisputeBondBps,
    /// Bond held for a voucher's open dispute. Absent when none was posted.
    DisputeBond(u64),
    /// Seconds before a voucher expires at which `check_voucher_expiry`
    /// warns. Absent means the default intervals.
    ExpiryWarningIntervals,
    /// Intervals already warned for a voucher. Written only after a warning
    /// fires, so an un-warned voucher pays for no extra entry.
    ExpiryWarned(u64),
    /// Whether funded vouchers may be transferred to another beneficiary.
    /// Unset means disabled (admin opt-in).
    TransferEnabled,
}

/// A funder's standing instruction to fund the same care repeatedly.
///
/// The template itself escrows nothing: each due instalment is materialised
/// as an ordinary voucher, so a funder who runs out of balance simply fails
/// to materialise the next one rather than having money locked up front.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RecurringVoucher {
    pub id: u64,
    pub funder: Address,
    pub beneficiary_ref: BytesN<32>,
    pub provider: Address,
    pub service_code: u32,
    pub amount: i128,
    pub interval_secs: u64,
    pub next_at: u64,
    pub remaining: u32,
    pub cancelled: bool,
}

/// A clinic's open vouchers: every voucher funded to it that has not yet
/// been settled or refunded, counted and summed.
///
/// Raised by `create_voucher` and lowered when a voucher settles or refunds,
/// so it backs both the clinic's declared capacity and the protocol's
/// per-clinic escrow cap.
#[contracttype]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exposure {
    pub vouchers: u32,
    pub value: i128,
}

/// A count and amount total for one status bucket, as it is stored.
#[contracttype]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aggregate {
    pub count: u32,
    pub total: i128,
}

/// One row of the read-only aggregate views: a status with its current count
/// and total escrowed amount.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StatusAggregate {
    pub status: VoucherStatus,
    pub count: u32,
    pub total: i128,
}

/// Aggregate count and total amount of every voucher currently in `status`.
/// Returned by `voucher_totals_by_status`, one entry per `VoucherStatus`
/// variant, so an indexer can reconcile its own event-scan projection against
/// a cheap on-chain read instead of only trusting a full replay.
#[contracttype]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusTotals {
    pub count: u32,
    pub value: i128,
}

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VoucherError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    NotAuthorized = 3,
    VoucherNotFound = 4,
    ProviderNotActive = 5,
    ServiceNotOffered = 6,
    AmountBelowPrice = 7,
    InvalidAmount = 8,
    InvalidExpiry = 9,
    InvalidStatus = 10,
    VoucherExpired = 11,
    NotYetExpired = 12,
    DisputeWindowOpen = 13,
    DisputeWindowClosed = 14,
    InvalidFee = 15,
    MathOverflow = 16,
    NoPendingAdmin = 17,
    /// The clinic has paused this service; it cannot be funded until it
    /// is made available again.
    ServiceUnavailable = 18,
    /// This attester has used up today's attestations; try again tomorrow
    /// (UTC) or ask the admin to raise the cap.
    AttestationCapReached = 19,
    /// The attestation cap must be at least 1.
    InvalidAttestationCap = 20,
    /// `attester_share_bps` was greater than `fee_bps`. The attester's share
    /// is carved out of the protocol fee, so it cannot exceed it.
    InvalidAttesterShare = 21,
    /// The new amount is not lower than the amount already escrowed, so
    /// there is nothing to give back.
    AmountNotReduced = 22,
    /// The contract holds less of the settlement token than this voucher
    /// escrows. Happens only if the token issuer clawed escrowed funds back.
    EscrowShortfall = 23,
    /// The token refused the payment, typically because the issuer froze
    /// (deauthorized) the escrow or the recipient. Nothing moved; the voucher
    /// is unchanged and the call can be retried once the freeze is lifted.
    TokenTransferFailed = 24,
    /// The clinic already has as many vouchers outstanding as the capacity it
    /// declared in the registry.
    ProviderAtCapacity = 25,
    /// Funding this voucher would take the clinic's escrow above the
    /// per-clinic cap.
    EscrowCapReached = 26,
    /// The per-clinic escrow cap cannot be negative.
    InvalidEscrowCap = 27,
    /// This voucher was funded with a presence commitment, so the clinic must
    /// claim it with `claim_with_proof`.
    PresenceProofRequired = 28,
    /// The secret does not hash to the voucher's presence commitment.
    InvalidPresenceProof = 29,
    /// `claim_with_proof` on a voucher funded without a presence commitment.
    NoPresenceCommitment = 30,
    /// The chosen dispute window is outside the allowed bounds, or the bounds
    /// themselves are invalid.
    InvalidDisputeWindow = 31,
    /// The amount is more than `MAX_OVERPAY_BPS` above the listed service price.
    AmountAboveMaxPrice = 35,
    /// A configured maximum voucher amount was zero or negative.
    InvalidMaxAmount = 36,
    /// A scheduled maximum-amount change gave less than the required notice.
    MaxAmountNoticeTooShort = 37,
    /// `apply_max_amount` ran with no maximum-amount change pending.
    NoPendingMaxAmount = 38,
    /// A pending maximum-amount change has not yet reached its effective time.
    MaxAmountChangeNotReady = 39,
    /// The clinic already responded to this dispute; a dispute is answered once.
    DisputeAlreadyResponded = 40,
    /// A dispute response code was zero; zero means "no response".
    InvalidResponseCode = 41,
    /// A voucher was funded by the clinic that would be paid for it.
    SelfFunded = 42,
    /// The service requires a presence commitment that was not supplied.
    PresenceCommitmentRequired = 43,
    /// The funded amount is above the configured maximum voucher amount.
    AmountExceedsMax = 44,
    /// The listed service price changed between funding and settlement.
    PriceChanged = 45,
    /// A token transfer moved a different amount than the contract expected.
    TokenAmountMismatch = 46,
    /// A configured presence-commitment threshold was negative.
    InvalidPresenceThreshold = 47,
    /// An outcome code given to `attest_with_outcome` is not one of the
    /// allowed values.
    InvalidOutcomeCode = 48,
    /// `add_co_funder` on a voucher that already has one: only a single
    /// co-funder is supported per voucher.
    CoFunderAlreadySet = 49,
    /// A co-funder contribution was zero or negative.
    InvalidCoFunderAmount = 50,
    /// The co-funder is the same address as the funder, or the provider.
    InvalidCoFunder = 51,
    /// The receipt book refused to mint the care receipt. The payout is
    /// rolled back with it, so the call can be retried.
    ReceiptMintFailed = 52,
    /// The dispute bond is above `MAX_DISPUTE_BOND_BPS`.
    InvalidDisputeBond = 53,
    /// An expiry warning interval was zero.
    InvalidExpiryWarningInterval = 54,
    /// `set_escrow_cap_warn_bps` was given a value above 10_000 (100%).
    InvalidEscrowCapWarnBps = 55,
    /// Beneficiary transfers are disabled; the admin has not opted in.
    TransfersDisabled = 56,
    /// A shared helper refused a re-entrant call (sci-common's guard).
    Reentrant = 57,
    /// `apply_config` ran with no configuration change proposed.
    ///
    /// Numbered 58 rather than the 52 it carried when the delayed-config
    /// feature landed: `ReceiptMintFailed` took 52 on another branch, and
    /// error codes are never renumbered once a client has seen them.
    NoPendingConfig = 58,
    /// A proposed configuration change has not reached its effective time.
    ConfigChangeNotReady = 59,
    /// `settle_batch` was given more vouchers than `MAX_SETTLE_BATCH`.
    BatchTooLarge = 60,
    /// The memo can only be set or cleared while the voucher is still
    /// `Funded`: once the clinic has claimed it, the terms are fixed.
    MemoNotAllowed = 61,
    /// The address is blocked by the optional sanctioned-address hook.
    ///
    /// Numbered after the codes this branch already used: error numbers are an
    /// external interface, so an existing one is never renumbered. The branch
    /// this feature came from gave it 48, which `TokenAmountMismatch` and the
    /// codes around it already hold here.
    AddressSanctioned = 62,
    /// The configured claim grace period is outside the allowed bounds.
    InvalidClaimGracePeriod = 63,
    /// The recurring template or its remaining instalments are invalid.
    InvalidRecurringVoucher = 64,
    /// The recurring template is cancelled or no longer has instalments.
    RecurringVoucherCancelled = 65,
    /// `resolve_stale_disputes` was called with an empty list of ids.
    EmptyBatch = 66,
    /// `settle` was called during the admin-configured hold period after the
    /// dispute window closed, while the admin still has time to review.
    ///
    /// Numbered after the codes this branch already used; the branch this
    /// feature came from gave it 54, which `InvalidExpiryWarningInterval`
    /// holds here.
    SettlementDelayActive = 67,
    /// The clinic already has as many active vouchers for this service as the
    /// per-service capacity it declared in the registry.
    ///
    /// Numbered after the codes this branch already used; the branch this
    /// feature came from gave it 54.
    ServiceAtCapacity = 68,
    /// A provider rating given to `attest_with_rating` is outside 1..=5.
    InvalidRating = 69,
}

/// Clinical outcome recorded alongside an attestation, bounded to a known
/// set so the indexer and any downstream reporting can trust the value.
pub const OUTCOME_UNSPECIFIED: u32 = 0;
pub const OUTCOME_TREATED: u32 = 1;
pub const OUTCOME_REFERRED: u32 = 2;
pub const OUTCOME_NO_SHOW: u32 = 3;

/// Whether `code` is one of the allowed outcome codes.
pub fn is_valid_outcome_code(code: u32) -> bool {
    matches!(code, OUTCOME_TREATED | OUTCOME_REFERRED | OUTCOME_NO_SHOW)
}

/// Maps the shared helpers' failures onto this contract's error numbers, so
/// callers keep seeing the same codes they did before the helpers were shared.
impl From<sci_common::CommonError> for VoucherError {
    fn from(error: sci_common::CommonError) -> Self {
        match error {
            sci_common::CommonError::NotAuthorized => VoucherError::NotAuthorized,
            sci_common::CommonError::NoPendingAdmin => VoucherError::NoPendingAdmin,
            sci_common::CommonError::Reentrant => VoucherError::Reentrant,
        }
    }
}

/// Lowest provider quality score an attester may submit.
pub const MIN_PROVIDER_RATING: u32 = 1;

/// Highest provider quality score an attester may submit.
pub const MAX_PROVIDER_RATING: u32 = 5;

/// Whether `rating` is an acceptable provider quality score.
pub fn is_valid_rating(rating: u32) -> bool {
    (MIN_PROVIDER_RATING..=MAX_PROVIDER_RATING).contains(&rating)
}

#[cfg(test)]
mod error_conversion_tests {
    use super::*;

    #[test]
    fn not_authorized_maps() {
        let err: VoucherError = sci_common::CommonError::NotAuthorized.into();
        assert_eq!(err, VoucherError::NotAuthorized);
    }

    #[test]
    fn no_pending_admin_maps() {
        let err: VoucherError = sci_common::CommonError::NoPendingAdmin.into();
        assert_eq!(err, VoucherError::NoPendingAdmin);
    }
}
