use soroban_sdk::{contracterror, contracttype, Address, BytesN, String, Vec};

/// Addresses and switches this contract works with.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Address allowed to pause the desk and to hand the role on.
    pub admin: Address,
    /// The provider registry: service prices, service availability and the
    /// country a clinic is registered in.
    pub registry: Address,
    /// The voucher contract that escrows the money and runs the care
    /// lifecycle. A matching voucher is an ordinary voucher, funded by this
    /// contract.
    pub voucher: Address,
    /// The settlement token both contracts move.
    pub token: Address,
    /// While true, deposits and matches are rejected for everyone. The
    /// admin can still withdraw: pausing stops money going out, it does not
    /// trap money already here.
    pub paused: bool,
}

/// The conditions a sponsor sets for the vouchers it will match.
///
/// A sponsor picks the rules it wants and the desk honours them on every
/// match. The rules are the sponsor's own: one sponsor's cap never applies
/// to another's money.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// The match as a share of the matched voucher's amount, in basis
    /// points. `10_000` is one-for-one: the sponsor adds as much as the
    /// funder put in. `20_000` is two-for-one.
    pub match_bps: u32,
    /// The most the sponsor will add for any one voucher, whatever the
    /// ratio works out to.
    pub cap_per_voucher: i128,
    /// The least a voucher may be worth to qualify. Zero means no minimum.
    pub min_voucher_amount: i128,
    /// How long a voucher must have been funded before it qualifies, in
    /// seconds. Zero means a voucher can be matched as soon as it exists.
    ///
    /// This is the anti-farming wait: a voucher that appeared a second ago
    /// and is about to be claimed by the clinic that funded it cannot be
    /// matched in the same breath.
    pub min_voucher_age_secs: u64,
    /// The countries a matched clinic may be registered in, as ISO 3166-1
    /// alpha-2 codes. Empty means any country qualifies.
    pub eligible_countries: Vec<String>,
    /// The clinics that qualify. Empty means any clinic qualifies.
    pub eligible_providers: Vec<Address>,
    /// The service codes that qualify. Empty means any service qualifies.
    pub eligible_service_codes: Vec<u32>,
    /// The campaign start time, in ledger seconds since the epoch. `0`
    /// means unbounded in the past; matches before this time are rejected.
    pub starts_at: u64,
    /// The campaign end time, in ledger seconds since the epoch. `0`
    /// means unbounded in the future; matches after this time are rejected.
    pub ends_at: u64,
    /// The maximum total the sponsor will commit to matches for one clinic.
    /// `0` means no cap. When non-zero, the desk tracks the sponsor's
    /// committed value per clinic and refuses matches that would exceed it.
    /// The cap is reduced when a matched voucher is refunded.
    pub cap_per_provider: i128,
    /// The maximum total the sponsor will commit to matches for one country,
    /// as an ISO 3166-1 alpha-2 code. `0` means no cap. The cap is reduced
    /// when a matched voucher is refunded.
    pub cap_per_country: i128,
    /// The most the sponsor will add as a share of the matched voucher's own
    /// amount, in basis points. `0` means no share cap.
    ///
    /// Unlike `cap_per_voucher`, which is a fixed amount, this scales with
    /// the voucher, so the original funder always keeps at least the rest of
    /// the total funding. A match above the cap is refused, not clamped.
    pub max_match_share_bps: u32,
}

/// One geographic target: a country and, optionally, a subdivision inside
/// it.
///
/// `country` is an ISO 3166-1 alpha-2 code (`"NG"`). `region` is the ISO
/// 3166-2 subdivision code without the country prefix (`"LA"` for Lagos,
/// `NG-LA`). An empty `region` targets the whole country.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionTarget {
    pub country: String,
    pub region: String,
}

