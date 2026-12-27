use sci_common as common;
use soroban_sdk::{contracttype, Address, Env, String, TryFromVal, Val, Vec};

use crate::types::{
    Config, DataKey, MatchRecord, Rules, SponsorAccount, SponsorError, Totals, WithdrawRequest,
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
                starts_at: self.rules.starts_at,
                ends_at: self.rules.ends_at,
                cap_per_provider: self.rules.cap_per_provider,
                eligible_providers: Vec::new(env),
            },
            open_matches: self.open_matches,
            committed_per_provider: self.committed_per_provider,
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

        starts_at: 0,
        ends_at: 0,
        cap_per_provider: 0,
        eligible_providers: soroban_sdk::Vec::new(env),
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

/// Adds to the committed value tracked for one provider.
pub(crate) fn add_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: Address,
    amount: i128,
) -> Result<(), SponsorError> {
    let current = committed_for_provider(account, &provider);
    let next = current
        .checked_add(amount)
        .ok_or(SponsorError::MathOverflow)?;
    let mut rebuilt: soroban_sdk::Vec<(Address, i128)> = soroban_sdk::Vec::new(env);
    for entry in account.committed_per_provider.iter() {
        if entry.0 != provider {
            rebuilt.push_back(entry.clone());
        }
    }
    rebuilt.push_back((provider, next));
    account.committed_per_provider = rebuilt;
    Ok(())
}

/// Subtracts from the committed value tracked for one provider, removing the
/// entry at zero. The sponsor's total `committed` is untouched: a refunded
/// match is counted in `refunded`, and `available_of` adds it back there.
pub(crate) fn reduce_committed_for_provider(
    account: &mut SponsorAccount,
    env: &Env,
    provider: &Address,
    amount: i128,
) -> Result<(), SponsorError> {
    let current = committed_for_provider(account, provider);
    let next = current.saturating_sub(amount);
    let mut rebuilt: soroban_sdk::Vec<(Address, i128)> = soroban_sdk::Vec::new(env);
    for entry in account.committed_per_provider.iter() {
        if entry.0 != *provider {
            rebuilt.push_back(entry.clone());
        }
    }
    if next > 0 {
        rebuilt.push_back((provider.clone(), next));
    }
    account.committed_per_provider = rebuilt;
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
                max_match_share_bps: 0,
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
        add_committed_for_provider(&mut account, &env, provider.clone(), 500).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 500);
    }

    #[test]
    fn add_committed_for_provider_keeps_other_providers_and_updates_the_target() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider_a = Address::generate(&env);
        let provider_b = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);

        add_committed_for_provider(&mut account, &env, provider_a.clone(), 100).unwrap();
        add_committed_for_provider(&mut account, &env, provider_b.clone(), 200).unwrap();
        // Updating provider_a must leave provider_b's entry untouched.
        add_committed_for_provider(&mut account, &env, provider_a.clone(), 150).unwrap();

        // A second match for the same provider accumulates towards its cap.
        assert_eq!(committed_for_provider(&account, &provider_a), 250);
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
        add_committed_for_provider(&mut account, &env, provider.clone(), 300).unwrap();

        reduce_committed_for_provider(&mut account, &env, &provider, 300).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 0);
        assert_eq!(account.committed_per_provider.len(), 0);
        // The total is untouched: a refund is counted in `refunded`, and
        // `available_of` adds it back there (lowering both would credit
        // the sponsor twice).
        assert_eq!(account.committed, 300);
    }

    #[test]
    fn reduce_committed_for_provider_leaves_a_partially_reduced_entry() {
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
    fn reduce_committed_for_provider_unknown_provider_is_a_no_op() {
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
    fn reduce_committed_for_provider_saturates_at_zero() {
        let env = Env::default();
        let sponsor = Address::generate(&env);
        let provider = Address::generate(&env);
        let mut account = blank_account(&env, sponsor);
        account.committed = 10;
        add_committed_for_provider(&mut account, &env, provider.clone(), 10).unwrap();

        // Reducing by more than was committed removes the entry rather
        // than wrapping or going negative.
        reduce_committed_for_provider(&mut account, &env, &provider, i128::MAX).unwrap();

        assert_eq!(committed_for_provider(&account, &provider), 0);
        assert_eq!(account.committed_per_provider.len(), 0);
        assert_eq!(account.committed, 10);
    }
}
