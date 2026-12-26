//! Archival and restore for every storage entry the registry writes.
//!
//! `registry_reads_restore_a_lapsed_entry` (Provider) and
//! `list_providers_extends_index_ttl` (ProviderCount/ProviderAt) already
//! cover the provider record and the registration index. This module covers
//! the rest, one advance-past-TTL-then-restore exercise per key:
//!
//! * persistent (90-day TTL, 30-day threshold): `Service`, `Attester`,
//!   `AttesterCount`, `AttesterAt`, `Capacity`, `CountryCount`, `CountryAt`,
//!   `Verifier`, `StatusCount` and `RegistrationDeposit`;
//! * instance (30-day TTL, 7-day threshold, one TTL shared by every key):
//!   `Admin`, `PendingAdmin`, `RegistrationDepositConfig` and the category
//!   catalogue's `CategoryKey::Gate`/`CategoryKey::Item`.
//!
//! In each case the first access after archival is an ordinary contract call
//! with no explicit restore step. That is the actual host behaviour, in the
//! test host and on chain alike: a persistent or instance entry whose TTL
//! lapsed is archived, not deleted, and the host restores it when a
//! transaction's footprint touches it — the contract code never sees an
//! "archived" error and there is no restore call for it to make. On chain
//! the restore is charged to that transaction, and a transaction whose
//! footprint does not declare the archived entry fails cleanly at the host
//! level, before any contract code runs, leaving state untouched; the
//! caller resubmits with the restore in the footprint. So "access after
//! archival without restore" cannot half-apply inside this contract: it
//! either restores-and-runs or does not run at all. What the contract itself
//! owes is the bump afterwards, so the restored entry is pushed back out to
//! a full TTL instead of lapsing again at the host's minimum restored TTL —
//! that is what each test asserts alongside the intact value.
//!
//! What breaks if this is wrong: a clinic whose service, capacity or country
//! listing came back wrong (or not at all) cannot be paid; an attester or
//! verifier whose role lapsed silently stops being able to confirm care or
//! activate clinics; a registration deposit that did not survive archival
//! strands a pending clinic's money.

use soroban_sdk::testutils::storage::Instance as _;
use soroban_sdk::{token, IntoVal};

use super::*;

/// Thirty days of ledgers: the instance TTL every write extends to.
const THIRTY_DAYS: u32 = 30 * DAY_IN_LEDGERS;

fn persistent_ttl(f: &Fixture, key: &DataKey) -> u32 {
    let contract = f.client.address.clone();
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(key))
}

fn instance_ttl(f: &Fixture) -> u32 {
    let contract = f.client.address.clone();
    f.env
        .as_contract(&contract, || f.env.storage().instance().get_ttl())
}

/// Whether a persistent entry exists at all, live or archived. The test
/// host's entry set includes archived entries, so this distinguishes a
/// never-written (or removed) entry from one that is present — it does not
/// by itself say whether the entry is still live. Reading the entry set
/// does not restore anything.
fn persistent_entry_exists(f: &Fixture, key: &DataKey) -> bool {
    let contract = f.client.address.clone();
    let key = key.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .all()
            .contains_key(key.into_val(&f.env))
    })
}

/// The ledger sequence at which a persistent entry's TTL lapses, from its
/// current TTL. Captured before advancing so archival can be asserted
/// against the entry's own deadline rather than only inferred from the
/// number of days advanced.
fn persistent_live_until(f: &Fixture, key: &DataKey) -> u32 {
    f.env.ledger().sequence() + persistent_ttl(f, key)
}

/// Asserts a persistent entry is archived: the ledger has moved past the
/// sequence its TTL ran to, yet the entry still exists — archived, not
/// deleted — waiting for the host to restore it on first access.
fn assert_persistent_archived(f: &Fixture, key: &DataKey, live_until: u32) {
    assert!(
        f.env.ledger().sequence() > live_until,
        "ledger {} has not passed the entry's live-until {live_until}",
        f.env.ledger().sequence()
    );
    assert!(
        persistent_entry_exists(f, key),
        "the entry was deleted instead of archived"
    );
}

/// The ledger sequence at which the instance's TTL lapses; see
/// `persistent_live_until`. Every instance key shares this one deadline.
fn instance_live_until(f: &Fixture) -> u32 {
    f.env.ledger().sequence() + instance_ttl(f)
}