/// Geographic targeting stored apart from `Rules`.
///
/// Kept in its own entry so sponsors whose rules were written before region
/// targeting existed keep decoding: their entry is simply absent, and a
/// sponsor with no `GeoRules` matches by country only, exactly as before.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeoRules {
    /// Places the matched clinic may operate in. Empty means no geographic
    /// restriction beyond `Rules.eligible_countries`.
    ///
    /// A clinic qualifies when any target matches: the same country and
    /// either the target names the whole country (empty `region`) or the
    /// clinic's declared region equals `region`. A clinic that has not
    /// declared a region never matches a region-specific target.
    pub eligible_regions: Vec<RegionTarget>,
}

/// A match the sponsor has made whose matching voucher is still open.
///
/// The desk keeps these so it can tell, later, whether the money went to
/// the clinic or came back.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenMatch {
    /// The id of the matching voucher this contract funded.
    pub matched_voucher_id: u64,
    /// What the match cost the sponsor.
    pub amount: i128,
}

/// One sponsor's budget and rules.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SponsorAccount {
    /// The sponsor this account belongs to.
    pub sponsor: Address,
    /// Everything the sponsor has ever deposited.
    pub deposited: i128,
    /// Everything the sponsor has ever committed to a match. A refunded
    /// match stays counted here; the refund is counted in `refunded`.
    pub committed: i128,
    /// Money that came back from a matching voucher and is available again.
    pub refunded: i128,
    /// Everything the sponsor has ever withdrawn.
    pub withdrawn: i128,
    /// The rules the sponsor set. A `match_bps` of zero means no rules have
    /// been set yet: a ratio of zero is not a rule the desk accepts, so it
    /// can stand for "not set" without a second field.
    pub rules: Rules,
    /// Matches whose matching voucher is still open.
    pub open_matches: Vec<OpenMatch>,
    /// Committed value per provider, for `cap_per_provider` enforcement.
    /// Zero or absent means no per-provider cap.
    pub committed_per_provider: Vec<(Address, i128)>,
    /// Committed value per country, for `cap_per_country` enforcement.
    pub committed_per_country: Vec<(String, i128)>,
}

/// The sponsor dashboard view: budget, reach and active rules in one read.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SponsorDashboard {
    /// Cumulative amount this sponsor has committed to matches.
    pub total_matched: i128,
    /// Budget the sponsor can still match with or withdraw.
    pub remaining_budget: i128,
    /// Number of distinct beneficiary references this sponsor has reached.
    pub beneficiaries_reached: u32,
    /// The rules the sponsor set; an empty ratio means none are set yet.
    pub active_rules: Rules,
    /// Service category restrictions, empty when any category qualifies.
    pub eligible_categories: Vec<u32>,
}

/// The desk's totals across every sponsor.
///
/// Kept next to the per-sponsor accounts so the solvency view does not have
/// to walk every sponsor.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Totals {
    pub deposited: i128,
    pub committed: i128,
    pub refunded: i128,
    pub withdrawn: i128,
}

/// A match, and the voucher it produced.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRecord {
    /// The voucher that was matched.
    pub original_voucher_id: u64,
    /// The matching voucher this contract funded.
    pub matched_voucher_id: u64,
    /// The sponsor whose budget paid for it.
    pub sponsor: Address,
    /// What the match cost the sponsor.
    pub amount: i128,
    /// The clinic the care goes to.
    pub provider: Address,
    /// The service the care is for.
    pub service_code: u32,
    /// When the match was made.
    pub matched_at: u64,
}

/// The length of one sponsorship epoch, and when the first one began.
///
/// One definition, used by recurring commitments and by the leaderboard, so
/// "this epoch" means the same thing in both.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpochConfig {
    /// Length of one epoch in seconds. Never zero.
    pub epoch_secs: u64,
    /// Ledger time at which epoch 0 began, in seconds since the Unix epoch.
    pub epoch_start: u64,
}

