//! Typed contract events.
//!
//! Field names here are part of the protocol's public interface: the
//! indexer decodes these by name. Renaming a field is a breaking change.

pub use sci_common::AdminChanged;
pub use sci_common::AdminProposed;
use soroban_sdk::{contractevent, Address, Vec};

use crate::types::RegionTarget;

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Initialized {
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetDeposited {
    #[topic]
    pub sponsor: Address,
    /// What was deposited.
    pub amount: i128,
    /// The sponsor's unused budget after the deposit.
    pub available: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RulesSet {
    #[topic]
    pub sponsor: Address,
    /// The match ratio, in basis points.
    pub match_bps: u32,
    /// The most the sponsor will add for one voucher.
    pub cap_per_voucher: i128,
    /// The least a voucher may be worth to qualify.
    pub min_voucher_amount: i128,
    /// How long a voucher must have been funded before it qualifies.
    pub min_voucher_age_secs: u64,
    /// The campaign start time, in ledger seconds since the epoch.
    pub starts_at: u64,
    /// The campaign end time, in ledger seconds since the epoch.
    pub ends_at: u64,
    /// The most the sponsor will commit to one clinic; `0` means no cap.
    pub cap_per_provider: i128,
    /// The most the sponsor will commit to one country; `0` means no cap.
    pub cap_per_country: i128,
    /// The most the sponsor will add as a share of the matched voucher's own
    /// amount, in basis points; `0` means no share cap.
    pub max_match_share_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchCreated {
    #[topic]
    pub sponsor: Address,
    #[topic]
    pub original_voucher_id: u64,
    /// The matching voucher this contract funded.
    pub matched_voucher_id: u64,
    /// The clinic the care goes to.
    pub provider: Address,
    /// The service the care is for.
    pub service_code: u32,
    /// What the match cost the sponsor.
    pub amount: i128,
    /// When the match was made.
    pub matched_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeoRulesSet {
    #[topic]
    pub sponsor: Address,
    /// How many `(country, region)` targets the sponsor now has.
    pub targets: u32,
    /// The targets themselves, so an indexer can answer "who targets Lagos?"
    /// without reading storage.
    pub eligible_regions: Vec<RegionTarget>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EpochConfigSet {
    #[topic]
    pub admin: Address,
    /// Length of one epoch, in seconds.
    pub epoch_secs: u64,
    /// Ledger time epoch 0 began at.
    pub epoch_start: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitmentCreated {
    #[topic]
    pub sponsor: Address,
    #[topic]
    pub commitment_id: u64,
    /// What each epoch releases into the matching budget.
    pub amount_per_epoch: i128,
    /// How many epochs the commitment covers.
    pub epochs: u32,
    /// Everything reserved up front, in the same base units.
    pub reserved: i128,
    pub start_at: u64,
    pub end_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitmentEpochReleased {
    #[topic]
    pub sponsor: Address,
    #[topic]
    pub commitment_id: u64,
    /// The epoch whose share was released.
    pub epoch: u32,
    /// What was released into the matching budget.
    pub amount: i128,
    /// What is still reserved for later epochs.
    pub reserved: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitmentCancelled {
    #[topic]
    pub sponsor: Address,
    #[topic]
    pub commitment_id: u64,
    /// What came back to the sponsor's available budget.
    pub released: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommitmentCompleted {
    #[topic]
    pub sponsor: Address,
    #[topic]
    pub commitment_id: u64,
    /// How many epochs were released in total.
    pub epochs: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchSettled {
    #[topic]
    pub sponsor: Address,
    /// The matching voucher that was settled.
    pub matched_voucher_id: u64,
    /// What the sponsor's budget was spent on.
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchRefunded {
    #[topic]
    pub sponsor: Address,
    /// The matching voucher that was refunded.
    pub matched_voucher_id: u64,
    /// What came back to the sponsor's budget.
    pub amount: i128,
}

/// A sponsor restricted or widened the service categories it matches.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CategoriesSet {
    #[topic]
    pub sponsor: Address,
    pub categories: Vec<u32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawRequested {
    #[topic]
    pub sponsor: Address,
    pub amount: i128,
    pub unlock_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawRequestCancelled {
    #[topic]
    pub sponsor: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawNoticeChanged {
    #[topic]
    pub admin: Address,
    pub notice_secs: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetWithdrawn {
    #[topic]
    pub sponsor: Address,
    /// What was withdrawn.
    pub amount: i128,
    /// The sponsor's unused budget after the withdrawal.
    pub available: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetReclaimed {
    #[topic]
    pub sponsor: Address,
    /// What was reclaimed. Only ever the sponsor's unmatched budget; money
    /// committed to an open or settled match is never included.
    pub amount: i128,
    /// The sponsor's unused budget after the reclaim. Always zero: the call
    /// reclaims everything unmatched at once.
    pub available: i128,
}