/// Asserts the instance is archived; see `assert_persistent_archived`.
fn assert_instance_archived(f: &Fixture, live_until: u32) {
    assert!(
        f.env.ledger().sequence() > live_until,
        "ledger {} has not passed the instance's live-until {live_until}",
        f.env.ledger().sequence()
    );
    let contract = f.client.address.clone();
    assert!(
        f.env
            .as_contract(&contract, || !f.env.storage().instance().all().is_empty()),
        "the instance was deleted instead of archived"
    );
}

#[test]
fn archived_service_is_restored_intact_and_extended_on_read() {
    let f = setup();
    let provider = register_active_provider(&f);
    let label = String::from_str(&f.env, "Outpatient consult");
    f.client
        .upsert_service(&provider, &CONSULT, &label, &PRICE, &None::<String>);
    let key = DataKey::Service(provider.clone(), CONSULT);
    assert_eq!(persistent_ttl(&f, &key), NINETY_DAYS);
    let service_live_until = persistent_live_until(&f, &key);
    let instance_deadline = instance_live_until(&f);

    // Nobody touches the service (or the provider, or the instance) for 95
    // days: past the service's 90-day TTL and the instance's 30.
    advance_days(&f, 95);
    assert_persistent_archived(&f, &key, service_live_until);
    assert_instance_archived(&f, instance_deadline);

    // The first access is an ordinary read with no explicit restore: the
    // host restores the archived entries, the listing comes back exactly as
    // written, and the read path bumps it back out to a full 90 days.
    let item = f.client.get_service(&provider, &CONSULT);
    assert_eq!(item.code, CONSULT);
    assert_eq!(item.label, label);
    assert_eq!(item.price, PRICE);
    assert!(item.active);
    assert!(item.available);
    assert_eq!(persistent_ttl(&f, &key), NINETY_DAYS);
    assert_eq!(f.client.get_service_price(&provider, &CONSULT), PRICE);
    assert!(f.client.is_service_available(&provider, &CONSULT));

    // A service that never existed still fails cleanly after the same
    // silence, with the typed error rather than a host failure, and the
    // failed read creates no entry.
    let err = f
        .client
        .try_get_service(&provider, &999u32)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);
    assert!(!persistent_entry_exists(
        &f,
        &DataKey::Service(provider.clone(), 999)
    ));
}

#[test]
fn archived_attester_and_index_are_restored_intact_and_extended_on_read() {
    let f = setup();
    let a = Address::generate(&f.env);
    let b = Address::generate(&f.env);
    f.client.add_attester(&f.admin, &a);
    f.client.add_attester(&f.admin, &b);
    let keys = [
        DataKey::Attester(a.clone()),
        DataKey::Attester(b.clone()),
        DataKey::AttesterCount,
        DataKey::AttesterAt(0),
        DataKey::AttesterAt(1),
    ];
    for key in &keys {
        assert_eq!(persistent_ttl(&f, key), NINETY_DAYS);
    }
    let live_until = persistent_live_until(&f, &keys[0]);

    advance_days(&f, 95);
    for key in &keys {
        assert_persistent_archived(&f, key, live_until);
    }

    // Listing restores the counter and index entries; checking the role
    // restores each attester entry. Order and membership are intact, and
    // every entry is bumped back out to 90 days.
    let list = f.client.list_attesters(&0u32, &10u32);
    assert_eq!(list.len(), 2);
    assert_eq!(list.get_unchecked(0), a);
    assert_eq!(list.get_unchecked(1), b);
    assert!(f.client.is_attester(&a));
    assert!(f.client.is_attester(&b));
    for key in &keys {
        assert_eq!(persistent_ttl(&f, key), NINETY_DAYS);
    }

    // An address that never held the role still reads as not-an-attester,
    // cleanly, and creates no entry.
    let stranger = Address::generate(&f.env);
    assert!(!f.client.is_attester(&stranger));
    assert!(!persistent_entry_exists(&f, &DataKey::Attester(stranger)));
}