impl EpochConfig {
    /// The epoch a ledger time falls in.
    ///
    /// A time before `epoch_start` belongs to epoch 0, so an incorrect start
    /// date cannot make the index wrap around.
    pub fn epoch_of(&self, at: u64) -> u32 {
        if self.epoch_secs == 0 {
            return 0;
        }
        let elapsed = at.saturating_sub(self.epoch_start);
        let index = elapsed / self.epoch_secs;
        if index > u32::MAX as u64 {
            u32::MAX
        } else {
            index as u32
        }
    }

    /// The ledger time epoch `index` begins at.
    pub fn starts_at(&self, index: u32) -> u64 {
        self.epoch_start
            .saturating_add((index as u64).saturating_mul(self.epoch_secs))
    }
}

/// A recurring commitment: a sponsor reserves money up front and the desk
/// releases one epoch's worth into its matching budget each epoch.
///
/// Soroban contracts do not run on a schedule. A commitment is a reservation
/// plus an explicit, permissionless `process_commitment` call that releases
/// the epochs that have already begun; nothing here executes by itself.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commitment {
    /// Commitment id, unique per desk.
    pub id: u64,
    /// The sponsor whose budget is reserved.
    pub sponsor: Address,
    /// What each epoch releases into the sponsor's matching budget.
    pub amount_per_epoch: i128,
    /// Ledger time the commitment starts, in seconds since the Unix epoch.
    pub start_at: u64,
    /// Ledger time the commitment ends, in seconds since the Unix epoch.
    /// Always after `start_at`.
    pub end_at: u64,
    /// The epoch this commitment's first release belongs to.
    pub start_epoch: u32,
    /// How many epochs the commitment covers.
    pub epochs: u32,
    /// The next epoch that has not been released yet.
    pub next_epoch: u32,
    /// Money still reserved for epochs that have not been released.
    pub reserved: i128,
    /// Set once the sponsor cancels; the rest of the reservation was released.
    pub cancelled: bool,
    /// Set once every epoch has been released.
    pub completed: bool,
    /// When the commitment was created.
    pub created_at: u64,
}

/// One entry in a sponsor's commitment ledger.
///
/// Entries are append-only and record every meaningful move of reserved
/// money: the reservation, each epoch release, a cancellation and the final
/// completion.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitmentEntry {
    pub commitment_id: u64,
    pub sponsor: Address,
    /// The epoch the entry is about; 0 for a reservation or cancellation.
    pub epoch: u32,
    pub amount: i128,
    /// Entry kind: 0 created, 1 epoch released, 2 cancelled, 3 completed.
    pub kind: u32,
    /// Ledger time the entry was written.
    pub at: u64,
}

/// Entry kinds in `CommitmentEntry.kind`. Added, never renumbered.
pub const COMMITMENT_ENTRY_CREATED: u32 = 0;
pub const COMMITMENT_ENTRY_EPOCH: u32 = 1;
pub const COMMITMENT_ENTRY_CANCELLED: u32 = 2;
pub const COMMITMENT_ENTRY_COMPLETED: u32 = 3;

/// What one sponsor matched in one epoch.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpochStats {
    /// Total matched amount in the epoch, in the settlement token's smallest
    /// unit.
    pub matched: i128,
    /// Distinct beneficiary references the sponsor matched for in the epoch.
    pub beneficiaries: u32,
}

