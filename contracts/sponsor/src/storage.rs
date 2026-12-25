use sci_common as common;
use soroban_sdk::{Address, BytesN, Env, Vec};

use crate::types::{
    Commitment, CommitmentEntry, Config, DataKey, EpochConfig, EpochStats, GeoRules, MatchRecord,
    Rules, SponsorAccount, SponsorError, Totals,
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

/// One sponsor's account, or a fresh empty one for a sponsor that has not
/// used the desk yet.
pub(crate) fn read_account(env: &Env, sponsor: &Address) -> SponsorAccount {
    let key = DataKey::Sponsor(sponsor.clone());
    let account: Option<SponsorAccount> = env.storage().persistent().get(&key);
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
        eligible_service_codes: soroban_sdk::Vec::new(env),
        eligible_providers: soroban_sdk::Vec::new(env),
        starts_at: 0,
        ends_at: 0,
        cap_per_provider: 0,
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

/// Return the committed value for a given provider, if any.
pub(crate) fn committed_for_provider(account: &SponsorAccount, provider: &Address) -> i128 {
    for (p, amount) in &account.committed_per_provider {
        if p.eq(provider) {
            return amount;
        }
    }
    0
}

/// Add or update the committed value for a provider.
pub(crate) fn add_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: Address,
    amount: i128,
) {
    let vec = &mut account.committed_per_provider;
    // Remove any existing entry for this provider.
    // Soroban Vec does not support indexing or retain, so we drain and filter.
    let mut new_vec = soroban_sdk::Vec::new(env);
    for entry in vec.iter() {
        if entry.0 != provider {
            new_vec.push_back(entry.clone());
        }
    }
    *vec = new_vec;
    // Add the new entry.
    vec.push_back((provider, amount));
}

/// Subtract the committed value for a provider (reduces or removes the entry),
/// and also decreases the sponsor's total committed balance.
pub(crate) fn reduce_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: &Address,
    amount: i128,
) -> Result<(), SponsorError> {
    let vec = &mut account.committed_per_provider;
    let mut found = false;
    for _i in (0..vec.len()).rev() {
        let idx = vec.iter().position(|(p, _)| p == *provider);
        if idx.is_some() {
            // Soroban Vec does not support indexing, so we drain and rebuild.
            let mut remaining: soroban_sdk::Vec<(Address, i128)> = soroban_sdk::Vec::new(env);
            for entry in vec.iter() {
                let (p, a) = entry.clone();
                if p == *provider {
                    found = true;
                    let new_a = a.checked_sub(amount).unwrap_or(0);
                    if new_a > 0 {
                        remaining.push_back((provider.clone(), new_a));
                    }
                    // If new_a == 0, the entry is removed (not re-added)
                } else {
                    remaining.push_back(entry);
                }
            }
            *vec = remaining;
        }
    }
    if found {
        // Also decrease the total committed balance.
        account.committed = account
            .committed
            .checked_sub(amount)
            .ok_or(SponsorError::MathOverflow)?;
    }
    // If provider not found but amount > 0, still decrease total committed
    // to avoid getting stuck (defensive).
    if !found && amount > 0 {
        account.committed = account
            .committed
            .checked_sub(amount)
            .ok_or(SponsorError::MathOverflow)?;
    }
    Ok(())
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
                starts_at: 0,
                ends_at: 0,
                cap_per_provider: 0,
            },
            open_matches: Vec::new(env),
            committed_per_provider: Vec::new(env),
        }
    }

    #[test]
    fn committed_for_provider_finds_an_existing_entry() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        add_committed_for_provider(&mut account, &env, provider.clone(), 500);

        assert_eq!(committed_for_provider(&account, &provider), 500);
    }

    #[test]
    fn add_committed_for_provider_keeps_other_providers_and_updates_the_target() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider_a = Address::generate(&env);
        let provider_b = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);

        add_committed_for_provider(&mut account, &env, provider_a.clone(), 100);
        add_committed_for_provider(&mut account, &env, provider_b.clone(), 200);
        // Updating provider_a must leave provider_b's entry untouched.
        add_committed_for_provider(&mut account, &env, provider_a.clone(), 150);

        assert_eq!(committed_for_provider(&account, &provider_a), 150);
        assert_eq!(committed_for_provider(&account, &provider_b), 200);
        assert_eq!(account.committed_per_provider.len(), 2);
    }

    #[test]
    fn reduce_committed_for_provider_removes_a_fully_reduced_entry() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 300;
        add_committed_for_provider(&mut account, &env, provider.clone(), 300);

        reduce_committed_for_provider(&mut account, &env, &provider, 300).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 0);
        assert_eq!(account.committed_per_provider.len(), 0);
        assert_eq!(account.committed, 0);
    }

    #[test]
    fn reduce_committed_for_provider_leaves_a_partially_reduced_entry() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 300;
        add_committed_for_provider(&mut account, &env, provider.clone(), 300);

        reduce_committed_for_provider(&mut account, &env, &provider, 100).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 200);
        assert_eq!(account.committed, 200);
    }

    #[test]
    fn reduce_committed_for_provider_still_lowers_the_total_when_the_provider_is_unknown() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 500;
        // No per-provider entry exists for `provider` at all.

        reduce_committed_for_provider(&mut account, &env, &provider, 100).unwrap();

        assert_eq!(account.committed, 400);
        assert_eq!(account.committed_per_provider.len(), 0);
    }

    #[test]
    fn reduce_committed_for_provider_rejects_overflow() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = i128::MIN;
        add_committed_for_provider(&mut account, &env, provider.clone(), 10);

        let err = reduce_committed_for_provider(&mut account, &env, &provider, 1)
            .err()
            .unwrap();
        assert_eq!(err, SponsorError::MathOverflow);
    }

    #[test]
    fn reduce_committed_for_provider_unknown_provider_rejects_overflow() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = i128::MIN;

        let err = reduce_committed_for_provider(&mut account, &env, &provider, 1)
            .err()
            .unwrap();
        assert_eq!(err, SponsorError::MathOverflow);
    }
}