#[test]
fn archived_capacity_and_verifier_are_restored_intact_and_extended_on_read() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.set_capacity(&provider, &7u32);
    let verifier = Address::generate(&f.env);
    f.client.add_verifier(&f.admin, &verifier);
    let capacity_key = DataKey::Capacity(provider.clone());
    let verifier_key = DataKey::Verifier(verifier.clone());
    assert_eq!(persistent_ttl(&f, &capacity_key), NINETY_DAYS);
    assert_eq!(persistent_ttl(&f, &verifier_key), NINETY_DAYS);
    let live_until = persistent_live_until(&f, &capacity_key);

    advance_days(&f, 95);
    assert_persistent_archived(&f, &capacity_key, live_until);
    assert_persistent_archived(&f, &verifier_key, live_until);

    // The declared capacity does not reset to unlimited (0) by archival,
    // and the verifier keeps the role; both reads bump their entry to 90
    // days.
    assert_eq!(f.client.get_capacity(&provider), 7);
    assert_eq!(persistent_ttl(&f, &capacity_key), NINETY_DAYS);
    assert!(f.client.is_verifier(&verifier));
    assert_eq!(persistent_ttl(&f, &verifier_key), NINETY_DAYS);

    // Absent entries still read as their defaults, cleanly: unlimited
    // capacity, no verifier role, and no entry created by the read.
    let stranger = Address::generate(&f.env);
    assert_eq!(f.client.get_capacity(&stranger), 0);
    assert!(!f.client.is_verifier(&stranger));
    assert!(!persistent_entry_exists(
        &f,
        &DataKey::Capacity(stranger.clone())
    ));
    assert!(!persistent_entry_exists(&f, &DataKey::Verifier(stranger)));
}

#[test]
fn archived_country_index_is_restored_intact_and_extended_on_read() {
    let f = setup();
    let a = register_active_provider(&f);
    let b = register_active_provider(&f);
    let country = String::from_str(&f.env, "NG");
    let keys = [
        DataKey::CountryCount(country.clone()),
        DataKey::CountryAt(country.clone(), 0),
        DataKey::CountryAt(country.clone(), 1),
    ];
    for key in &keys {
        assert_eq!(persistent_ttl(&f, key), NINETY_DAYS);
    }
    let live_until = persistent_live_until(&f, &keys[0]);

    advance_days(&f, 95);
    for key in &keys {
        assert_persistent_archived(&f, key, live_until);
    }

    // Country discovery restores the counter and index entries (and each
    // provider record it walks to), in insertion order, and bumps every
    // index entry back out to 90 days.
    let ng = f.client.providers_in(&country, &0u32, &10u32);
    assert_eq!(ng.len(), 2);
    assert_eq!(ng.get_unchecked(0).owner, a);
    assert_eq!(ng.get_unchecked(1).owner, b);
    for key in &keys {
        assert_eq!(persistent_ttl(&f, key), NINETY_DAYS);
    }

    // A country with no clinics still lists nothing, cleanly.
    assert_eq!(
        f.client
            .providers_in(&String::from_str(&f.env, "KE"), &0u32, &10u32)
            .len(),
        0
    );
}

#[test]
fn archived_status_counts_are_restored_intact_and_extended_on_read() {
    let f = setup();
    register_active_provider(&f);
    // Registration wrote the Pending count and activation rewrote it to 0
    // and the Active count to 1, so both entries exist to be archived.
    let pending_key = DataKey::StatusCount(ProviderStatus::Pending);
    let active_key = DataKey::StatusCount(ProviderStatus::Active);
    assert_eq!(f.client.provider_counts(), (0, 1, 0));
    assert_eq!(persistent_ttl(&f, &pending_key), NINETY_DAYS);
    assert_eq!(persistent_ttl(&f, &active_key), NINETY_DAYS);
    let live_until = persistent_live_until(&f, &pending_key);

    advance_days(&f, 95);
    assert_persistent_archived(&f, &pending_key, live_until);
    assert_persistent_archived(&f, &active_key, live_until);

    // The counts come back as they were left — archival does not recount
    // the registry — and the read bumps both entries back out to 90 days.
    // The never-written Suspended count still reads as 0.
    assert_eq!(f.client.provider_counts(), (0, 1, 0));
    assert_eq!(persistent_ttl(&f, &pending_key), NINETY_DAYS);
    assert_eq!(persistent_ttl(&f, &active_key), NINETY_DAYS);
}