/// One row of the leaderboard.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SponsorRank {
    /// Position, starting at 1.
    pub rank: u32,
    pub sponsor: Address,
    pub matched: i128,
    pub beneficiaries: u32,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Addresses and switches.
    Config,
    /// Address nominated by `propose_admin`, awaiting `accept_admin`.
    PendingAdmin,
    /// One sponsor's budget and rules.
    Sponsor(Address),
    /// The match a voucher received, keyed by the original voucher id.
    Match(u64),
    /// The original voucher id a matching voucher belongs to, keyed by the
    /// matching voucher id.
    OriginalOf(u64),
    /// Totals across every sponsor.
    Totals,
    /// Cumulative amount a sponsor has committed to matches.
    TotalMatched(Address),
    /// Unique beneficiary references a sponsor has matched.
    Beneficiaries(Address),
    /// Service category codes a sponsor restricts matches to.
    EligibleCategories(Address),
    /// Seconds a sponsor must wait between requesting and completing a
    /// withdrawal. Absent means no notice period.
    WithdrawNotice,
    /// A sponsor's pending withdrawal request, if any.
    WithdrawRequest(Address),
    /// A sponsor's geographic targets.
    GeoRules(Address),
    /// Length of one sponsorship epoch and the time the first one started.
    EpochConfig,
    /// Number of commitments ever created, which is also the next id.
    CommitmentCount,
    /// One commitment, by id.
    Commitment(u64),
    /// The commitment ids one sponsor holds.
    SponsorCommitments(Address),
    /// Budget a sponsor has reserved for its commitments but not yet
    /// released, so it cannot be withdrawn or matched away.
    Reserved(Address),
    /// `Reserved` summed across every sponsor.
    ReservedTotal,
    /// Number of entries in one sponsor's commitment ledger.
    CommitmentLedgerCount(Address),
    /// One entry in a sponsor's commitment ledger, by index.
    CommitmentLedger(Address, u32),
    /// One sponsor's stats for one epoch.
    EpochStats(u32, Address),
    /// Whether a sponsor has already matched a given beneficiary in an
    /// epoch, so the unique-beneficiary count never double-counts.
    EpochBeneficiary(u32, Address, BytesN<32>),
    /// The ranked sponsors for one epoch, best first.
    EpochRanking(u32),
}

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum SponsorError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    NotAuthorized = 3,
    /// The amount deposited or withdrawn was not positive.
    InvalidAmount = 4,
    /// The rules are outside what the desk will accept.
    InvalidRules = 5,
    /// The sponsor has not set any rules yet, so nothing is eligible.
    RulesNotSet = 6,
    /// The voucher does not exist in the voucher contract.
    VoucherNotFound = 7,
    /// The voucher is not `Funded`, so it cannot be matched.
    VoucherNotFunded = 8,
    /// The voucher has expired.
    VoucherExpired = 9,
    /// The voucher has already been matched.
    AlreadyMatched = 10,
    /// The sponsor tried to match a voucher it funded itself, or one this
    /// contract funded.
    SelfMatchNotAllowed = 11,
    /// The clinic is not registered in one of the sponsor's countries.
    CountryNotEligible = 12,
    /// The service is not one the sponsor matches.
    ServiceNotEligible = 13,
    /// The voucher was funded too recently to qualify.
    VoucherTooNew = 14,
    /// The voucher is worth less than the sponsor's minimum.
    VoucherTooSmall = 15,
    /// The match works out below the service price, and a voucher cannot be
    /// funded below the price of the care it pays for.
    MatchBelowPrice = 16,
    /// The sponsor's budget cannot cover this match.
    BudgetExhausted = 17,
    /// The withdrawal is larger than the sponsor's unused budget.
    WithdrawExceedsBudget = 18,
    /// The sponsor already has as many open matches as the desk allows.
    TooManyOpenMatches = 19,
    /// The desk is paused; deposits and matches are rejected.
    Paused = 20,
    /// The voucher contract refused the matching voucher.
    VoucherCallFailed = 21,
    /// The clinic is not active in the registry, so it cannot be paid.
    ProviderNotEligible = 22,
    /// The clinic has paused this service, so it cannot be funded.
    ServiceUnavailable = 23,
    /// The match works out to nothing, because the ratio is small and the
    /// voucher is small.
    MatchTooSmall = 24,
    /// A counter would have to exceed the largest amount the token can
    /// represent.
    MathOverflow = 25,
    /// The sponsor has exceeded the per-provider cap set in rules.
    CapExceeded = 26,
    /// There is no admin nomination waiting to be accepted.
    NoPendingAdmin = 27,
    /// The clinic does not operate in one of the sponsor's target regions, or
    /// it has not declared a region at all.
    RegionNotEligible = 28,
    /// The geographic targets are outside what the desk accepts, or there are
    /// more of them than it will store.
    InvalidGeoRules = 29,
    /// The epoch length is zero, or longer than the desk allows.
    InvalidEpochConfig = 30,
    /// There is no such commitment.
    CommitmentNotFound = 31,
    /// The commitment schedule is invalid: a start in the past, an end before
    /// the start, or a span outside the limits.
    InvalidSchedule = 32,
    /// The commitment is cancelled or finished, so it cannot do that.
    CommitmentNotActive = 33,
    /// The sponsor has as many commitments as one account may hold.
    TooManyCommitments = 34,
    /// A state-mutating entry point was re-entered before the outer call
    /// finished.
    ///
    /// Numbered 35 rather than the 29 it carried on the reentrancy branch:
    /// `InvalidGeoRules` took 29 on the geo branch, and error codes are never
    /// renumbered once a client has seen them.
    Reentrant = 35,
    /// The match falls outside the campaign's `starts_at`/`ends_at` window.
    CampaignNotActive = 36,
    /// The match would exceed `max_match_share_bps` of the matched voucher's
    /// own amount.
    MatchExceedsShareCap = 37,
    /// `withdraw` was called during a notice period with no live request, or
    /// `cancel_withdraw_request` with nothing to cancel.
    ///
    /// Numbered 38 rather than the 28 it carried on the withdrawal-notice
    /// branch, which `RegionNotEligible` took on the geo branch.
    NoWithdrawRequest = 38,
    /// The amount withdrawn does not match the amount requested.
    WithdrawAmountMismatch = 39,
    /// The withdrawal's notice period has not elapsed yet.
    WithdrawNoticeNotElapsed = 40,
    /// `reclaim_budget` was called on a campaign with no `ends_at`.
    NoExpiryConfigured = 41,
    /// `reclaim_budget` was called before the campaign's `ends_at`.
    CampaignNotExpired = 42,
    /// The sponsor has exceeded the per-country cap set in rules.
    CountryCapExceeded = 43,
}

