use sci_common as common;
use soroban_sdk::{contracttype, Address, BytesN, Env, String, TryFromVal, Val, Vec};

use crate::types::{
    Commitment, CommitmentEntry, Config, DataKey, EpochConfig, EpochStats, GeoRules, MatchRecord,
    Rules, SponsorAccount, SponsorError, Totals, WithdrawRequest,
};

pub(crate) fn extend_instance(env: &Env) {
    common::extend_instance(env);
}

pub(crate) fn has_config(env: &Env) -> bool {
    env.storage().instance().has(&DataKey::Config)
}

pub(crate) fn read_config(env: &Env) -> Result<Config, SponsorError> {
    env.storage()
        .instance()
        .get(&DataKey::Config)
        .ok_or(SponsorError::NotInitialized)
}

pub(crate) fn write_config(env: &Env, config: &Config) {
    env.storage().instance().set(&DataKey::Config, config);
}

/// `Rules` before `eligible_providers` was appended, kept so an account
/// written by an older deployment still decodes. It migrates to the current
/// layout on the next write, with no provider restriction.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
struct OldRules {
    match_bps: u32,
    cap_per_voucher: i128,
    min_voucher_amount: i128,
    min_voucher_age_secs: u64,
    eligible_countries: Vec<String>,
    eligible_service_codes: Vec<u32>,
    starts_at: u64,
    ends_at: u64,
    cap_per_provider: i128,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
struct OldSponsorAccount {
    sponsor: Address,
    deposited: i128,
    committed: i128,
    refunded: i128,
    withdrawn: i128,
    rules: OldRules,
    open_matches: Vec<crate::types::OpenMatch>,
    committed_per_provider: Vec<(Address, i128)>,
}

impl OldSponsorAccount {
    fn into_current(self, env: &Env) -> SponsorAccount {
        SponsorAccount {
            sponsor: self.sponsor,
            deposited: self.deposited,
            committed: self.committed,
            refunded: self.refunded,
            withdrawn: self.withdrawn,
            rules: Rules {
                match_bps: self.rules.match_bps,
                cap_per_voucher: self.rules.cap_per_voucher,
                min_voucher_amount: self.rules.min_voucher_amount,
                min_voucher_age_secs: self.rules.min_voucher_age_secs,
                eligible_countries: self.rules.eligible_countries,
                eligible_service_codes: self.rules.eligible_service_codes,
                // `OldRules` predates both caps, so an account written by an
                // older deployment migrates with neither in force.
                cap_per_country: 0,
                max_match_share_bps: 0,
                starts_at: self.rules.starts_at,
                ends_at: self.rules.ends_at,
                cap_per_provider: self.rules.cap_per_provider,
                eligible_providers: Vec::new(env),
            },
            open_matches: self.open_matches,
            committed_per_provider: self.committed_per_provider,
            // `OldSponsorAccount` predates the per-country cap, so nothing is
            // counted against it until the next match writes one.
            committed_per_country: Vec::new(env),
        }
    }
}

/// One sponsor's account, or a fresh empty one for a sponsor that has not
/// used the desk yet.
pub(crate) fn read_account(env: &Env, sponsor: &Address) -> SponsorAccount {
    let key = DataKey::Sponsor(sponsor.clone());
    let raw: Option<Val> = env.storage().persistent().get(&key);
    let account = raw.and_then(|raw| {
        SponsorAccount::try_from_val(env, &raw).ok().or_else(|| {
            OldSponsorAccount::try_from_val(env, &raw)
                .ok()
                .map(|old| old.into_current(env))
        })
    });
    match account {
        Some(account) => {
            common::extend_persistent(env, &key);
            account
        }
        None => SponsorAccount {
            sponsor: sponsor.clone(),
            deposited: 0,
            committed: 0,
            refunded: 0,
            withdrawn: 0,
            rules: empty_rules(env),
            open_matches: soroban_sdk::Vec::new(env),
            committed_per_provider: soroban_sdk::Vec::new(env),
            committed_per_country: soroban_sdk::Vec::new(env),
        },
    }
}

/// The rules of a sponsor that has not set any.
pub(crate) fn empty_rules(env: &Env) -> Rules {
    Rules {
        match_bps: 0,
        cap_per_voucher: 0,
        min_voucher_amount: 0,
        min_voucher_age_secs: 0,
        eligible_countries: soroban_sdk::Vec::new(env),
        eligible_providers: soroban_sdk::Vec::new(env),
        eligible_service_codes: soroban_sdk::Vec::new(env),
        max_match_share_bps: 0,

        starts_at: 0,
        ends_at: 0,
        cap_per_provider: 0,
        cap_per_country: 0,
    }
}

pub(crate) fn write_account(env: &Env, account: &SponsorAccount) {
    let key = DataKey::Sponsor(account.sponsor.clone());
    env.storage().persistent().set(&key, account);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

/// The match a voucher received, if any.
pub(crate) fn read_match(env: &Env, original_voucher_id: u64) -> Option<MatchRecord> {
    let key = DataKey::Match(original_voucher_id);
    let record: Option<MatchRecord> = env.storage().persistent().get(&key);
    if record.is_some() {
        common::extend_persistent(env, &key);
    }
    record
}

pub(crate) fn write_match(env: &Env, record: &MatchRecord) {
    let key = DataKey::Match(record.original_voucher_id);
    env.storage().persistent().set(&key, record);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

/// The original voucher a matching voucher belongs to, if any.
pub(crate) fn read_original_of(env: &Env, matched_voucher_id: u64) -> Option<u64> {
    let key = DataKey::OriginalOf(matched_voucher_id);
    let original: Option<u64> = env.storage().persistent().get(&key);
    if original.is_some() {
        common::extend_persistent(env, &key);
    }
    original
}

pub(crate) fn write_original_of(env: &Env, matched_voucher_id: u64, original_voucher_id: u64) {
    let key = DataKey::OriginalOf(matched_voucher_id);
    env.storage().persistent().set(&key, &original_voucher_id);
    common::extend_persistent(env, &key);
}

/// The desk's totals across every sponsor.
pub(crate) fn read_totals(env: &Env) -> Totals {
    env.storage()
        .instance()
        .get(&DataKey::Totals)
        .unwrap_or(Totals {
            deposited: 0,
            committed: 0,
            refunded: 0,
            withdrawn: 0,
        })
}

pub(crate) fn write_totals(env: &Env, totals: &Totals) {
    env.storage().instance().set(&DataKey::Totals, totals);
    extend_instance(env);
}

/// Seconds a sponsor must wait between requesting and completing a withdrawal.
pub(crate) fn read_withdraw_notice(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::WithdrawNotice)
        .unwrap_or(0)
}

pub(crate) fn write_withdraw_notice(env: &Env, seconds: u64) {
    env.storage()
        .instance()
        .set(&DataKey::WithdrawNotice, &seconds);
    extend_instance(env);
}

pub(crate) fn read_withdraw_request(env: &Env, sponsor: &Address) -> Option<WithdrawRequest> {
    let key = DataKey::WithdrawRequest(sponsor.clone());
    let request: Option<WithdrawRequest> = env.storage().persistent().get(&key);
    if request.is_some() {
        common::extend_persistent(env, &key);
    }
    request
}

pub(crate) fn write_withdraw_request(
    env: &Env,
    sponsor: &Address,
    request: Option<&WithdrawRequest>,
) {
    let key = DataKey::WithdrawRequest(sponsor.clone());
    match request {
        Some(request) => {
            env.storage().persistent().set(&key, request);
            common::extend_persistent(env, &key);
        }
        None => env.storage().persistent().remove(&key),
    }
}

/// Return the committed value for a given provider, if any.
pub(crate) fn committed_for_provider(account: &SponsorAccount, provider: &Address) -> i128 {
    for (p, amount) in &account.committed_per_provider {
        if p.eq(provider) {
            return amount;
        }
    }
    0
}

/// Return the committed value for a given country, if any.
pub(crate) fn committed_for_country(account: &SponsorAccount, country: &String) -> i128 {
    for (c, amount) in &account.committed_per_country {
        if c.eq(country) {
            return amount;
        }
    }
    0
}

/// Add to the committed value for a country.
pub(crate) fn add_committed_for_country(
    account: &mut SponsorAccount,
    env: &Env,
    country: String,
    amount: i128,
) -> Result<(), SponsorError> {
    let current = committed_for_country(account, &country);
    let updated = current
        .checked_add(amount)
        .ok_or(SponsorError::MathOverflow)?;
    let mut new_vec = soroban_sdk::Vec::new(env);
    let mut replaced = false;
    for entry in account.committed_per_country.iter() {
        if entry.0 == country {
            if !replaced {
                new_vec.push_back((country.clone(), updated));
                replaced = true;
            }
        } else {
            new_vec.push_back(entry);
        }
    }
    if !replaced {
        new_vec.push_back((country, updated));
    }
    account.committed_per_country = new_vec;
    Ok(())
}

/// Reduce the committed value for a country, clamping at zero and dropping
/// the entry once nothing is left.
pub(crate) fn reduce_committed_for_country(
    account: &mut SponsorAccount,
    env: &Env,
    country: &String,
    amount: i128,
) -> Result<(), SponsorError> {
    let current = committed_for_country(account, country);
    let updated = current.checked_sub(amount).unwrap_or(0).max(0);
    let mut new_vec = soroban_sdk::Vec::new(env);
    let mut replaced = false;
    for entry in account.committed_per_country.iter() {
        if entry.0 == *country {
            if !replaced {
                if updated > 0 {
                    new_vec.push_back((country.clone(), updated));
                }
                replaced = true;
            }
        } else {
            new_vec.push_back(entry);
        }
    }
    account.committed_per_country = new_vec;
    Ok(())
}

/// Add to the committed value for a provider.
pub(crate) fn add_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: Address,
    amount: i128,
) -> Result<(), SponsorError> {
    let current = committed_for_provider(account, &provider);
    let updated = current
        .checked_add(amount)
        .ok_or(SponsorError::MathOverflow)?;
    let mut new_vec = soroban_sdk::Vec::new(env);
    let mut replaced = false;
    for entry in account.committed_per_provider.iter() {
        if entry.0 == provider {
            if !replaced {
                new_vec.push_back((provider.clone(), updated));
                replaced = true;
            }
        } else {
            new_vec.push_back(entry);
        }
    }
    if !replaced {
        new_vec.push_back((provider, updated));
    }
    account.committed_per_provider = new_vec;
    Ok(())
}

/// Subtract from the per-provider committed value, removing the entry when it
/// reaches zero. The sponsor's cumulative committed total is left unchanged:
/// refunded matches remain counted in `committed` and are recorded in
/// `refunded`.
pub(crate) fn reduce_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: &Address,
    amount: i128,
) -> Result<(), SponsorError> {
    let current = committed_for_provider(account, provider);
    let reduced = current.checked_sub(amount).unwrap_or(0);
    let updated = if reduced > 0 { reduced } else { 0 };
    let mut new_vec = soroban_sdk::Vec::new(env);
    let mut replaced = false;
    for entry in account.committed_per_provider.iter() {
        if entry.0 == *provider {
            if !replaced {
                if updated > 0 {
                    new_vec.push_back((provider.clone(), updated));
                }
                replaced = true;
            }
        } else {
            new_vec.push_back(entry);
        }
    }
    account.committed_per_provider = new_vec;
    Ok(())
}