#[test]
fn archived_registration_deposit_is_restored_and_released_on_activation() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let fee_account = Address::generate(&f.env);
    let sac = f.env.register_stellar_asset_contract_v2(f.admin.clone());
    let token_addr = sac.address();
    let deposit = 5_000_000i128;
    token::StellarAssetClient::new(&f.env, &token_addr).mint(&provider, &deposit);
    f.client
        .set_registration_deposit(&f.admin, &token_addr, &deposit, &fee_account);
    f.client.register_provider(
        &provider,
        &String::from_str(&f.env, "Ikeja General Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    let token_client = token::Client::new(&f.env, &token_addr);
    assert_eq!(token_client.balance(&provider), 0);
    let key = DataKey::RegistrationDeposit(provider.clone());
    assert_eq!(persistent_ttl(&f, &key), NINETY_DAYS);
    let deposit_live_until = persistent_live_until(&f, &key);
    let instance_deadline = instance_live_until(&f);

    // The clinic sits pending, unreviewed, for 95 days: its held deposit
    // archives along with the provider record and the instance.
    advance_days(&f, 95);
    assert_persistent_archived(&f, &key, deposit_live_until);
    assert_instance_archived(&f, instance_deadline);

    // Activation is the first access, with no explicit restore: the host
    // restores the deposit entry, the contract reads the original terms
    // from it, returns exactly the held amount to the clinic, and removes
    // the entry — the money was never stranded by archival.
    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Active,
        &REASON_VERIFIED,
    );
    assert_eq!(token_client.balance(&provider), deposit);
    assert_eq!(token_client.balance(&fee_account), 0);
    assert!(!persistent_entry_exists(&f, &key));
    assert!(f.client.is_active_provider(&provider));
}

#[test]
fn archived_instance_restores_every_key_intact_and_write_bumps_ttl() {
    let f = setup();
    let provider = register_active_provider(&f);
    let nominee = Address::generate(&f.env);
    let token_addr = Address::generate(&f.env);
    let fee_account = Address::generate(&f.env);

    // Give every instance key a non-default value to come back to: the
    // deposit terms, a catalogue entry with the gate on, and a pending
    // admin handover alongside the admin itself.
    f.client
        .set_registration_deposit(&f.admin, &token_addr, &5_000_000i128, &fee_account);
    f.client.add_category(
        &f.admin,
        &CONSULT,
        &String::from_str(&f.env, "Consultation"),
    );
    f.client.set_category_gate(&f.admin, &true);
    f.client.propose_admin(&f.admin, &nominee);
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
    let instance_deadline = instance_live_until(&f);

    // Forty days of silence: past the instance's 30-day TTL, so the whole
    // instance archives — but inside the provider record's 90 days, so only
    // the instance is being exercised here.
    advance_days(&f, 40);
    assert_instance_archived(&f, instance_deadline);
    assert_eq!(
        persistent_ttl(&f, &DataKey::Provider(provider.clone())),
        NINETY_DAYS - 40 * DAY_IN_LEDGERS
    );

    // Ordinary views, with no explicit restore, bring every key back
    // exactly as it was left.
    assert_eq!(f.client.get_admin(), f.admin);
    assert_eq!(f.client.get_pending_admin(), Some(nominee.clone()));
    let category = f.client.get_category(&CONSULT).unwrap();
    assert_eq!(category.code, CONSULT);
    assert_eq!(category.label, String::from_str(&f.env, "Consultation"));
    assert!(category.active);
    assert!(f.client.is_category_active(&CONSULT));
    let config = f.client.registration_deposit().unwrap();
    assert_eq!(config.token, token_addr);
    assert_eq!(config.amount, 5_000_000);
    assert_eq!(config.fee_account, fee_account);

    // The gate came back on, not reset to off: an uncataloged service code
    // is still refused, cleanly, while the catalogued one is accepted.
    let err = f
        .client
        .try_upsert_service(
            &provider,
            &999u32,
            &String::from_str(&f.env, "Any"),
            &PRICE,
            &None::<String>,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::UnknownCategory);
    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );

    // The pending handover is still usable, and accepting it is a write
    // that bumps the restored instance back out to a full 30 days.
    f.client.accept_admin(&nominee);
    assert_eq!(f.client.get_admin(), nominee);
    assert_eq!(f.client.get_pending_admin(), None);
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
}