/// Maps the shared helpers' failures onto this contract's error numbers, so
/// callers keep seeing the same codes they did before the helpers were shared.
impl From<sci_common::CommonError> for SponsorError {
    fn from(error: sci_common::CommonError) -> Self {
        match error {
            sci_common::CommonError::NotAuthorized => SponsorError::NotAuthorized,
            sci_common::CommonError::NoPendingAdmin => SponsorError::NoPendingAdmin,
            sci_common::CommonError::Reentrant => SponsorError::Reentrant,
        }
    }
}

#[cfg(test)]
mod error_conversion_tests {
    use super::*;

    #[test]
    fn not_authorized_maps() {
        let err: SponsorError = sci_common::CommonError::NotAuthorized.into();
        assert_eq!(err, SponsorError::NotAuthorized);
    }

    #[test]
    fn no_pending_admin_maps() {
        let err: SponsorError = sci_common::CommonError::NoPendingAdmin.into();
        assert_eq!(err, SponsorError::NoPendingAdmin);
    }

    #[test]
    fn reentrant_maps() {
        let err: SponsorError = sci_common::CommonError::Reentrant.into();
        assert_eq!(err, SponsorError::Reentrant);
    }
}

/// A sponsor's pending withdrawal request.
///
/// Recorded by `request_withdraw` and consumed by `withdraw`. The amount is
/// held so a sponsor cannot request a small withdrawal, wait out the notice
/// period and then take a larger one.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithdrawRequest {
    /// The amount the sponsor asked to withdraw.
    pub amount: i128,
    /// The ledger time from which the withdrawal may be completed.
    pub unlock_at: u64,
}