/// Cumulative amount this sponsor has committed to matches.
pub(crate) fn read_total_matched(env: &Env, sponsor: &Address) -> i128 {
    let key = DataKey::TotalMatched(sponsor.clone());
    let total: Option<i128> = env.storage().persistent().get(&key);
    if total.is_some() {
        common::extend_persistent(env, &key);
    }
    total.unwrap_or(0)
}

pub(crate) fn write_total_matched(env: &Env, sponsor: &Address, total: i128) {
    let key = DataKey::TotalMatched(sponsor.clone());
    env.storage().persistent().set(&key, &total);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

/// Distinct beneficiary references this sponsor has matched.
pub(crate) fn read_beneficiaries(env: &Env, sponsor: &Address) -> soroban_sdk::Vec<BytesN<32>> {
    let key = DataKey::Beneficiaries(sponsor.clone());
    let refs: Option<soroban_sdk::Vec<BytesN<32>>> = env.storage().persistent().get(&key);
    match refs {
        Some(refs) => {
            common::extend_persistent(env, &key);
            refs
        }
        None => soroban_sdk::Vec::new(env),
    }
}

pub(crate) fn write_beneficiaries(
    env: &Env,
    sponsor: &Address,
    beneficiaries: &soroban_sdk::Vec<BytesN<32>>,
) {
    let key = DataKey::Beneficiaries(sponsor.clone());
    env.storage().persistent().set(&key, beneficiaries);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

/// Service category codes a sponsor restricts matches to; empty means any.
pub(crate) fn read_eligible_categories(env: &Env, sponsor: &Address) -> soroban_sdk::Vec<u32> {
    let key = DataKey::EligibleCategories(sponsor.clone());
    let categories: Option<soroban_sdk::Vec<u32>> = env.storage().persistent().get(&key);
    match categories {
        Some(categories) => {
            common::extend_persistent(env, &key);
            categories
        }
        None => soroban_sdk::Vec::new(env),
    }
}

pub(crate) fn write_eligible_categories(
    env: &Env,
    sponsor: &Address,
    categories: &soroban_sdk::Vec<u32>,
) {
    let key = DataKey::EligibleCategories(sponsor.clone());
    env.storage().persistent().set(&key, categories);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

/// A sponsor's unused budget: what is still theirs to match with or to
/// withdraw.
///
/// `deposited - committed + refunded - withdrawn - reserved`. A refunded match
/// is money that came back, so it is available again; a settled one is money
/// that became care, so it is not. Reserved commitment funds are set aside:
/// they are still the sponsor's, but they cannot be matched or withdrawn until
/// the epoch that releases them, so a commitment can never be paid twice.
pub(crate) fn available_of(env: &Env, account: &SponsorAccount) -> Result<i128, SponsorError> {
    let committed = account
        .deposited
        .checked_sub(account.committed)
        .ok_or(SponsorError::MathOverflow)?;
    let refunded = committed
        .checked_add(account.refunded)
        .ok_or(SponsorError::MathOverflow)?;
    let withdrawn = refunded
        .checked_sub(account.withdrawn)
        .ok_or(SponsorError::MathOverflow)?;
    withdrawn
        .checked_sub(read_reserved(env, &account.sponsor))
        .ok_or(SponsorError::MathOverflow)
}

// ----- geographic targeting -----

/// A sponsor's geographic targeting, or none when it never set any.
pub(crate) fn read_geo_rules(env: &Env, sponsor: &Address) -> Option<GeoRules> {
    let key = DataKey::GeoRules(sponsor.clone());
    let rules: Option<GeoRules> = env.storage().persistent().get(&key);
    if rules.is_some() {
        common::extend_persistent(env, &key);
    }
    rules
}

pub(crate) fn write_geo_rules(env: &Env, sponsor: &Address, rules: &GeoRules) {
    let key = DataKey::GeoRules(sponsor.clone());
    env.storage().persistent().set(&key, rules);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

// ----- epochs -----

/// The epoch length and start. Absent means seven-day epochs beginning at
/// ledger time zero.
pub(crate) fn read_epoch_config(env: &Env) -> EpochConfig {
    env.storage()
        .instance()
        .get(&DataKey::EpochConfig)
        .unwrap_or(EpochConfig {
            epoch_secs: crate::DEFAULT_EPOCH_SECS,
            epoch_start: 0,
        })
}

pub(crate) fn write_epoch_config(env: &Env, config: &EpochConfig) {
    env.storage().instance().set(&DataKey::EpochConfig, config);
    extend_instance(env);
}

// ----- recurring commitments -----

pub(crate) fn read_commitment_count(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::CommitmentCount)
        .unwrap_or(0)
}

pub(crate) fn write_commitment_count(env: &Env, count: u64) {
    env.storage()
        .instance()
        .set(&DataKey::CommitmentCount, &count);
    extend_instance(env);
}

pub(crate) fn read_commitment(env: &Env, id: u64) -> Option<Commitment> {
    let key = DataKey::Commitment(id);
    let commitment: Option<Commitment> = env.storage().persistent().get(&key);
    if commitment.is_some() {
        common::extend_persistent(env, &key);
    }
    commitment
}

pub(crate) fn write_commitment(env: &Env, commitment: &Commitment) {
    let key = DataKey::Commitment(commitment.id);
    env.storage().persistent().set(&key, commitment);
    common::extend_persistent(env, &key);
    extend_instance(env);
}

/// The commitment ids a sponsor created, in creation order.
pub(crate) fn read_sponsor_commitments(env: &Env, sponsor: &Address) -> Vec<u64> {
    let key = DataKey::SponsorCommitments(sponsor.clone());
    match env.storage().persistent().get::<_, Vec<u64>>(&key) {
        Some(ids) => {
            common::extend_persistent(env, &key);
            ids
        }
        None => Vec::new(env),
    }
}

pub(crate) fn write_sponsor_commitments(env: &Env, sponsor: &Address, ids: &Vec<u64>) {
    let key = DataKey::SponsorCommitments(sponsor.clone());
    env.storage().persistent().set(&key, ids);
    common::extend_persistent(env, &key);
}

/// Money set aside for one sponsor's commitments.
pub(crate) fn read_reserved(env: &Env, sponsor: &Address) -> i128 {
    let key = DataKey::Reserved(sponsor.clone());
    match env.storage().persistent().get::<_, i128>(&key) {
        Some(amount) => {
            common::extend_persistent(env, &key);
            amount
        }
        None => 0,
    }
}

pub(crate) fn write_reserved(env: &Env, sponsor: &Address, amount: i128) {
    let key = DataKey::Reserved(sponsor.clone());
    env.storage().persistent().set(&key, &amount);
    common::extend_persistent(env, &key);
}

/// Money set aside for every sponsor's commitments together.
pub(crate) fn read_reserved_total(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&DataKey::ReservedTotal)
        .unwrap_or(0)
}

pub(crate) fn write_reserved_total(env: &Env, amount: i128) {
    env.storage()
        .instance()
        .set(&DataKey::ReservedTotal, &amount);
    extend_instance(env);
}

/// Appends one entry to a sponsor's commitment ledger and extends its TTL.
pub(crate) fn append_ledger(
    env: &Env,
    sponsor: &Address,
    entry: &CommitmentEntry,
) -> Result<u32, SponsorError> {
    let count_key = DataKey::CommitmentLedgerCount(sponsor.clone());
    let count: u32 = env.storage().persistent().get(&count_key).unwrap_or(0);
    let next = count.checked_add(1).ok_or(SponsorError::MathOverflow)?;
    let entry_key = DataKey::CommitmentLedger(sponsor.clone(), count);
    env.storage().persistent().set(&entry_key, entry);
    common::extend_persistent(env, &entry_key);
    env.storage().persistent().set(&count_key, &next);
    common::extend_persistent(env, &count_key);
    Ok(next)
}

/// How many ledger entries a sponsor has.
pub(crate) fn read_ledger_count(env: &Env, sponsor: &Address) -> u32 {
    let key = DataKey::CommitmentLedgerCount(sponsor.clone());
    match env.storage().persistent().get::<_, u32>(&key) {
        Some(count) => {
            common::extend_persistent(env, &key);
            count
        }
        None => 0,
    }
}

pub(crate) fn read_ledger_entry(
    env: &Env,
    sponsor: &Address,
    index: u32,
) -> Option<CommitmentEntry> {
    let key = DataKey::CommitmentLedger(sponsor.clone(), index);
    let entry: Option<CommitmentEntry> = env.storage().persistent().get(&key);
    if entry.is_some() {
        common::extend_persistent(env, &key);
    }
    entry
}

// ----- leaderboard -----

/// One sponsor's stats for one epoch; all zero when nothing was matched.
pub(crate) fn read_epoch_stats(env: &Env, epoch: u32, sponsor: &Address) -> EpochStats {
    let key = DataKey::EpochStats(epoch, sponsor.clone());
    match env.storage().persistent().get::<_, EpochStats>(&key) {
        Some(stats) => {
            common::extend_persistent(env, &key);
            stats
        }
        None => EpochStats {
            matched: 0,
            beneficiaries: 0,
        },
    }
}

pub(crate) fn write_epoch_stats(env: &Env, epoch: u32, sponsor: &Address, stats: &EpochStats) {
    let key = DataKey::EpochStats(epoch, sponsor.clone());
    env.storage().persistent().set(&key, stats);
    common::extend_persistent(env, &key);
}

/// Whether this beneficiary has already been counted for this sponsor in this
/// epoch. Counting on the first sighting keeps one patient with five vouchers
/// from counting as five beneficiaries.
pub(crate) fn read_epoch_beneficiary(
    env: &Env,
    epoch: u32,
    sponsor: &Address,
    beneficiary: &BytesN<32>,
) -> bool {
    let key = DataKey::EpochBeneficiary(epoch, sponsor.clone(), beneficiary.clone());
    match env.storage().persistent().get::<_, bool>(&key) {
        Some(seen) => {
            common::extend_persistent(env, &key);
            seen
        }
        None => false,
    }
}

pub(crate) fn write_epoch_beneficiary(
    env: &Env,
    epoch: u32,
    sponsor: &Address,
    beneficiary: &BytesN<32>,
) {
    let key = DataKey::EpochBeneficiary(epoch, sponsor.clone(), beneficiary.clone());
    env.storage().persistent().set(&key, &true);
    common::extend_persistent(env, &key);
}

/// The ranked sponsors for one epoch, best first.
pub(crate) fn read_epoch_ranking(env: &Env, epoch: u32) -> Vec<Address> {
    let key = DataKey::EpochRanking(epoch);
    match env.storage().persistent().get::<_, Vec<Address>>(&key) {
        Some(ranking) => {
            common::extend_persistent(env, &key);
            ranking
        }
        None => Vec::new(env),
    }
}

pub(crate) fn write_epoch_ranking(env: &Env, epoch: u32, ranking: &Vec<Address>) {
    let key = DataKey::EpochRanking(epoch);
    env.storage().persistent().set(&key, ranking);
    common::extend_persistent(env, &key);
}

/// A sponsor's budget, and the desk's totals, moved together.
///
/// Every path that moves money updates both, so the solvency view and the
/// per-sponsor view always agree.
pub(crate) fn record_movement(
    account: &mut SponsorAccount,
    totals: &mut Totals,
    deposited: i128,
    committed: i128,
    refunded: i128,
    withdrawn: i128,
) -> Result<(), SponsorError> {
    account.deposited = account
        .deposited
        .checked_add(deposited)
        .ok_or(SponsorError::MathOverflow)?;
    account.committed = account
        .committed
        .checked_add(committed)
        .ok_or(SponsorError::MathOverflow)?;
    account.refunded = account
        .refunded
        .checked_add(refunded)
        .ok_or(SponsorError::MathOverflow)?;
    account.withdrawn = account
        .withdrawn
        .checked_add(withdrawn)
        .ok_or(SponsorError::MathOverflow)?;

    totals.deposited = totals
        .deposited
        .checked_add(deposited)
        .ok_or(SponsorError::MathOverflow)?;
    totals.committed = totals
        .committed
        .checked_add(committed)
        .ok_or(SponsorError::MathOverflow)?;
    totals.refunded = totals
        .refunded
        .checked_add(refunded)
        .ok_or(SponsorError::MathOverflow)?;
    totals.withdrawn = totals
        .withdrawn
        .checked_add(withdrawn)
        .ok_or(SponsorError::MathOverflow)?;
    Ok(())
}

#[cfg(test)]
mod per_provider_cap_coverage {
    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::Vec;

    fn blank_account(env: &Env, sponsor: Address) -> SponsorAccount {
        SponsorAccount {
            sponsor,
            deposited: 0,
            committed: 0,
            refunded: 0,
            withdrawn: 0,
            rules: Rules {
                match_bps: 0,
                cap_per_voucher: 0,
                min_voucher_amount: 0,
                min_voucher_age_secs: 0,
                eligible_countries: Vec::new(env),
                eligible_service_codes: Vec::new(env),
                eligible_providers: Vec::new(env),
                max_match_share_bps: 0,
                starts_at: 0,
                ends_at: 0,
                cap_per_provider: 0,
                cap_per_country: 0,
            },
            open_matches: Vec::new(env),
            committed_per_provider: Vec::new(env),
            committed_per_country: Vec::new(env),
        }
    }

    #[test]
    fn committed_for_provider_finds_an_existing_entry() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        add_committed_for_provider(&mut account, &env, provider.clone(), 500).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 500);
    }

    #[test]
    fn add_committed_for_provider_accumulates_for_the_target_and_keeps_others() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider_a = Address::generate(&env);
        let provider_b = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);

        add_committed_for_provider(&mut account, &env, provider_a.clone(), 100).unwrap();
        add_committed_for_provider(&mut account, &env, provider_b.clone(), 200).unwrap();
        add_committed_for_provider(&mut account, &env, provider_a.clone(), 150).unwrap();

        assert_eq!(committed_for_provider(&account, &provider_a), 250);
        assert_eq!(committed_for_provider(&account, &provider_b), 200);
        assert_eq!(account.committed_per_provider.len(), 2);
    }

    #[test]
    fn reduce_committed_for_provider_removes_a_fully_reduced_entry_and_keeps_the_total() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 300;
        add_committed_for_provider(&mut account, &env, provider.clone(), 300).unwrap();

        reduce_committed_for_provider(&mut account, &env, &provider, 300).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 0);
        assert_eq!(account.committed_per_provider.len(), 0);
        assert_eq!(account.committed, 300);
    }

    #[test]
    fn reduce_committed_for_provider_leaves_a_partially_reduced_entry_and_keeps_the_total() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 300;
        add_committed_for_provider(&mut account, &env, provider.clone(), 300).unwrap();

        reduce_committed_for_provider(&mut account, &env, &provider, 100).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 200);
        assert_eq!(account.committed, 300);
    }

    #[test]
    fn reduce_committed_for_provider_ignores_an_unknown_provider_and_keeps_the_total() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 500;

        reduce_committed_for_provider(&mut account, &env, &provider, 100).unwrap();

        assert_eq!(account.committed, 500);
        assert_eq!(account.committed_per_provider.len(), 0);
    }

    #[test]
    fn add_committed_for_provider_rejects_overflow() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        add_committed_for_provider(&mut account, &env, provider.clone(), i128::MAX).unwrap();

        let err = add_committed_for_provider(&mut account, &env, provider.clone(), 1)
            .err()
            .unwrap();
        assert_eq!(err, SponsorError::MathOverflow);
        assert_eq!(committed_for_provider(&account, &provider), i128::MAX);
    }

    #[test]
    fn reduce_committed_for_provider_clamps_at_zero() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 10;
        add_committed_for_provider(&mut account, &env, provider.clone(), 10).unwrap();

        reduce_committed_for_provider(&mut account, &env, &provider, 100).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 0);
        assert_eq!(account.committed_per_provider.len(), 0);
        assert_eq!(account.committed, 10);
    }
}

