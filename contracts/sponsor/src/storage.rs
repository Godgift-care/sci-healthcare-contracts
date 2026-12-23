use sci_common as common;
use soroban_sdk::{Address, Env, String};

use crate::types::{Config, DataKey, MatchRecord, Rules, SponsorAccount, SponsorError, Totals};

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
        eligible_service_codes: soroban_sdk::Vec::new(env),
        eligible_providers: soroban_sdk::Vec::new(env),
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

/// Subtract the committed value for a provider (reduces or removes the
/// entry). The sponsor's lifetime `committed` counter is not touched: a
/// refunded match stays counted in `committed` and comes back through
/// `refunded`, exactly as `available_of` expects.
pub(crate) fn reduce_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: &Address,
    amount: i128,
) -> Result<(), SponsorError> {
    let vec = &mut account.committed_per_provider;
    let mut remaining: soroban_sdk::Vec<(Address, i128)> = soroban_sdk::Vec::new(env);
    for entry in vec.iter() {
        let (p, a) = entry.clone();
        if p == *provider {
            let new_a = a.checked_sub(amount).ok_or(SponsorError::MathOverflow)?;
            if new_a > 0 {
                remaining.push_back((provider.clone(), new_a));
            }
        } else {
            remaining.push_back(entry);
        }
    }
    *vec = remaining;
    Ok(())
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

/// Add or update the committed value for a country.
pub(crate) fn add_committed_for_country(
    account: &mut SponsorAccount,
    env: &Env,
    country: String,
    amount: i128,
) {
    let mut new_vec = soroban_sdk::Vec::new(env);
    for entry in account.committed_per_country.iter() {
        if entry.0 != country {
            new_vec.push_back(entry);
        }
    }
    account.committed_per_country = new_vec;
    account.committed_per_country.push_back((country, amount));
}

/// Subtract the committed value for a country (reduces or removes the entry).
pub(crate) fn reduce_committed_for_country(
    account: &mut SponsorAccount,
    env: &Env,
    country: &String,
    amount: i128,
) -> Result<(), SponsorError> {
    let mut remaining: soroban_sdk::Vec<(String, i128)> = soroban_sdk::Vec::new(env);
    for entry in account.committed_per_country.iter() {
        let (c, a) = entry.clone();
        if c == *country {
            let new_a = a.checked_sub(amount).ok_or(SponsorError::MathOverflow)?;
            if new_a > 0 {
                remaining.push_back((country.clone(), new_a));
            }
        } else {
            remaining.push_back(entry);
        }
    }
    account.committed_per_country = remaining;
    Ok(())
}

/// A sponsor's unused budget: what is still theirs to match with or to
/// withdraw.
///
/// `deposited - committed + refunded - withdrawn`. A refunded match is money
/// that came back, so it is available again; a settled one is money that
/// became care, so it is not.
pub(crate) fn available_of(account: &SponsorAccount) -> Result<i128, SponsorError> {
    let committed = account
        .deposited
        .checked_sub(account.committed)
        .ok_or(SponsorError::MathOverflow)?;
    let refunded = committed
        .checked_add(account.refunded)
        .ok_or(SponsorError::MathOverflow)?;
    refunded
        .checked_sub(account.withdrawn)
        .ok_or(SponsorError::MathOverflow)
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
        // Lifetime committed is unchanged; the refund comes back via refunded.
        assert_eq!(account.committed, 300);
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
        assert_eq!(account.committed, 300);
    }

    #[test]
    fn reduce_committed_for_provider_ignores_an_unknown_provider() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 500;
        // No per-provider entry exists for `provider` at all.

        reduce_committed_for_provider(&mut account, &env, &provider, 100).unwrap();

        assert_eq!(account.committed, 500);
        assert_eq!(account.committed_per_provider.len(), 0);
    }

    #[test]
    fn reduce_committed_for_provider_rejects_overflow() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        add_committed_for_provider(&mut account, &env, provider.clone(), i128::MIN);

        let err = reduce_committed_for_provider(&mut account, &env, &provider, 1)
            .err()
            .unwrap();
        assert_eq!(err, SponsorError::MathOverflow);
    }

    #[test]
    fn country_committed_helpers_add_reduce_and_default_to_zero() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        let ng = String::from_str(&env, "NG");
        let ke = String::from_str(&env, "KE");

        assert_eq!(committed_for_country(&account, &ng), 0);
        add_committed_for_country(&mut account, &env, ng.clone(), 100);
        add_committed_for_country(&mut account, &env, ke.clone(), 50);
        add_committed_for_country(&mut account, &env, ng.clone(), 150);
        assert_eq!(committed_for_country(&account, &ng), 150);
        assert_eq!(committed_for_country(&account, &ke), 50);

        reduce_committed_for_country(&mut account, &env, &ng, 100).unwrap();
        assert_eq!(committed_for_country(&account, &ng), 50);
        reduce_committed_for_country(&mut account, &env, &ke, 50).unwrap();
        assert_eq!(committed_for_country(&account, &ke), 0);
        assert_eq!(account.committed_per_country.len(), 1);

        add_committed_for_country(&mut account, &env, ng.clone(), i128::MIN);
        let err = reduce_committed_for_country(&mut account, &env, &ng, 1)
            .err()
            .unwrap();
        assert_eq!(err, SponsorError::MathOverflow);
    }
}