#[cfg(test)]
mod legacy_account_layout {
    use super::*;
    use crate::SponsorDesk;
    use soroban_sdk::testutils::Address as _;

    #[test]
    fn an_account_written_before_the_provider_and_country_caps_still_reads() {
        let env = Env::default();
        let id = env.register(SponsorDesk, ());
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let old = OldSponsorAccount {
            sponsor: sponsor.clone(),
            deposited: 1_000,
            committed: 300,
            refunded: 50,
            withdrawn: 25,
            rules: OldRules {
                match_bps: 5_000,
                cap_per_voucher: 200,
                min_voucher_amount: 10,
                min_voucher_age_secs: 60,
                eligible_countries: Vec::from_array(&env, [String::from_str(&env, "NG")]),
                eligible_service_codes: Vec::from_array(&env, [101u32]),
                starts_at: 1,
                ends_at: 2,
                cap_per_provider: 400,
            },
            open_matches: Vec::new(&env),
            committed_per_provider: Vec::from_array(&env, [(provider.clone(), 300i128)]),
        };

        env.as_contract(&id, || {
            env.storage()
                .persistent()
                .set(&DataKey::Sponsor(sponsor.clone()), &old);
            let account = read_account(&env, &sponsor);

            assert_eq!(account.sponsor, sponsor);
            assert_eq!(
                (
                    account.deposited,
                    account.committed,
                    account.refunded,
                    account.withdrawn
                ),
                (1_000, 300, 50, 25)
            );
            assert_eq!(account.rules.match_bps, 5_000);
            assert_eq!(account.rules.cap_per_voucher, 200);
            assert_eq!(account.rules.cap_per_provider, 400);
            assert_eq!(account.rules.eligible_service_codes.len(), 1);
            assert_eq!(account.rules.eligible_countries.len(), 1);
            // Caps that did not exist when it was written migrate as off.
            assert_eq!(account.rules.cap_per_country, 0);
            assert_eq!(account.rules.max_match_share_bps, 0);
            assert_eq!(account.rules.eligible_providers.len(), 0);
            assert_eq!(account.committed_per_provider.len(), 1);
            assert_eq!(account.committed_per_country.len(), 0);
        });
    }

    #[test]
    fn an_unknown_sponsor_reads_as_an_empty_account() {
        let env = Env::default();
        let id = env.register(SponsorDesk, ());
        let sponsor = Address::generate(&env);
        env.as_contract(&id, || {
            let account = read_account(&env, &sponsor);
            assert_eq!(account.sponsor, sponsor);
            assert_eq!(account.deposited, 0);
            assert_eq!(account.open_matches.len(), 0);
        });
    }
}
