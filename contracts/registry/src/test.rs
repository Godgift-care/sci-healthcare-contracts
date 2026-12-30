#![cfg(test)]

use std::string::ToString;

use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, BytesN, Env, String, Vec,
};

use crate::{
    AttesterStats, Provider, ProviderCategory, ProviderOutcome, ProviderRating,
    ProviderRegistration, ProviderStatus, ProviderVerificationStats, ProviderVerificationTier,
    Registry, RegistryClient, RegistryError, ServiceItem, GOLD_MIN_ATTESTATIONS, MAX_NAME_LEN,
    MAX_PRICE_JUMP, MAX_PROVIDERS_PAGE, MAX_PROVIDERS_PER_BATCH, MIN_PRICE_NOTICE_SECS,
    SILVER_MIN_ATTESTATIONS,
};

mod admin;
mod attesters;
mod listing;
mod ownership;
mod providers;
mod services;
mod tags;
mod ttl;

/// Reason codes as documented in `docs/protocol/trust.md`: codes are added,
/// never renumbered. `1` is "verified" — the routine reason an admin
/// activates a freshly verified clinic.
const REASON_VERIFIED: u32 = 1;

/// A different code, so the event snapshot proves `reason_code` is what the
/// caller passed rather than a constant. `3` is "complaint under review".
const REASON_SUSPENDED_WHILE_TESTING: u32 = 3;
struct Fixture {
    env: Env,
    client: RegistryClient<'static>,
    admin: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(Registry, ());
    let client = RegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    Fixture { env, client, admin }
}

/// Registers `provider` and activates it, so a call that needs an active
/// provider fails for authorisation reasons only.
fn activate(f: &Fixture, provider: &Address) {
    f.client.register_provider(
        provider,
        &String::from_str(&f.env, "Ikeja General Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.client.set_provider_status(
        &f.admin,
        provider,
        &ProviderStatus::Active,
        &REASON_VERIFIED,
    );
}

/// Turns on registration deposits and gives `owner` exactly one deposit.
fn configure_deposit(f: &Fixture, owner: &Address, amount: i128) -> token::Client<'static> {
    let sac = f
        .env
        .register_stellar_asset_contract_v2(Address::generate(&f.env));
    token::StellarAssetClient::new(&f.env, &sac.address()).mint(owner, &amount);
    f.client.set_registration_deposit(
        &f.admin,
        &sac.address(),
        &amount,
        &Address::generate(&f.env),
    );
    token::Client::new(&f.env, &sac.address())
}

fn register_active_provider(f: &Fixture) -> Address {
    let provider = Address::generate(&f.env);
    activate(f, &provider);
    provider
}

#[test]
fn initialize_sets_admin() {
    let f = setup();
    assert_eq!(f.client.get_admin(), f.admin);
}

#[test]
fn version_is_the_crate_version() {
    let f = setup();
    let version = f.client.version();
    assert_eq!(version, String::from_str(&f.env, env!("CARGO_PKG_VERSION")));
    // Every contract shares the workspace version.
    assert_eq!(version, String::from_str(&f.env, "0.2.0"));
}

#[test]
fn contract_info_is_stored_in_instance_storage() {
    let f = setup();
    let info = f.client.contract_info();
    assert_eq!(info.version, sci_common::CONTRACT_VERSION);
    assert_eq!(info.features, crate::FEATURES);
    assert!(info.has_feature(sci_common::FEATURE_UPGRADE));
    assert!(info.has_feature(crate::FEATURE_BATCH_REGISTRATION));
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        let stored: sci_common::ContractInfo = f
            .env
            .storage()
            .instance()
            .get(&sci_common::ContractInfoKey::ContractInfo)
            .expect("contract info must be in instance storage");
        assert_eq!(stored, info);
    });
}

#[test]
fn initialize_is_single_shot() {
    let f = setup();
    let other = Address::generate(&f.env);
    let err = f.client.try_initialize(&other).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::AlreadyInitialized);
}

/// Lists one service at `PRICE` at a provider and starts the clock at
/// `START`, so schedules can be expressed relative to it.
fn priced_service(f: &Fixture) -> Address {
    f.env.ledger().with_mut(|li| li.timestamp = START);
    let provider = register_active_provider(f);
    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );
    provider
}

const START: u64 = 1_700_000_000;

#[test]
fn scheduled_price_applies_at_the_effective_time() {
    let f = setup();
    let provider = priced_service(&f);
    let effective_at = START + MIN_PRICE_NOTICE_SECS;

    f.client
        .schedule_service_price(&provider, &CONSULT, &(PRICE * 2), &effective_at, &false);

    // Before: the current price stands and the upcoming one is visible.
    assert_eq!(f.client.get_service_price(&provider, &CONSULT), PRICE);
    assert_eq!(
        f.client.get_upcoming_price(&provider, &CONSULT),
        (PRICE * 2, effective_at)
    );
    f.env
        .ledger()
        .with_mut(|li| li.timestamp = effective_at - 1);
    assert_eq!(f.client.get_service_price(&provider, &CONSULT), PRICE);

    // At the effective time it applies, with nobody calling in.
    f.env.ledger().with_mut(|li| li.timestamp = effective_at);
    assert_eq!(f.client.get_service_price(&provider, &CONSULT), PRICE * 2);
    assert_eq!(f.client.get_service(&provider, &CONSULT).price, PRICE * 2);
    assert_eq!(f.client.get_upcoming_price(&provider, &CONSULT), (0, 0));
    let codes = Vec::from_array(&f.env, [CONSULT]);
    assert_eq!(
        f.client
            .get_services(&provider, &codes)
            .get_unchecked(0)
            .price,
        PRICE * 2
    );
}

#[test]
fn scheduled_price_needs_the_minimum_notice() {
    let f = setup();
    let provider = priced_service(&f);

    for effective_at in [START, START + MIN_PRICE_NOTICE_SECS - 1] {
        let err = f
            .client
            .try_schedule_service_price(&provider, &CONSULT, &(PRICE * 2), &effective_at, &false)
            .err()
            .unwrap()
            .unwrap();
        assert_eq!(err, RegistryError::PriceNoticeTooShort);
    }
    assert_eq!(f.client.get_upcoming_price(&provider, &CONSULT), (0, 0));
}

#[test]
fn rescheduling_replaces_the_earlier_schedule() {
    let f = setup();
    let provider = priced_service(&f);
    let first = START + MIN_PRICE_NOTICE_SECS;
    let second = START + 2 * MIN_PRICE_NOTICE_SECS;

    f.client
        .schedule_service_price(&provider, &CONSULT, &(PRICE * 2), &first, &false);
    // Scheduling the current price is how a clinic calls a change off.
    f.client
        .schedule_service_price(&provider, &CONSULT, &PRICE, &second, &false);

    f.env.ledger().with_mut(|li| li.timestamp = first);
    assert_eq!(f.client.get_service_price(&provider, &CONSULT), PRICE);
    assert_eq!(
        f.client.get_upcoming_price(&provider, &CONSULT),
        (PRICE, second)
    );
}

#[test]
fn upsert_keeps_a_scheduled_price() {
    let f = setup();
    let provider = priced_service(&f);
    let effective_at = START + MIN_PRICE_NOTICE_SECS;
    f.client
        .schedule_service_price(&provider, &CONSULT, &(PRICE * 2), &effective_at, &false);

    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Consult (renamed)"),
        &PRICE,
        &None,
    );

    assert_eq!(
        f.client.get_upcoming_price(&provider, &CONSULT),
        (PRICE * 2, effective_at)
    );
}

#[test]
fn schedule_rejects_bad_input() {
    let f = setup();
    let provider = priced_service(&f);
    let effective_at = START + MIN_PRICE_NOTICE_SECS;

    let err = f
        .client
        .try_schedule_service_price(&provider, &CONSULT, &0i128, &effective_at, &false)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::InvalidPrice);

    let err = f
        .client
        .try_schedule_service_price(&provider, &999u32, &PRICE, &effective_at, &false)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);

    let err = f
        .client
        .try_get_upcoming_price(&provider, &999u32)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);

    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );
    let err = f
        .client
        .try_schedule_service_price(&provider, &CONSULT, &PRICE, &effective_at, &false)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotActive);
}

#[test]
fn pending_provider_cannot_add_services() {
    let f = setup();
    let provider = Address::generate(&f.env);
    f.client.register_provider(
        &provider,
        &String::from_str(&f.env, "Unverified Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );

    let err = f
        .client
        .try_upsert_service(
            &provider,
            &101u32,
            &String::from_str(&f.env, "Consult"),
            &30_000_000i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotActive);
}

#[test]
fn suspended_provider_cannot_reprice() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &101u32,
        &String::from_str(&f.env, "Consult"),
        &30_000_000i128,
        &None,
    );
    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );

    let err = f
        .client
        .try_upsert_service(
            &provider,
            &101u32,
            &String::from_str(&f.env, "Consult"),
            &1i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotActive);
}

#[test]
fn non_positive_price_rejected() {
    let f = setup();
    let provider = register_active_provider(&f);
    let label = String::from_str(&f.env, "Consult");

    for bad in [0i128, -1i128] {
        let err = f
            .client
            .try_upsert_service(&provider, &101u32, &label, &bad, &None)
            .err()
            .unwrap()
            .unwrap();
        assert_eq!(err, RegistryError::InvalidPrice);
    }
}

#[test]
fn removing_absent_service_errors() {
    let f = setup();
    let provider = register_active_provider(&f);
    let err = f
        .client
        .try_remove_service(&provider, &999u32)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);
}

#[test]
fn remove_service_clears_it() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &101u32,
        &String::from_str(&f.env, "Consult"),
        &30_000_000i128,
        &None,
    );
    f.client.remove_service(&provider, &101u32);

    let err = f
        .client
        .try_get_service(&provider, &101u32)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);
}

#[test]
fn get_services_batches_and_skips_missing() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &101u32,
        &String::from_str(&f.env, "Consult"),
        &30_000_000i128,
        &None,
    );
    f.client.upsert_service(
        &provider,
        &202u32,
        &String::from_str(&f.env, "Malaria RDT"),
        &10_000_000i128,
        &None,
    );

    let codes = Vec::from_array(&f.env, [101u32, 202u32, 999u32]);
    let items = f.client.get_services(&provider, &codes);
    assert_eq!(items.len(), 2);
}

#[test]
fn new_service_is_available() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &202u32,
        &String::from_str(&f.env, "Malaria RDT"),
        &10_000_000i128,
        &None,
    );

    assert!(f.client.get_service(&provider, &202u32).available);
    assert!(f.client.is_service_available(&provider, &202u32));
}

#[test]
fn paused_service_stays_listed_and_priced() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &202u32,
        &String::from_str(&f.env, "Malaria RDT"),
        &10_000_000i128,
        &None,
    );

    f.client.set_service_available(&provider, &202u32, &false);

    let item = f.client.get_service(&provider, &202u32);
    assert!(!item.available);
    assert!(item.active);
    assert!(!f.client.is_service_available(&provider, &202u32));
    // Still priced, so `voucher` can say "unavailable" rather than "not offered".
    assert_eq!(
        f.client.get_service_price(&provider, &202u32),
        10_000_000i128
    );
    let codes = Vec::from_array(&f.env, [202u32]);
    assert_eq!(f.client.get_services(&provider, &codes).len(), 1);

    f.client.set_service_available(&provider, &202u32, &true);
    assert!(f.client.is_service_available(&provider, &202u32));
}

#[test]
fn repricing_a_paused_service_keeps_it_paused() {
    let f = setup();
    let provider = register_active_provider(&f);
    let label = String::from_str(&f.env, "Malaria RDT");
    f.client
        .upsert_service(&provider, &202u32, &label, &10_000_000i128, &None);
    f.client.set_service_available(&provider, &202u32, &false);

    f.client
        .upsert_service(&provider, &202u32, &label, &9_000_000i128, &None);

    assert!(!f.client.get_service(&provider, &202u32).available);
}

#[test]
fn pausing_absent_service_errors() {
    let f = setup();
    let provider = register_active_provider(&f);
    let err = f
        .client
        .try_set_service_available(&provider, &999u32, &false)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);
    assert!(!f.client.is_service_available(&provider, &999u32));
}

/// Clinics are listed in registration order, and pagination pages through them.
#[test]
fn list_providers_in_registration_order() {
    let f = setup();

    let a = Address::generate(&f.env);
    let b = Address::generate(&f.env);
    let c = Address::generate(&f.env);

    f.client.register_provider(
        &a,
        &String::from_str(&f.env, "A Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.client.register_provider(
        &b,
        &String::from_str(&f.env, "B Clinic"),
        &String::from_str(&f.env, "KE"),
        &ProviderCategory::Clinic,
    );
    f.client.register_provider(
        &c,
        &String::from_str(&f.env, "C Clinic"),
        &String::from_str(&f.env, "GH"),
        &ProviderCategory::Clinic,
    );

    let first = f.client.list_providers(&0u32, &2u32);
    assert_eq!(first.len(), 2);
    assert_eq!(first.get_unchecked(0).owner, a);
    assert_eq!(
        first.get_unchecked(0).country,
        String::from_str(&f.env, "NG")
    );
    assert_eq!(first.get_unchecked(1).owner, b);
    assert_eq!(
        first.get_unchecked(1).country,
        String::from_str(&f.env, "KE")
    );

    let second = f.client.list_providers(&2u32, &2u32);
    assert_eq!(second.len(), 1);
    assert_eq!(second.get_unchecked(0).owner, c);
    assert_eq!(
        second.get_unchecked(0).country,
        String::from_str(&f.env, "GH")
    );

    let all = f.client.list_providers(&0u32, &10u32);
    assert_eq!(all.len(), 3);
    assert_eq!(all.get_unchecked(0).owner, a);
    assert_eq!(all.get_unchecked(1).owner, b);
    assert_eq!(all.get_unchecked(2).owner, c);
}

/// A `start` beyond the end returns an empty list.
#[test]
fn list_providers_start_beyond_end_is_empty() {
    let f = setup();
    let provider = Address::generate(&f.env);
    f.client.register_provider(
        &provider,
        &String::from_str(&f.env, "A Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );

    assert_eq!(f.client.list_providers(&1u32, &10u32).len(), 0);
    assert_eq!(f.client.list_providers(&999u32, &10u32).len(), 0);
}

/// A limit above `MAX_PROVIDERS_PAGE` is clamped to the cap.
#[test]
fn list_providers_limit_is_capped() {
    let f = setup();

    for _ in 0..60 {
        let provider = Address::generate(&f.env);
        f.client.register_provider(
            &provider,
            &String::from_str(&f.env, "Clinic"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        );
    }

    let first = f.client.list_providers(&0u32, &u32::MAX);
    assert_eq!(first.len(), MAX_PROVIDERS_PAGE);

    let second = f.client.list_providers(&MAX_PROVIDERS_PAGE, &u32::MAX);
    assert_eq!(second.len(), 10);
}

/// An empty registry lists nothing.
#[test]
fn list_providers_empty_registry() {
    let f = setup();
    assert_eq!(f.client.list_providers(&0u32, &10u32).len(), 0);
}

/// `providers_in` returns only `Active` clinics in one country: pending and
/// suspended clinics stay out, suspension removes a clinic from the country
/// index, and reactivation re-adds it once.
#[test]
fn providers_in_tracks_active_status() {
    let f = setup();

    let a = Address::generate(&f.env);
    let b = Address::generate(&f.env);
    let c = Address::generate(&f.env);

    f.client.register_provider(
        &a,
        &String::from_str(&f.env, "A Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.client.register_provider(
        &b,
        &String::from_str(&f.env, "B Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.client.register_provider(
        &c,
        &String::from_str(&f.env, "C Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.client
        .set_provider_status(&f.admin, &a, &ProviderStatus::Active, &REASON_VERIFIED);
    f.client
        .set_provider_status(&f.admin, &b, &ProviderStatus::Active, &REASON_VERIFIED);
    // c stays Pending.

    let ng = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &0u32, &10u32);
    assert_eq!(ng.len(), 2);
    assert_eq!(ng.get_unchecked(0).owner, a);
    assert_eq!(ng.get_unchecked(1).owner, b);

    // Suspending b removes it; only a remains.
    f.client.set_provider_status(
        &f.admin,
        &b,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );
    let ng = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &0u32, &10u32);
    assert_eq!(ng.len(), 1);
    assert_eq!(ng.get_unchecked(0).owner, a);

    // Reactivating b re-adds it once.
    f.client
        .set_provider_status(&f.admin, &b, &ProviderStatus::Active, &REASON_VERIFIED);
    let ng = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &0u32, &10u32);
    assert_eq!(ng.len(), 2);
    assert_eq!(ng.get_unchecked(0).owner, a);
    assert_eq!(ng.get_unchecked(1).owner, b);

    // Other countries are untouched.
    assert_eq!(
        f.client
            .providers_in(&String::from_str(&f.env, "KE"), &0u32, &10u32)
            .len(),
        0
    );
}

/// `providers_in` pages through a country's active clinics, capping `limit`
/// at `MAX_PROVIDERS_PAGE`.
#[test]
fn providers_in_pages() {
    let f = setup();

    let mut providers = Vec::new(&f.env);
    for _ in 0..7 {
        let provider = Address::generate(&f.env);
        f.client.register_provider(
            &provider,
            &String::from_str(&f.env, "Clinic"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        );
        f.client.set_provider_status(
            &f.admin,
            &provider,
            &ProviderStatus::Active,
            &REASON_VERIFIED,
        );
        providers.push_back(provider);
    }

    let first = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &0u32, &3u32);
    assert_eq!(first.len(), 3);
    assert_eq!(first.get_unchecked(0).owner, providers.get_unchecked(0));
    assert_eq!(first.get_unchecked(1).owner, providers.get_unchecked(1));
    assert_eq!(first.get_unchecked(2).owner, providers.get_unchecked(2));

    let second = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &3u32, &3u32);
    assert_eq!(second.len(), 3);
    assert_eq!(second.get_unchecked(0).owner, providers.get_unchecked(3));
    assert_eq!(second.get_unchecked(1).owner, providers.get_unchecked(4));
    assert_eq!(second.get_unchecked(2).owner, providers.get_unchecked(5));

    let last = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &6u32, &3u32);
    assert_eq!(last.len(), 1);
    assert_eq!(last.get_unchecked(0).owner, providers.get_unchecked(6));

    // start beyond the end returns nothing.
    assert_eq!(
        f.client
            .providers_in(&String::from_str(&f.env, "NG"), &7u32, &10u32)
            .len(),
        0
    );
}

/// The counter and index entries get their TTL extended on read, like every
/// other persistent entry.
#[test]
fn list_providers_extends_index_ttl() {
    let f = setup();
    let a = Address::generate(&f.env);
    let b = Address::generate(&f.env);
    f.client.register_provider(
        &a,
        &String::from_str(&f.env, "A Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.client.register_provider(
        &b,
        &String::from_str(&f.env, "B Clinic"),
        &String::from_str(&f.env, "KE"),
        &ProviderCategory::Clinic,
    );

    // Jump far enough that the 90-day TTL would lapse on every entry.
    advance_days(&f, 95);

    // Reading the index restores each lapsed entry and pushes it back out.
    let providers = f.client.list_providers(&0u32, &10u32);
    assert_eq!(providers.len(), 2);
    assert_eq!(providers.get_unchecked(0).owner, a);
    assert_eq!(providers.get_unchecked(1).owner, b);

    let contract = f.client.address.clone();
    let count_key = DataKey::ProviderCount;
    let count_ttl = f.env.as_contract(&contract, || {
        f.env.storage().persistent().get_ttl(&count_key)
    });
    assert_eq!(count_ttl, NINETY_DAYS);

    let index_key = DataKey::ProviderAt(0);
    let index_ttl = f.env.as_contract(&contract, || {
        f.env.storage().persistent().get_ttl(&index_key)
    });
    assert_eq!(index_ttl, NINETY_DAYS);

    // And each provider record itself is still live.
    assert_eq!(f.client.get_provider(&a).owner, a);
    assert_eq!(f.client.get_provider(&b).owner, b);
}

#[test]
fn attester_lifecycle() {
    let f = setup();
    let attester = Address::generate(&f.env);
    assert!(!f.client.is_attester(&attester));

    f.client.add_attester(&f.admin, &attester);
    assert!(f.client.is_attester(&attester));

    f.client.remove_attester(&f.admin, &attester);
    assert!(!f.client.is_attester(&attester));
}

#[test]
fn non_admin_cannot_add_attester() {
    let f = setup();
    let impostor = Address::generate(&f.env);
    let attester = Address::generate(&f.env);

    let err = f
        .client
        .try_add_attester(&impostor, &attester)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
}

#[test]
fn admin_can_be_transferred() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &new_admin);
    // Nothing changes until the nominee accepts.
    assert_eq!(f.client.get_admin(), f.admin);
    assert_eq!(f.client.get_pending_admin(), Some(new_admin.clone()));

    f.client.accept_admin(&new_admin);
    assert_eq!(f.client.get_admin(), new_admin);
    assert_eq!(f.client.get_pending_admin(), None);

    // Old admin loses authority.
    let attester = Address::generate(&f.env);
    let err = f
        .client
        .try_add_attester(&f.admin, &attester)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
}

#[test]
fn service_price_view_returns_price() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &101u32,
        &String::from_str(&f.env, "Consult"),
        &30_000_000i128,
        &None,
    );
    assert_eq!(
        f.client.get_service_price(&provider, &101u32),
        30_000_000i128
    );
}

#[test]
fn service_price_view_returns_zero_when_absent() {
    let f = setup();
    let provider = register_active_provider(&f);
    assert_eq!(f.client.get_service_price(&provider, &999u32), 0);

    let stranger = Address::generate(&f.env);
    assert_eq!(f.client.get_service_price(&stranger, &101u32), 0);
}

#[test]
fn only_the_nominee_can_accept_admin() {
    let f = setup();
    let nominee = Address::generate(&f.env);
    let intruder = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &nominee);

    let err = f.client.try_accept_admin(&intruder).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
    assert_eq!(f.client.get_admin(), f.admin);
}

#[test]
fn accept_admin_without_proposal_errors() {
    let f = setup();
    let someone = Address::generate(&f.env);
    let err = f.client.try_accept_admin(&someone).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NoPendingAdmin);
}

#[test]
fn non_admin_cannot_propose_admin() {
    let f = setup();
    let someone = Address::generate(&f.env);
    let err = f
        .client
        .try_propose_admin(&someone, &someone)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
}

#[test]
fn reproposing_replaces_the_nominee() {
    let f = setup();
    let typo = Address::generate(&f.env);
    let intended = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &typo);
    f.client.propose_admin(&f.admin, &intended);

    let err = f.client.try_accept_admin(&typo).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
    f.client.accept_admin(&intended);
    assert_eq!(f.client.get_admin(), intended);
}

// ----- provider verification tiers -----

fn record_outcomes(f: &Fixture, provider: &Address, outcome: ProviderOutcome, count: u32) {
    for _ in 0..count {
        f.client
            .record_provider_outcome(&f.admin, provider, &outcome);
    }
}

#[test]
fn new_provider_is_bronze_with_no_history() {
    let f = setup();
    let provider = register_active_provider(&f);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Bronze
    );
    assert_eq!(
        f.client.get_provider_verification_stats(&provider),
        ProviderVerificationStats {
            attestation_count: 0,
            dispute_count: 0,
            tier: ProviderVerificationTier::Bronze,
            updated_at: 0,
        }
    );
}

#[test]
fn unknown_provider_has_no_tier() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_get_provider_verification_tier(&stranger)
            .err()
            .unwrap()
            .unwrap(),
        RegistryError::ProviderNotFound
    );
    assert_eq!(
        f.client
            .try_record_provider_outcome(&f.admin, &stranger, &ProviderOutcome::Attested)
            .err()
            .unwrap()
            .unwrap(),
        RegistryError::ProviderNotFound
    );
}

#[test]
fn silver_needs_ten_attestations() {
    let f = setup();
    let provider = register_active_provider(&f);
    record_outcomes(
        &f,
        &provider,
        ProviderOutcome::Attested,
        SILVER_MIN_ATTESTATIONS - 1,
    );
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Bronze
    );
    let stats = f
        .client
        .record_provider_outcome(&f.admin, &provider, &ProviderOutcome::Attested);
    assert_eq!(stats.attestation_count, SILVER_MIN_ATTESTATIONS);
    assert_eq!(stats.tier, ProviderVerificationTier::Silver);
}

#[test]
fn disputes_can_demote_a_silver_provider() {
    let f = setup();
    let provider = register_active_provider(&f);
    record_outcomes(
        &f,
        &provider,
        ProviderOutcome::Attested,
        SILVER_MIN_ATTESTATIONS,
    );
    // One dispute in eleven outcomes is within the 10% Silver allowance.
    record_outcomes(&f, &provider, ProviderOutcome::Disputed, 1);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Silver
    );
    // Two in twelve is not: back to Bronze until the history improves.
    record_outcomes(&f, &provider, ProviderOutcome::Disputed, 1);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Bronze
    );
    record_outcomes(&f, &provider, ProviderOutcome::Attested, 8);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Silver
    );
}

#[test]
fn gold_needs_fifty_attestations_and_a_clean_record() {
    let f = setup();
    let provider = register_active_provider(&f);
    record_outcomes(
        &f,
        &provider,
        ProviderOutcome::Attested,
        GOLD_MIN_ATTESTATIONS - 1,
    );
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Silver
    );
    record_outcomes(&f, &provider, ProviderOutcome::Attested, 1);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Gold
    );
    // Two disputes in 52 outcomes stays within 5%; a third does not, and
    // the provider falls back to Silver rather than Bronze.
    record_outcomes(&f, &provider, ProviderOutcome::Disputed, 2);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Gold
    );
    record_outcomes(&f, &provider, ProviderOutcome::Disputed, 1);
    assert_eq!(
        f.client.get_provider_verification_tier(&provider),
        ProviderVerificationTier::Silver
    );
}

#[test]
fn only_admin_or_verifier_records_outcomes() {
    let f = setup();
    let provider = register_active_provider(&f);
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_record_provider_outcome(&stranger, &provider, &ProviderOutcome::Attested)
            .err()
            .unwrap()
            .unwrap(),
        RegistryError::NotAuthorized
    );
    assert_eq!(
        f.client
            .get_provider_verification_stats(&provider)
            .attestation_count,
        0
    );

    let verifier = Address::generate(&f.env);
    f.client.add_verifier(&f.admin, &verifier);
    let stats = f
        .client
        .record_provider_outcome(&verifier, &provider, &ProviderOutcome::Disputed);
    assert_eq!(stats.dispute_count, 1);
    assert_eq!(stats.tier, ProviderVerificationTier::Bronze);
}

#[test]
fn outcome_counter_overflow_records_nothing() {
    let f = setup();
    let provider = register_active_provider(&f);
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env.storage().persistent().set(
            &DataKey::VerificationStats(provider.clone()),
            &ProviderVerificationStats {
                attestation_count: u32::MAX,
                dispute_count: 0,
                tier: ProviderVerificationTier::Gold,
                updated_at: 7,
            },
        );
    });
    assert_eq!(
        f.client
            .try_record_provider_outcome(&f.admin, &provider, &ProviderOutcome::Attested)
            .err()
            .unwrap()
            .unwrap(),
        RegistryError::MathOverflow
    );
    let stats = f.client.get_provider_verification_stats(&provider);
    assert_eq!(stats.attestation_count, u32::MAX);
    assert_eq!(stats.updated_at, 7);
}

#[test]
fn provider_tier_changed_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client
        .record_provider_outcome(&f.admin, &provider, &ProviderOutcome::Attested);
    let e = one_event(&f);
    assert_layout(
        &e,
        "provider_tier_changed",
        &[ScVal::from(&provider), ScVal::from(&f.admin)],
        &["attestation_count", "dispute_count", "outcome", "tier"],
    );
    assert_eq!(field_u32(&e, "attestation_count"), 1);
    assert_eq!(field_u32(&e, "dispute_count"), 0);
}

// ----- authorisation matrix -----
//
// One row per public function: the exact signer it must demand, and nothing
// else. The host records one entry per address a `require_auth()` was made
// for during an invocation, so comparing `env.auths()` with the expected
// signer catches both kinds of mistake:
//
//   * a missing `require_auth()` — anyone can act for another party, and
//   * an extra `require_auth()` — every caller has to collect a signature
//     nobody needs, or the call cannot be made at all.
//
// The table in `docs/developers/contracts.md` is the rendered form of this
// same list, and `authorisation_table_in_the_docs_matches_the_matrix` fails
// when the two drift.
//
// What breaks if this is wrong: an authorisation hole here is the difference
// between "an admin activates a clinic" and "anyone activates any clinic".

extern crate std;

use soroban_sdk::testutils::storage::Persistent as _;
use soroban_sdk::testutils::Events as _;
use soroban_sdk::xdr::{ContractEvent, ContractEventBody, ScVal};

use crate::DataKey;

const CONSULT: u32 = 101;
const PRICE: i128 = 30_000_000;

/// A plain fixture plus the three addresses the matrix needs. They are
/// generated here rather than in `setup()` so that every other test keeps the
/// same generated addresses — and therefore the same snapshots.
struct AuthFixture {
    f: Fixture,
    /// Activated by the rows that need a live provider.
    provider: Address,
    /// Never registered: `register_provider` needs a fresh owner.
    new_provider: Address,
    /// Never used as admin: the nominee for the `accept_admin` row.
    new_admin: Address,
}

impl AuthFixture {
    fn new() -> Self {
        let f = setup();
        let provider = Address::generate(&f.env);
        let new_provider = Address::generate(&f.env);
        let new_admin = Address::generate(&f.env);
        Self {
            f,
            provider,
            new_provider,
            new_admin,
        }
    }
}

/// Enables registration deposits payable in a freshly minted test asset and
/// funds `owner` with exactly `amount`, so the deposit-taking path in
/// `register_provider` can run under test. The admin doubles as the rejection
/// fee account.
/// How the docs name a signer, and where the fixture keeps that address.
#[derive(Clone, Copy)]
struct Signer {
    label: &'static str,
    address: fn(&AuthFixture) -> Address,
}

/// The signers a function must demand.
#[derive(Clone, Copy)]
enum Auth {
    Signer(Signer),
    /// No signature at all; the note says why (a view, a one-shot setup, or a
    /// deliberately permissionless call).
    Free(&'static str),
}

impl Auth {
    fn label(&self) -> &'static str {
        match self {
            Auth::Signer(signer) => signer.label,
            Auth::Free(note) => note,
        }
    }
}

struct AuthCase {
    function: &'static str,
    auth: Auth,
}

const fn signer(label: &'static str, address: fn(&AuthFixture) -> Address) -> Auth {
    Auth::Signer(Signer { label, address })
}

fn admin_addr(f: &AuthFixture) -> Address {
    f.f.admin.clone()
}

fn provider_addr(f: &AuthFixture) -> Address {
    f.provider.clone()
}

fn new_provider_addr(f: &AuthFixture) -> Address {
    f.new_provider.clone()
}

fn new_admin_addr(f: &AuthFixture) -> Address {
    f.new_admin.clone()
}

/// Uploads the smallest wasm the host accepts — a header and the environment
/// metadata section — for calls that only need a hash that is on the ledger.
fn empty_wasm(env: &Env) -> BytesN<32> {
    let mut wasm = std::vec::Vec::from(*b"\0asm\x01\0\0\0\0\x1e\x11contractenvmetav0");
    wasm.extend([0, 0, 0, 0, 0, 0, 0, 23, 0, 0, 0, 0]);
    env.deployer()
        .upload_contract_wasm(soroban_sdk::Bytes::from_slice(env, &wasm))
}

/// Every public function of the registry, in declaration order.
const AUTH_MATRIX: &[AuthCase] = &[
    AuthCase {
        function: "initialize",
        auth: Auth::Free("none (one-shot)"),
    },
    AuthCase {
        function: "set_registration_deposit",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "registration_deposit",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "register_provider",
        auth: signer("`owner`", new_provider_addr),
    },
    AuthCase {
        function: "register_providers_batch",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "update_provider",
        auth: signer("`owner`", provider_addr),
    },
    AuthCase {
        function: "update_provider_category",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "set_provider_region",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "set_provider_status",
        auth: signer("`caller`", admin_addr),
    },
    AuthCase {
        function: "set_verification_evidence",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "retire",
        auth: signer("`owner`", provider_addr),
    },
    AuthCase {
        function: "propose_owner",
        auth: signer("`owner`", provider_addr),
    },
    AuthCase {
        function: "accept_owner",
        auth: signer("`new_owner`", new_provider_addr),
    },
    AuthCase {
        function: "resolve_provider",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "upsert_service",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "remove_service",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "schedule_service_price",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "set_service_available",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "set_capacity",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "set_service_capacity",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "add_attester",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "remove_attester",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "propose_admin",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "accept_admin",
        auth: signer("`new_admin`", new_admin_addr),
    },
    AuthCase {
        function: "add_category",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "deprecate_category",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "set_category_gate",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "record_provider_outcome",
        auth: signer("`caller`", admin_addr),
    },
    AuthCase {
        function: "providers_in",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "set_provider_tags",
        auth: signer("`provider_addr`", provider_addr),
    },
    AuthCase {
        function: "get_provider_tags",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "providers_by_tag",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "set_region",
        auth: signer("`owner`", provider_addr),
    },
    AuthCase {
        function: "get_region",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "providers_in_region",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_admin",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_pending_admin",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_provider",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_provider_region",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "list_providers",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "provider_counts",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "is_active_provider",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_provider_country",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_category",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "is_category_active",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_provider_verification_stats",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_provider_verification_tier",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_service",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_services",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_service_price",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_upcoming_price",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "is_service_available",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "is_attester",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "list_attesters",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_capacity",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_service_capacity",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "add_verifier",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "remove_verifier",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "is_verifier",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "deactivation_grace_until",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "set_voucher_contract",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "get_voucher_contract",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "record_attestation",
        auth: signer("`voucher`", provider_addr),
    },
    AuthCase {
        function: "record_dispute_upheld",
        auth: signer("`voucher`", provider_addr),
    },
    AuthCase {
        function: "record_rating",
        auth: signer("`voucher`", provider_addr),
    },
    AuthCase {
        function: "attester_stats",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "provider_rating",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_storage_version",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "upgrade",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "migrate",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "version",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "contract_info",
        auth: Auth::Free("none (view)"),
    },
];

/// The signers the host recorded for the invocation that just ran.
fn recorded_auths(env: &Env) -> std::vec::Vec<Address> {
    env.auths()
        .into_iter()
        .map(|(address, _)| address)
        .collect()
}

/// What one successful call demanded and touched.
struct CaseRun {
    auths: std::vec::Vec<Address>,
    /// In-memory ledger entries read by the last top-level invocation.
    reads: u32,
    /// Ledger entries written by the last top-level invocation.
    writes: u32,
    cpu: u64,
    mem: u64,
}

fn case_run(env: &Env) -> CaseRun {
    let resources = env.cost_estimate().resources();
    let budget = env.cost_estimate().budget();
    CaseRun {
        auths: recorded_auths(env),
        reads: resources.memory_read_entries,
        writes: resources.write_entries,
        cpu: budget.cpu_instruction_cost(),
        mem: budget.memory_bytes_cost(),
    }
}

/// Runs `function` in the state that makes it a valid call, so the only thing
/// under test is who it demands. Every arm leaves the function under test as
/// the last invocation, which is what `env.auths()` and the resource meter
/// report.
fn run_case(f: &AuthFixture, function: &str) -> CaseRun {
    let env = &f.f.env;
    let client = &f.f.client;
    let label = |text: &'static str| String::from_str(env, text);
    let upsert = || {
        client.upsert_service(
            &f.provider,
            &CONSULT,
            &label("Consult"),
            &PRICE,
            &None::<String>,
        )
    };

    match function {
        // One-shot setup needs a fresh contract, so it cannot share the
        // fixture: assert on an env that has never been initialised.
        "initialize" => {
            let env = Env::default();
            env.mock_all_auths();
            let address = env.register(Registry, ());
            RegistryClient::new(&env, &address).initialize(&Address::generate(&env));
            return case_run(&env);
        }
        "set_registration_deposit" => {
            client.set_registration_deposit(&f.f.admin, &f.provider, &5, &f.new_provider);
        }
        "registration_deposit" => {
            client.registration_deposit();
        }
        "register_provider" => {
            configure_deposit(&f.f, &f.new_provider, 5);
            client.register_provider(
                &f.new_provider,
                &label("Lagos Clinic"),
                &label("NG"),
                &ProviderCategory::Clinic,
            );
        }
        "update_provider" => {
            activate(&f.f, &f.provider);
            client.update_provider(&f.provider, &label("Renamed Clinic"), &label("KE"));
        }
        "add_verifier" => {
            client.add_verifier(&f.f.admin, &f.new_provider);
        }
        "remove_verifier" => {
            client.add_verifier(&f.f.admin, &f.new_provider);
            client.remove_verifier(&f.f.admin, &f.new_provider);
        }
        "is_verifier" => {
            client.is_verifier(&f.provider);
        }
        "set_voucher_contract" => {
            client.set_voucher_contract(&f.f.admin, &f.provider);
        }
        "get_voucher_contract" => {
            client.get_voucher_contract();
        }
        "record_attestation" => {
            client.set_voucher_contract(&f.f.admin, &f.provider);
            client.record_attestation(&f.provider, &f.new_provider, &1);
        }
        "record_dispute_upheld" => {
            client.set_voucher_contract(&f.f.admin, &f.provider);
            client.record_dispute_upheld(&f.provider, &f.new_provider, &1);
        }
        "record_rating" => {
            activate(&f.f, &f.provider);
            client.set_voucher_contract(&f.f.admin, &f.provider);
            client.record_rating(&f.provider, &f.new_provider, &f.provider, &1, &5);
        }
        "attester_stats" => {
            client.attester_stats(&f.provider);
        }
        "provider_rating" => {
            client.provider_rating(&f.provider);
        }
        "get_storage_version" => {
            client.get_storage_version();
        }
        "upgrade" => {
            client.upgrade(&f.f.admin, &empty_wasm(env));
        }
        "migrate" => {
            client.migrate(&f.f.admin);
        }
        "register_providers_batch" => {
            client.register_providers_batch(
                &f.f.admin,
                &Vec::from_array(
                    env,
                    [ProviderRegistration {
                        owner: f.new_provider.clone(),
                        name: label("Lagos Clinic"),
                        country: label("NG"),
                        category: ProviderCategory::Clinic,
                    }],
                ),
            );
        }
        "update_provider_category" => {
            activate(&f.f, &f.provider);
            client.update_provider_category(&f.provider, &ProviderCategory::Pharmacy);
        }
        "set_provider_region" => {
            activate(&f.f, &f.provider);
            client.set_provider_region(&f.provider, &label("LA"));
        }
        "set_provider_status" => {
            configure_deposit(&f.f, &f.provider, 5);
            client.register_provider(
                &f.provider,
                &label("Lagos Clinic"),
                &label("NG"),
                &ProviderCategory::Clinic,
            );
            client.set_provider_status(
                &f.f.admin,
                &f.provider,
                &ProviderStatus::Active,
                &REASON_VERIFIED,
            );
        }
        "set_verification_evidence" => {
            activate(&f.f, &f.provider);
            let hash = BytesN::from_array(env, &[42u8; 32]);
            client.set_verification_evidence(&f.f.admin, &f.provider, &hash);
        }
        "retire" => {
            configure_deposit(&f.f, &f.provider, 5);
            client.register_provider(
                &f.provider,
                &label("Lagos Clinic"),
                &label("NG"),
                &ProviderCategory::Clinic,
            );
            client.retire(&f.provider, &REASON_VERIFIED);
        }
        "propose_owner" => {
            activate(&f.f, &f.provider);
            client.propose_owner(&f.provider, &f.new_provider);
        }
        "accept_owner" => {
            activate(&f.f, &f.provider);
            client.propose_owner(&f.provider, &f.new_provider);
            client.accept_owner(&f.new_provider);
        }
        "resolve_provider" => {
            activate(&f.f, &f.provider);
            client.resolve_provider(&f.provider);
        }
        "upsert_service" => {
            activate(&f.f, &f.provider);
            upsert();
        }
        "remove_service" => {
            activate(&f.f, &f.provider);
            upsert();
            client.remove_service(&f.provider, &CONSULT);
        }
        "schedule_service_price" => {
            activate(&f.f, &f.provider);
            upsert();
            client.schedule_service_price(
                &f.provider,
                &CONSULT,
                &PRICE,
                &MIN_PRICE_NOTICE_SECS,
                &false,
            );
        }
        "get_upcoming_price" => {
            activate(&f.f, &f.provider);
            upsert();
            client.get_upcoming_price(&f.provider, &CONSULT);
        }
        "set_service_available" => {
            activate(&f.f, &f.provider);
            upsert();
            client.set_service_available(&f.provider, &CONSULT, &false);
        }
        "set_capacity" => {
            activate(&f.f, &f.provider);
            client.set_capacity(&f.provider, &5);
        }
        "set_service_capacity" => {
            activate(&f.f, &f.provider);
            upsert();
            client.set_service_capacity(&f.provider, &CONSULT, &5);
        }
        "get_capacity" => {
            client.get_capacity(&f.provider);
        }
        "get_service_capacity" => {
            client.get_service_capacity(&f.provider, &CONSULT);
        }
        "add_attester" => {
            client.add_attester(&f.f.admin, &f.new_provider);
        }
        "remove_attester" => {
            client.add_attester(&f.f.admin, &f.new_provider);
            client.remove_attester(&f.f.admin, &f.new_provider);
        }
        "propose_admin" => {
            client.propose_admin(&f.f.admin, &f.new_admin);
        }
        "accept_admin" => {
            client.propose_admin(&f.f.admin, &f.new_admin);
            client.accept_admin(&f.new_admin);
        }
        "add_category" => {
            client.add_category(&f.f.admin, &1u32, &label("Consultation"));
        }
        "deprecate_category" => {
            client.add_category(&f.f.admin, &1u32, &label("Consultation"));
            client.deprecate_category(&f.f.admin, &1u32);
        }
        "set_category_gate" => {
            client.set_category_gate(&f.f.admin, &true);
        }
        "record_provider_outcome" => {
            activate(&f.f, &f.provider);
            client.record_provider_outcome(&f.f.admin, &f.provider, &ProviderOutcome::Attested);
        }
        "providers_in" => {
            activate(&f.f, &f.provider);
            client.providers_in(&String::from_str(env, "NG"), &0u32, &10u32);
        }
        "set_provider_tags" => {
            activate(&f.f, &f.provider);
            let mut tags = soroban_sdk::Vec::new(env);
            tags.push_back(String::from_str(env, "maternity"));
            client.set_provider_tags(&f.provider, &tags);
        }
        "get_provider_tags" => {
            client.get_provider_tags(&f.provider);
        }
        "providers_by_tag" => {
            activate(&f.f, &f.provider);
            client.providers_by_tag(&String::from_str(env, "maternity"), &0u32, &10u32);
        }
        "set_region" => {
            activate(&f.f, &f.provider);
            client.set_region(&f.provider, &Some(label("ss0y")));
        }
        "get_region" => {
            client.get_region(&f.provider);
        }
        "providers_in_region" => {
            activate(&f.f, &f.provider);
            client.providers_in_region(
                &String::from_str(env, "NG"),
                &String::from_str(env, "ss"),
                &0u32,
                &10u32,
            );
        }
        "get_admin" => {
            client.get_admin();
        }
        "get_pending_admin" => {
            client.get_pending_admin();
        }
        "get_provider" => {
            activate(&f.f, &f.provider);
            client.get_provider(&f.provider);
        }
        "get_provider_region" => {
            client.get_provider_region(&f.provider);
        }
        "list_providers" => {
            client.list_providers(&0u32, &10u32);
        }
        "list_attesters" => {
            client.list_attesters(&0u32, &10u32);
        }
        "provider_counts" => {
            client.provider_counts();
        }
        "is_active_provider" => {
            activate(&f.f, &f.provider);
            client.is_active_provider(&f.provider);
        }
        "get_provider_country" => {
            activate(&f.f, &f.provider);
            client.get_provider_country(&f.provider);
        }
        "get_category" => {
            client.add_category(&f.f.admin, &1u32, &label("Consultation"));
            client.get_category(&1u32);
        }
        "is_category_active" => {
            client.is_category_active(&1u32);
        }
        "get_provider_verification_stats" => {
            activate(&f.f, &f.provider);
            client.get_provider_verification_stats(&f.provider);
        }
        "get_provider_verification_tier" => {
            activate(&f.f, &f.provider);
            client.get_provider_verification_tier(&f.provider);
        }
        "get_service" => {
            activate(&f.f, &f.provider);
            upsert();
            client.get_service(&f.provider, &CONSULT);
        }
        "get_services" => {
            activate(&f.f, &f.provider);
            upsert();
            client.get_services(&f.provider, &Vec::from_array(env, [CONSULT]));
        }
        "get_service_price" => {
            activate(&f.f, &f.provider);
            upsert();
            client.get_service_price(&f.provider, &CONSULT);
        }
        "is_service_available" => {
            activate(&f.f, &f.provider);
            upsert();
            client.is_service_available(&f.provider, &CONSULT);
        }
        "is_attester" => {
            client.is_attester(&f.provider);
        }
        "deactivation_grace_until" => {
            client.deactivation_grace_until(&f.provider);
        }
        "version" => {
            client.version();
        }
        "contract_info" => {
            client.contract_info();
        }
        other => {
            panic!("no call is defined for `{other}`, so the matrix test cannot check it")
        }
    }

    case_run(env)
}

fn assert_demands(f: &AuthFixture, case: &AuthCase, got: &[Address]) {
    match case.auth {
        Auth::Signer(signer) => {
            let expected = (signer.address)(f);
            assert_eq!(
                got.len(),
                1,
                "`{}` must demand exactly one signer ({}), but the host recorded {}: \
                 a missing require_auth() lets anyone act for another party, and an \
                 extra one makes every caller collect a signature nobody needs",
                case.function,
                signer.label,
                got.len(),
            );
            assert_eq!(
                got[0], expected,
                "`{}` demands a different signer than the documented {}. \
                 Changing this line without changing the contract means the contract \
                 is not checking who it claims to check",
                case.function, signer.label,
            );
        }
        Auth::Free(note) => assert!(
            got.is_empty(),
            "`{}` is documented as {note}, but it demanded {} signature(s). \
             If that is intentional the function is no longer permissionless, and \
             every caller has to change",
            case.function,
            got.len(),
        ),
    }
}

#[test]
fn authorisation_matrix_matches_every_public_function() {
    for case in AUTH_MATRIX {
        let f = AuthFixture::new();
        let run = run_case(&f, case.function);
        assert_demands(&f, case, &run.auths);
    }
}

const ENTRYPOINT_CPU_BUDGET: u64 = 100_000_000;
const ENTRYPOINT_MEM_BUDGET: u64 = 40_000_000;

#[test]
fn entrypoint_cost_budgets_match_the_authorisation_matrix() {
    for case in AUTH_MATRIX {
        let f = AuthFixture::new();
        let run = run_case(&f, case.function);
        assert!(
            run.cpu <= ENTRYPOINT_CPU_BUDGET,
            "`{}` used {} CPU instructions (budget {ENTRYPOINT_CPU_BUDGET})",
            case.function,
            run.cpu,
        );
        assert!(
            run.mem <= ENTRYPOINT_MEM_BUDGET,
            "`{}` used {} memory bytes (budget {ENTRYPOINT_MEM_BUDGET})",
            case.function,
            run.mem,
        );
    }
}

/// The rows of the authorisation table in `docs/developers/contracts.md` for
/// one contract, as written.
fn doc_rows<'a>(docs: &'a str, contract: &str) -> std::vec::Vec<&'a str> {
    let heading = if contract == "faucet" {
        "## faucet (testnet only)\n".to_string()
    } else {
        std::format!("## {contract}\n")
    };
    let start = docs
        .find(&heading)
        .unwrap_or_else(|| panic!("contracts.md has no `{contract}` section"));
    let section = &docs[start..];
    let start = section
        .find("### Authorisation matrix")
        .unwrap_or_else(|| panic!("the `{contract}` section has no authorisation matrix"));
    let section = &section[start..];
    let end = find_section_end(section);
    section[..end]
        .lines()
        .filter(|line| line.starts_with("| `"))
        .collect()
}

fn find_section_end(section: &str) -> usize {
    let mut end = section.len();
    if let Some(pos) = section.find("\n### ") {
        end = end.min(pos);
    }
    if let Some(pos) = section.find("\n## ") {
        end = end.min(pos);
    }
    if let Some(pos) = section.find("\n---") {
        end = end.min(pos);
    }
    end
}

#[test]
fn authorisation_table_in_the_docs_matches_the_matrix() {
    const DOCS: &str = include_str!("../../../docs/developers/contracts.md");

    let rows = doc_rows(DOCS, "registry");
    assert_eq!(
        rows.len(),
        AUTH_MATRIX.len(),
        "docs/developers/contracts.md documents {} registry functions but the matrix has {}",
        rows.len(),
        AUTH_MATRIX.len(),
    );
    for case in AUTH_MATRIX {
        let want = std::format!("| `{}` | {} |", case.function, case.auth.label());
        assert!(
            rows.contains(&want.as_str()),
            "docs/developers/contracts.md is missing the row `{want}`. \
             Regenerate the table from AUTH_MATRIX so the documented signer is the \
             one the tests prove",
        );
    }
}

// ----- storage read and write counts -----
//
// Entry counts drive fees and the resource limits a transaction can hit. This
// table is generated by running every row of `AUTH_MATRIX` once in the state
// that makes the call valid, and recording the host's metered ledger entries.
//
// The test fails when a count changes: an increase is a cost regression, and a
// decrease still means the committed table is stale. Regenerate intentionally
// with `just storage-counts` (or `./scripts/refresh-storage-counts.sh`) and
// explain the change in the pull request.
//
// What breaks if this is wrong: a new storage read or write in a hot path is
// invisible until a real transaction hits the network's entry limit.

const STORAGE_COUNTS_FILE: &str = "storage-counts.md";

fn storage_counts_table() -> std::string::String {
    let mut table = std::string::String::from(
        "# Storage reads and writes per public entry point\n\
         \n\
         Generated by `just storage-counts` from `AUTH_MATRIX` in this crate. \
         Reads are `memory_read_entries` and writes are `write_entries` from \
         `Env::cost_estimate().resources()` after one successful call. Update \
         the table in the same pull request as an intentional change.\n\
         \n\
         | Function | Reads | Writes |\n\
         | --- | --- | --- |\n",
    );
    for case in AUTH_MATRIX {
        let f = AuthFixture::new();
        let run = run_case(&f, case.function);
        table.push_str(&std::format!(
            "| `{}` | {} | {} |\n",
            case.function,
            run.reads,
            run.writes,
        ));
    }
    table
}

#[test]
fn storage_counts_match_the_committed_table() {
    let table = storage_counts_table();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(STORAGE_COUNTS_FILE);
    if std::env::var_os("UPDATE_STORAGE_COUNTS").is_some() {
        std::fs::write(&path, &table).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing; regenerate it with `just storage-counts`",
            path.display()
        )
    });
    assert_eq!(
        committed, table,
        "storage reads or writes changed for a registry entry point. If the change is \
         intentional, run `just storage-counts` and explain the new cost in the pull \
         request; if it is not, the call is doing more ledger work than it used to",
    );
}

// ----- event snapshots -----
//
// Events are an API for the indexer in `sci-healthcare-backend`, which decodes
// them by event name and field name. These tests read the decoded XDR event
// the contract publishes — the same bytes an indexer reads — and pin both the
// topic list and the data map for every function that emits one.
//
// What breaks if this is wrong: a renamed or moved field silently turns into
// `undefined` in the indexer, and every consumer of the read API loses data.

/// The single event published by the last invocation, from this contract.
fn one_event(f: &Fixture) -> ContractEvent {
    let events = f.env.events().all().filter_by_contract(&f.client.address);
    let list = events.events();
    assert_eq!(
        list.len(),
        1,
        "expected the invocation to publish exactly one registry event, got {:?}",
        list,
    );
    list[0].clone()
}

/// Topics of the event, as published (topic 0 is the event name).
fn topics(e: &ContractEvent) -> &[ScVal] {
    match &e.body {
        ContractEventBody::V0(v0) => &v0.topics,
    }
}

/// The event's data map, or `None` when it is not a map.
fn data(e: &ContractEvent) -> Option<&soroban_sdk::xdr::VecM<soroban_sdk::xdr::ScMapEntry>> {
    match &e.body {
        ContractEventBody::V0(v0) => match &v0.data {
            ScVal::Map(Some(map)) => Some(map),
            _ => None,
        },
    }
}

fn symbol(v: &ScVal) -> Option<&str> {
    match v {
        ScVal::Symbol(s) => (&s.0).try_into().ok(),
        _ => None,
    }
}

/// The data-map keys, in the order the map carries them (an XDR map is
/// sorted by key, so this is stable).
fn field_names(e: &ContractEvent) -> std::vec::Vec<&str> {
    data(e)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| symbol(&entry.key))
                .collect()
        })
        .unwrap_or_default()
}

/// One field of the data map, with a descriptive failure when it is missing.
fn field(e: &ContractEvent, name: &str) -> ScVal {
    let entries = data(e).unwrap_or_else(|| panic!("event data is not a map: {e:?}"));
    let found = entries
        .iter()
        .find(|entry| symbol(&entry.key) == Some(name))
        .unwrap_or_else(|| {
            let keys = field_names(e);
            panic!(
                "event has no `{name}` field; its fields are {keys:?}. \
                 The indexer in sci-healthcare-backend decodes by field name \
                 (TOPIC_FIELDS in sci-healthcare-backend/src/stellar/events.ts)",
            )
        });
    found.val.clone()
}

fn field_address(env: &Env, e: &ContractEvent, name: &str) -> Address {
    use soroban_sdk::TryFromVal;

    let value = field(e, name);
    match &value {
        ScVal::Address(_) => Address::try_from_val(env, &value)
            .unwrap_or_else(|_| panic!("event field `{name}` is not a usable address: {value:?}")),
        other => panic!("event field `{name}` is {other:?}, want an address"),
    }
}

fn field_u32(e: &ContractEvent, name: &str) -> u32 {
    match field(e, name) {
        ScVal::U32(v) => v,
        other => panic!("event field `{name}` is {other:?}, want u32"),
    }
}

fn field_u64(e: &ContractEvent, name: &str) -> u64 {
    match field(e, name) {
        ScVal::U64(v) => v,
        other => panic!("event field `{name}` is {other:?}, want u64"),
    }
}

fn field_i128(e: &ContractEvent, name: &str) -> i128 {
    match field(e, name) {
        ScVal::I128(parts) => i128::from(&parts),
        other => panic!("event field `{name}` is {other:?}, want i128"),
    }
}

fn field_text(e: &ContractEvent, name: &str) -> std::string::String {
    match field(e, name) {
        ScVal::String(s) => {
            let text: &str = (&s.0).try_into().expect("event string field is not UTF-8");
            text.into()
        }
        other => panic!("event field `{name}` is {other:?}, want a string"),
    }
}

/// Golden-checks `event`'s XDR against the committed fixture at
/// `fixtures/event_xdr/<name>.hex`. Regenerate after an intentional change
/// with `UPDATE_EVENT_XDR_FIXTURES=1 cargo test -p sci-registry`.
fn golden(name: &str, event: &ContractEvent) {
    sci_common::testutils::event_xdr_fixture::check_event_xdr(
        env!("CARGO_MANIFEST_DIR"),
        name,
        event,
    );
}

/// Asserts the event name (topic 0), the extra topics, and the exact set of
/// data fields. Failing here means the layout an indexer reads has changed.
fn assert_layout(e: &ContractEvent, name: &str, extra_topics: &[ScVal], fields: &[&str]) {
    let published = topics(e);
    assert_eq!(
        published.len(),
        1 + extra_topics.len(),
        "event `{name}` publishes {} topics, expected {}. Topic 0 is the event \
         name and the rest are the #[topic] fields; moving a field between the \
         topic list and the data map is a breaking change for the indexer in \
         sci-healthcare-backend",
        published.len(),
        1 + extra_topics.len(),
    );
    assert_eq!(
        symbol(&published[0]),
        Some(name),
        "topic 0 names the event; renaming it breaks the decoder in \
         sci-healthcare-backend/src/stellar/events.ts",
    );
    for (index, want) in extra_topics.iter().enumerate() {
        assert_eq!(
            &published[index + 1],
            want,
            "topic {} of `{name}` changed; the indexer matches topics by position, \
             so this needs a matching change in sci-healthcare-backend/src/stellar/events.ts",
            index + 1,
        );
    }

    let mut want_fields: std::vec::Vec<&str> = fields.to_vec();
    want_fields.sort_unstable();
    assert_eq!(
        field_names(e),
        want_fields,
        "the data map of `{name}` changed. This is the layout the indexer decodes \
         (TOPIC_FIELDS in sci-healthcare-backend/src/stellar/events.ts); \
         update the decoder in the same change set or restore the field",
    );
}

#[test]
fn initialized_event_snapshot() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let address = env.register(Registry, ());
    RegistryClient::new(&env, &address).initialize(&admin);

    let events = env.events().all().filter_by_contract(&address);
    let list = events.events();
    assert_eq!(list.len(), 1, "initialize publishes one event");
    let e = list[0].clone();

    assert_layout(&e, "initialized", &[], &["admin"]);
    assert_eq!(field_address(&env, &e, "admin"), admin);
    golden("initialized", &e);
}

#[test]
fn provider_registered_event_snapshot() {
    let f = setup();
    f.env.ledger().with_mut(|li| li.timestamp = 1_700_000_000);
    let provider = Address::generate(&f.env);

    f.client.register_provider(
        &provider,
        &String::from_str(&f.env, "Lagos Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );

    let e = one_event(&f);
    assert_layout(
        &e,
        "provider_registered",
        &[ScVal::from(&provider)],
        &["name", "country", "registered_at", "category"],
    );
    assert_eq!(field_text(&e, "name"), "Lagos Clinic");
    assert_eq!(field_text(&e, "country"), "NG");
    assert_eq!(field_u64(&e, "registered_at"), 1_700_000_000);
    assert_eq!(field_u32(&e, "category"), 0);
    golden("provider_registered", &e);
}

#[test]
fn provider_category_changed_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);

    f.client
        .update_provider_category(&provider, &ProviderCategory::Pharmacy);

    let e = one_event(&f);
    assert_layout(
        &e,
        "provider_category_changed",
        &[ScVal::from(&provider)],
        &["category"],
    );
    assert_eq!(field_u32(&e, "category"), 1);
    golden("provider_category_changed", &e);
}

#[test]
fn provider_tags_updated_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);
    let tags = Vec::from_array(
        &f.env,
        [
            String::from_str(&f.env, "Paediatrics"),
            String::from_str(&f.env, "lab-services"),
        ],
    );

    f.client.set_provider_tags(&provider, &tags);

    let e = one_event(&f);
    assert_layout(
        &e,
        "provider_tags_updated",
        &[ScVal::from(&provider)],
        &["tags"],
    );
    match field(&e, "tags") {
        ScVal::Vec(Some(items)) => {
            assert_eq!(items.len(), 2);
        }
        other => panic!("event field `tags` is {other:?}, want a vec"),
    }
}

#[test]
fn provider_status_changed_event_snapshot() {
    let f = setup();
    f.env.ledger().with_mut(|li| li.timestamp = START);
    let provider = register_active_provider(&f);

    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );

    let events = f.env.events().all().filter_by_contract(&f.client.address);
    let list = events.events();
    let e = list
        .iter()
        .find(|event| symbol(&topics(event)[0]) == Some("provider_status_changed"))
        .expect("the status change publishes provider_status_changed")
        .clone();
    assert_layout(
        &e,
        "provider_status_changed",
        &[ScVal::from(&provider)],
        &["reason_code", "status"],
    );
    // Unit enum with explicit discriminants: Suspended is 2.
    assert_eq!(field_u32(&e, "status"), 2);
    assert_eq!(field_u32(&e, "reason_code"), REASON_SUSPENDED_WHILE_TESTING);

    let grace = list
        .iter()
        .find(|event| symbol(&topics(event)[0]) == Some("deactivation_grace_started"))
        .expect("deactivation publishes deactivation_grace_started")
        .clone();
    assert_layout(
        &grace,
        "deactivation_grace_started",
        &[ScVal::from(&provider)],
        &["deactivated_at", "grace_until"],
    );
    assert_eq!(field_u64(&grace, "deactivated_at"), START);
    assert_eq!(
        field_u64(&grace, "grace_until"),
        START + crate::DEACTIVATION_GRACE_SECS
    );
}

#[test]
fn verification_evidence_set_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);
    let hash = BytesN::from_array(&f.env, &[7u8; 32]);

    f.client
        .set_verification_evidence(&f.admin, &provider, &hash);

    let e = one_event(&f);
    assert_layout(
        &e,
        "verification_evidence_set",
        &[ScVal::from(&provider)],
        &["evidence_hash"],
    );
    golden("verification_evidence_set", &e);
}

#[test]
fn service_upserted_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);

    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );

    let e = one_event(&f);
    assert_layout(
        &e,
        "service_upserted",
        &[ScVal::from(&provider), ScVal::U32(CONSULT)],
        &["label", "price"],
    );
    assert_eq!(field_text(&e, "label"), "Outpatient consult");
    assert_eq!(field_i128(&e, "price"), PRICE);
    golden("service_upserted", &e);
}

#[test]
fn service_removed_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );

    f.client.remove_service(&provider, &CONSULT);

    let e = one_event(&f);
    assert_layout(&e, "service_removed", &[ScVal::from(&provider)], &["code"]);
    assert_eq!(field_u32(&e, "code"), CONSULT);
    golden("service_removed", &e);
}

#[test]
fn service_price_scheduled_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );

    f.client.schedule_service_price(
        &provider,
        &CONSULT,
        &(PRICE * 2),
        &MIN_PRICE_NOTICE_SECS,
        &false,
    );

    let e = one_event(&f);
    assert_layout(
        &e,
        "service_price_scheduled",
        &[ScVal::from(&provider), ScVal::U32(CONSULT)],
        &["price", "effective_at"],
    );
    assert_eq!(field_i128(&e, "price"), PRICE * 2);
    assert_eq!(field_u64(&e, "effective_at"), MIN_PRICE_NOTICE_SECS);
    golden("service_price_scheduled", &e);
}

#[test]
fn service_availability_changed_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );

    f.client.set_service_available(&provider, &CONSULT, &false);

    let e = one_event(&f);
    assert_layout(
        &e,
        "service_availability_changed",
        &[ScVal::from(&provider), ScVal::U32(CONSULT)],
        &["available"],
    );
    assert_eq!(field(&e, "available"), ScVal::Bool(false));
    golden("service_availability_changed", &e);
}

#[test]
fn attester_added_event_snapshot() {
    let f = setup();
    let attester = Address::generate(&f.env);

    f.client.add_attester(&f.admin, &attester);

    let e = one_event(&f);
    // Only topic fields: the data map carries nothing.
    assert_layout(&e, "attester_added", &[ScVal::from(&attester)], &[]);
    golden("attester_added", &e);
}

#[test]
fn attester_removed_event_snapshot() {
    let f = setup();
    let attester = Address::generate(&f.env);
    f.client.add_attester(&f.admin, &attester);

    f.client.remove_attester(&f.admin, &attester);

    let e = one_event(&f);
    assert_layout(&e, "attester_removed", &[ScVal::from(&attester)], &[]);
    golden("attester_removed", &e);
}

#[test]
fn admin_proposed_event_snapshot() {
    let f = setup();
    let new_admin = Address::generate(&f.env);

    f.client.propose_admin(&f.admin, &new_admin);

    let e = one_event(&f);
    assert_layout(
        &e,
        "admin_proposed",
        &[ScVal::from(&f.admin)],
        &["pending_admin"],
    );
    assert_eq!(field_address(&f.env, &e, "pending_admin"), new_admin);
    golden("admin_proposed", &e);
}

#[test]
fn admin_changed_event_snapshot() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &new_admin);

    f.client.accept_admin(&new_admin);

    let e = one_event(&f);
    // `new_admin` is data, not a topic: an indexer reading it from the topic
    // list gets undefined, so the layout is pinned here.
    assert_layout(&e, "admin_changed", &[], &["new_admin"]);
    assert_eq!(field_address(&f.env, &e, "new_admin"), new_admin);
    golden("admin_changed", &e);
}

// ----- storage lifetime (TTL) -----
//
// Soroban archives persistent entries whose TTL lapses. The contracts extend
// TTL on every persistent read and write, and these tests jump the ledger far
// enough to prove it:
//
//   * entries touched by normal use are still readable, and get a fresh
//     90-day TTL once they drop below the 30-day threshold, and
//   * an entry nobody touches lapses at day 90 and is restored by the host on
//     the next read instead of being lost (see
//     docs/developers/contracts.md#storage-lifetime-ttl for what that costs).
//
// What breaks if this is wrong: a clinic whose registration lapses cannot be
// paid, and restoring the entry is a fee the user did not expect.

const DAY_IN_LEDGERS: u32 = 17_280;
const NINETY_DAYS: u32 = 90 * DAY_IN_LEDGERS;

fn advance_days(f: &Fixture, days: u32) {
    f.env.ledger().with_mut(|li| {
        li.sequence_number += days * DAY_IN_LEDGERS;
        li.timestamp += u64::from(days) * 24 * 60 * 60;
    });
}

fn provider_ttl(f: &Fixture, provider: &Address) -> u32 {
    let contract = f.client.address.clone();
    let key = DataKey::Provider(provider.clone());
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

// ----- clinic capacity -----

#[test]
fn capacity_changed_event_snapshot() {
    let f = setup();
    let provider = register_active_provider(&f);

    f.client.set_capacity(&provider, &12);

    let e = one_event(&f);
    assert_layout(
        &e,
        "capacity_changed",
        &[ScVal::from(&provider)],
        &["max_outstanding"],
    );
    assert_eq!(field_u32(&e, "max_outstanding"), 12);
    golden("capacity_changed", &e);
}

#[test]
fn service_capacity_changed_event_snapshot() {
    let f = setup();
    let provider = priced_service(&f);

    f.client.set_service_capacity(&provider, &CONSULT, &4);

    let e = one_event(&f);
    assert_layout(
        &e,
        "service_capacity_changed",
        &[ScVal::from(&provider), ScVal::U32(CONSULT)],
        &["max_active"],
    );
    assert_eq!(field_u32(&e, "max_active"), 4);
}

// ----- country codes -----
//
// The app and the indexer group clinics by country code, so the registry
// accepts only what can be a country: two ASCII uppercase letters. What
// breaks if this is wrong: "ng" and "NG" showing up as two countries, or
// junk codes breaking the filter entirely.
//
// Checking against the full ISO list is an off-chain concern; the shape is
// not.

// ----- status transitions -----
//
// Only four transitions carry real information; every other pair of states
// — including same-to-same and anything touching `Retired` — must be
// refused with `InvalidTransition` instead of emitting an event that
// misleads the indexer. One test per pair of the 4x4 state machine.
//
// What breaks if this is wrong: an audit of the registry's history shows
// status changes that never happened, or a backwards `Active → Pending`
// nobody can explain.

/// A fresh provider left in `status`, ready for one transition attempt.
fn provider_in(f: &Fixture, status: ProviderStatus) -> Address {
    let provider = Address::generate(&f.env);
    f.client.register_provider(
        &provider,
        &String::from_str(&f.env, "Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    match status {
        ProviderStatus::Pending => {}
        ProviderStatus::Retired => f.client.retire(&provider, &REASON_VERIFIED),
        other => f
            .client
            .set_provider_status(&f.admin, &provider, &other, &REASON_VERIFIED),
    }
    provider
}

/// The admin attempts `provider → to`, returning the typed error.
fn try_transition(f: &Fixture, provider: &Address, to: &ProviderStatus) -> RegistryError {
    f.client
        .try_set_provider_status(&f.admin, provider, to, &REASON_VERIFIED)
        .err()
        .unwrap()
        .unwrap()
}

fn assert_allowed(from: ProviderStatus, to: ProviderStatus) {
    let f = setup();
    let provider = provider_in(&f, from);
    f.client
        .set_provider_status(&f.admin, &provider, &to, &REASON_VERIFIED);
    assert_eq!(f.client.get_provider(&provider).status, to);
}

fn assert_rejected(from: ProviderStatus, to: ProviderStatus) {
    let f = setup();
    let provider = provider_in(&f, from);
    assert_eq!(
        try_transition(&f, &provider, &to),
        RegistryError::InvalidTransition,
        "`{from:?} → {to:?}` must be refused"
    );
    // The failed call changed nothing.
    assert_eq!(f.client.get_provider(&provider).status, from);
}

// ----- reason codes -----
//
// Every status change records why, on the provider and in the event, so a
// suspended clinic knows what to fix and a funder can tell fraud from
// paperwork. Codes are documented in `docs/protocol/trust.md` and are
// added, never renumbered.

/// `5` is "closed" — the reason a clinic gives when it retires.
const REASON_CLOSED: u32 = 5;

// ----- retiring -----
//
// A clinic that closes must be able to leave the registry itself, and
// staying left behind means funders keep sending money it will never claim.
// `Retired` is terminal: neither the clinic nor the admin can leave it.

// ----- event table in the docs -----
//
// Events are the indexer's API. This test reads the `#[contractevent]` structs
// in `events.rs` and compares the event names, topics and data fields with the
// table in `docs/developers/contracts.md`. Adding a field without documenting
// it fails here rather than in a downstream decoder.
//
// What breaks if this is wrong: `sci-healthcare-backend` decodes by event name
// and field name, so an undocumented rename becomes `undefined` in the indexer.

#[derive(Debug)]
struct SourceEvent {
    name: std::string::String,
    topics: std::vec::Vec<std::string::String>,
    data: std::vec::Vec<std::string::String>,
}

fn snake_case(name: &str) -> std::string::String {
    let mut out = std::string::String::new();
    for (index, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index != 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn events_in_source(source: &str) -> std::vec::Vec<SourceEvent> {
    let mut events = std::vec::Vec::new();
    let mut seen_attribute = false;
    let mut current: Option<SourceEvent> = None;
    let mut pending_topic = false;

    for raw in source.lines() {
        let line = raw.trim();
        if line.starts_with("#[contractevent") {
            seen_attribute = true;
            continue;
        }
        let Some(event) = current.as_mut() else {
            if seen_attribute {
                if let Some(rest) = line.strip_prefix("pub struct ") {
                    let name = rest.trim().trim_end_matches('{').trim();
                    current = Some(SourceEvent {
                        name: snake_case(name),
                        topics: std::vec::Vec::new(),
                        data: std::vec::Vec::new(),
                    });
                    seen_attribute = false;
                }
            }
            continue;
        };
        if line == "}" {
            events.push(current.take().unwrap());
            continue;
        }
        if line == "#[topic]" {
            pending_topic = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("pub ") {
            let field = rest.split(':').next().unwrap().trim();
            if pending_topic {
                event.topics.push(field.into());
            } else {
                event.data.push(field.into());
            }
            pending_topic = false;
        }
    }

    events
}

fn doc_event_rows<'a>(docs: &'a str, contract: &str) -> std::vec::Vec<&'a str> {
    let heading = if contract == "faucet" {
        "## faucet (testnet only)\n".to_string()
    } else {
        std::format!("## {contract}\n")
    };
    let start = docs
        .find(&heading)
        .unwrap_or_else(|| panic!("contracts.md has no `{contract}` section"));
    let section = &docs[start..];
    let start = section
        .find("### Events")
        .unwrap_or_else(|| panic!("the `{contract}` section has no event table"));
    let section = &section[start..];
    let end = find_section_end(section);
    section[..end]
        .lines()
        .filter(|line| line.starts_with("| `"))
        .collect()
}

fn split_doc_fields(cell: &str) -> std::vec::Vec<std::string::String> {
    let trimmed = cell.trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed == "—" {
        return std::vec::Vec::new();
    }
    cell.split(',')
        .map(|field| field.trim().trim_matches('`').into())
        .collect()
}

fn doc_event_row(line: &str) -> std::vec::Vec<std::string::String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().trim_matches('`').into())
        .collect()
}

#[test]
fn event_table_in_the_docs_matches_the_source() {
    const DOCS: &str = include_str!("../../../docs/developers/contracts.md");
    const SOURCE: &str = include_str!("events.rs");

    let source = events_in_source(SOURCE);
    let rows = doc_event_rows(DOCS, "registry");
    assert_eq!(
        rows.len(),
        source.len(),
        "docs/developers/contracts.md documents {} registry events but the source has {}",
        rows.len(),
        source.len(),
    );
    for event in source {
        let row = rows
            .iter()
            .map(|line| doc_event_row(line))
            .find(|row| row[0] == event.name)
            .unwrap_or_else(|| {
                panic!(
                    "docs/developers/contracts.md is missing the `{}` event. Add its row \
                     to the registry event table with topics {:?} and data {:?}",
                    event.name, event.topics, event.data,
                )
            });
        assert_eq!(
            split_doc_fields(&row[1]),
            event.topics,
            "the topics documented for `{}` do not match the #[topic] fields in \
             contracts/registry/src/events.rs",
            event.name,
        );
        assert_eq!(
            split_doc_fields(&row[2]),
            event.data,
            "the data fields documented for `{}` do not match the non-topic fields in \
             contracts/registry/src/events.rs. The indexer decodes them by name \
             (TOPIC_FIELDS in sci-healthcare-backend/src/stellar/events.ts)",
            event.name,
        );
    }
}

// ----- stored-type upgrade safety -----
//
// The fixtures in `fixtures/stored_types/` are XDR of the values the latest
// release writes. If a change to a `#[contracttype]` struct makes an old
// fixture undecodable, every entry written by the previous release is
// unreadable unless the change is handled deliberately. Regenerate only at
// release time with `just stored-type-fixtures`.
//
// What breaks if this is wrong: a deployed contract upgrade (or a redeploy
// pointed at existing state) loses access to providers and services already
// in the ledger.

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/stored_types")
        .join(std::format!("{name}.hex"))
}

fn to_hex(bytes: &soroban_sdk::Bytes) -> std::string::String {
    use std::fmt::Write as _;

    let mut out = std::string::String::new();
    for byte in bytes.iter() {
        write!(&mut out, "{byte:02x}").unwrap();
    }
    out
}

fn from_hex(env: &Env, text: &str) -> soroban_sdk::Bytes {
    let text = text.trim();
    assert_eq!(
        text.len() % 2,
        0,
        "a stored-type fixture has an odd hex length"
    );
    let mut bytes = std::vec::Vec::with_capacity(text.len() / 2);
    for index in (0..text.len()).step_by(2) {
        bytes.push(u8::from_str_radix(&text[index..index + 2], 16).unwrap());
    }
    soroban_sdk::Bytes::from_slice(env, &bytes)
}

fn check_stored_type<T>(env: &Env, name: &str, expected: T)
where
    T: soroban_sdk::xdr::ToXdr + soroban_sdk::xdr::FromXdr + Clone + PartialEq + std::fmt::Debug,
    <T as soroban_sdk::xdr::FromXdr>::Error: std::fmt::Debug,
{
    let bytes = expected.clone().to_xdr(env);
    let path = fixture_path(name);

    if std::env::var_os("UPDATE_STORED_TYPE_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, std::format!("{}\n", to_hex(&bytes))).unwrap();
        return;
    }

    let committed = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing; regenerate fixtures with `just stored-type-fixtures`",
            path.display()
        )
    });
    let fixture = from_hex(env, &committed);
    match T::from_xdr(env, &fixture) {
        Ok(decoded) => assert_eq!(
            decoded, expected,
            "the stored `{name}` fixture decodes to a different value than the current \
             code writes. This is a breaking storage change: keep the old layout, put \
             new fields under a new data key, or add a versioned migration before \
             refreshing the fixture",
        ),
        Err(error) => panic!(
            "the stored `{name}` fixture no longer decodes into the current type: \
             {error:?}. Adding, removing, renaming or reordering a field is a breaking \
             storage change. Keep the old layout, put new fields under a new data key \
             with a default, or add a versioned migration; only then refresh fixtures \
             with `just stored-type-fixtures`",
        ),
    }
}

#[test]
fn stored_type_fixtures_decode_against_current_code() {
    let env = Env::default();
    let owner = Address::from_str(
        &env,
        "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
    );

    check_stored_type(
        &env,
        "provider",
        Provider {
            owner,
            name: String::from_str(&env, "Ikeja General Clinic"),
            country: String::from_str(&env, "NG"),
            status: ProviderStatus::Active,
            registered_at: 1_700_000_000,
            reason_code: REASON_VERIFIED,
            category: ProviderCategory::Clinic,
            verification_evidence: None,
            region: None,
            verification_expires_at: 0,
            verification_warned_for: 0,
        },
    );
    check_stored_type(
        &env,
        "service_item",
        ServiceItem {
            code: CONSULT,
            label: String::from_str(&env, "Outpatient consult"),
            price: PRICE,
            active: true,
            available: false,
            pending_price: PRICE + 5_000_000,
            effective_at: 1_700_086_400,
            metadata_uri: None,
        },
    );
}

// ----- reinstating a suspended provider (#302) -----
//
// `Suspended → Active` re-opens a clinic to funding, so it is the most
// sensitive move in the state machine. Only the stored admin, signing, may
// make it, and it must always say why. Every other caller is tried below,
// and each failure is checked to leave the clinic suspended with its
// suspension reason intact.
//
// What breaks if this is wrong: a clinic suspended for fraud reinstates
// itself (or is reinstated by an attester or a stale admin key) and funders
// start escrowing money for it again, or it is reinstated with no recorded
// reason and nobody can tell from the history why it was trusted again.

const REASON_FRAUD: u32 = 4;

/// A registered, activated, then suspended (for fraud) provider.
fn suspended_provider(f: &Fixture) -> Address {
    let provider = register_active_provider(f);
    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Suspended,
        &REASON_FRAUD,
    );
    provider
}

/// `caller` tries to reinstate `provider` with a valid reason; the typed error.
fn try_reinstate_as(f: &Fixture, caller: &Address, provider: &Address) -> RegistryError {
    f.client
        .try_set_provider_status(caller, provider, &ProviderStatus::Active, &REASON_VERIFIED)
        .err()
        .unwrap()
        .unwrap()
}

fn assert_still_suspended(f: &Fixture, provider: &Address) {
    let p = f.client.get_provider(provider);
    assert_eq!(p.status, ProviderStatus::Suspended);
    assert_eq!(
        p.reason_code, REASON_FRAUD,
        "the suspension reason must survive"
    );
    assert!(!f.client.is_active_provider(provider));
    assert_eq!(f.client.provider_counts(), (0, 0, 1));
}

// ----- service categories -----

#[test]
fn category_gate_off_allows_any_code() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.upsert_service(
        &provider,
        &999u32,
        &String::from_str(&f.env, "Any"),
        &100i128,
        &None::<String>,
    );
}

#[test]
fn category_gate_on_rejects_unknown_category() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client.set_category_gate(&f.admin, &true);

    let err = f
        .client
        .try_upsert_service(
            &provider,
            &999u32,
            &String::from_str(&f.env, "Any"),
            &100i128,
            &None::<String>,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::UnknownCategory);
}

#[test]
fn category_gate_on_accepts_active_category() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client
        .add_category(&f.admin, &1u32, &String::from_str(&f.env, "Consultation"));
    f.client.set_category_gate(&f.admin, &true);

    f.client.upsert_service(
        &provider,
        &1u32,
        &String::from_str(&f.env, "GP visit"),
        &100i128,
        &None::<String>,
    );
    assert!(f.client.is_category_active(&1u32));
}

#[test]
fn deprecated_category_blocks_new_services() {
    let f = setup();
    let provider = register_active_provider(&f);
    f.client
        .add_category(&f.admin, &1u32, &String::from_str(&f.env, "Consultation"));
    f.client.deprecate_category(&f.admin, &1u32);
    f.client.set_category_gate(&f.admin, &true);

    let err = f
        .client
        .try_upsert_service(
            &provider,
            &1u32,
            &String::from_str(&f.env, "GP visit"),
            &100i128,
            &None::<String>,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::CategoryDeprecated);
    assert!(!f.client.is_category_active(&1u32));
}

#[test]
fn existing_service_unaffected_after_deprecation() {
    let f = setup();
    let provider = register_active_provider(&f);
    let label = String::from_str(&f.env, "GP visit");
    f.client
        .add_category(&f.admin, &1u32, &String::from_str(&f.env, "Consultation"));
    f.client.set_category_gate(&f.admin, &true);
    f.client
        .upsert_service(&provider, &1u32, &label, &100i128, &None::<String>);

    f.client.deprecate_category(&f.admin, &1u32);

    // A price cut on the already-listed service still works.
    f.client
        .upsert_service(&provider, &1u32, &label, &90i128, &None::<String>);
    assert_eq!(f.client.get_service_price(&provider, &1u32), 90i128);
}

#[test]
fn empty_category_label_rejected() {
    let f = setup();
    let err = f
        .client
        .try_add_category(&f.admin, &1u32, &String::from_str(&f.env, ""))
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::EmptyName);
}

#[test]
fn duplicate_category_rejected() {
    let f = setup();
    f.client
        .add_category(&f.admin, &1u32, &String::from_str(&f.env, "Consultation"));
    let err = f
        .client
        .try_add_category(&f.admin, &1u32, &String::from_str(&f.env, "Again"))
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::CategoryExists);
}

#[test]
fn deprecating_unknown_category_fails() {
    let f = setup();
    let err = f
        .client
        .try_deprecate_category(&f.admin, &7u32)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::UnknownCategory);
}

#[test]
fn non_admin_cannot_manage_categories() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let label = String::from_str(&f.env, "Consultation");
    assert!(f.client.try_add_category(&stranger, &1u32, &label).is_err());
    assert!(f.client.try_set_category_gate(&stranger, &true).is_err());
}

// ----- #460 boundary values -----

#[test]
fn registry_numeric_boundaries_are_accepted_or_rejected_exactly() {
    let f = setup();
    let provider = register_active_provider(&f);
    let label = String::from_str(&f.env, "Boundary service");

    assert_eq!(
        f.client
            .try_upsert_service(&provider, &101u32, &label, &0i128, &None)
            .err()
            .unwrap()
            .unwrap(),
        RegistryError::InvalidPrice
    );
    f.client
        .upsert_service(&provider, &101u32, &label, &1i128, &None);
    assert_eq!(f.client.get_service_price(&provider, &101u32), 1);
    f.client
        .upsert_service(&provider, &102u32, &label, &i128::MAX, &None);
    assert_eq!(f.client.get_service_price(&provider, &102u32), i128::MAX);

    f.client.set_capacity(&provider, &0u32);
    assert_eq!(f.client.get_capacity(&provider), 0);
    f.client.set_capacity(&provider, &u32::MAX);
    assert_eq!(f.client.get_capacity(&provider), u32::MAX);

    f.client.add_category(&f.admin, &0u32, &label);
    f.client.add_category(&f.admin, &u32::MAX, &label);
    assert!(f.client.is_category_active(&0u32));
    assert!(f.client.is_category_active(&u32::MAX));
}

// ----- coverage: repaired paths (#507) -----

fn long_string(env: &Env, len: usize) -> String {
    String::from_str(env, &"x".repeat(len))
}

#[test]
fn registration_and_update_reject_bad_names_and_countries() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let clinic = String::from_str(&f.env, "Clinic");
    let ng = String::from_str(&f.env, "NG");

    assert_eq!(
        f.client.try_register_provider(
            &owner,
            &String::from_str(&f.env, ""),
            &ng,
            &ProviderCategory::Clinic,
        ),
        Err(Ok(RegistryError::EmptyName))
    );
    assert_eq!(
        f.client.try_register_provider(
            &owner,
            &long_string(&f.env, 65),
            &ng,
            &ProviderCategory::Clinic,
        ),
        Err(Ok(RegistryError::ValueTooLong))
    );
    for country in ["ng", "N1", "NGA", "N"] {
        assert_eq!(
            f.client.try_register_provider(
                &owner,
                &clinic,
                &String::from_str(&f.env, country),
                &ProviderCategory::Clinic,
            ),
            Err(Ok(RegistryError::InvalidCountry)),
            "country {country:?} must be refused"
        );
    }

    activate(&f, &owner);
    assert_eq!(
        f.client
            .try_update_provider(&owner, &String::from_str(&f.env, ""), &ng),
        Err(Ok(RegistryError::EmptyName))
    );
    assert_eq!(
        f.client
            .try_update_provider(&owner, &long_string(&f.env, 65), &ng),
        Err(Ok(RegistryError::ValueTooLong))
    );
    assert_eq!(
        f.client
            .try_update_provider(&owner, &clinic, &String::from_str(&f.env, "ke")),
        Err(Ok(RegistryError::InvalidCountry))
    );
    // The stored record is untouched by the refused updates.
    assert_eq!(f.client.get_provider_country(&owner), ng);
    assert_eq!(
        f.client.get_provider_country(&Address::generate(&f.env)),
        String::from_str(&f.env, ""),
        "an unregistered provider has no country"
    );
}

#[test]
fn service_and_category_labels_are_validated() {
    let f = setup();
    let provider = register_active_provider(&f);

    assert_eq!(
        f.client.try_upsert_service(
            &provider,
            &101u32,
            &String::from_str(&f.env, ""),
            &100i128,
            &None
        ),
        Err(Ok(RegistryError::EmptyName))
    );
    assert_eq!(
        f.client.try_upsert_service(
            &provider,
            &101u32,
            &long_string(&f.env, 49),
            &100i128,
            &None
        ),
        Err(Ok(RegistryError::ValueTooLong))
    );
    assert_eq!(
        f.client
            .try_add_category(&f.admin, &777u32, &String::from_str(&f.env, "")),
        Err(Ok(RegistryError::EmptyName))
    );
    assert_eq!(
        f.client
            .try_add_category(&f.admin, &777u32, &long_string(&f.env, 49)),
        Err(Ok(RegistryError::ValueTooLong))
    );

    f.client
        .add_category(&f.admin, &777u32, &String::from_str(&f.env, "Dental"));
    f.client.deprecate_category(&f.admin, &777u32);
    assert!(!f.client.is_category_active(&777u32));
    assert_eq!(
        f.client.try_deprecate_category(&f.admin, &777u32),
        Err(Ok(RegistryError::CategoryDeprecated)),
        "deprecating twice is refused"
    );
}

#[test]
fn country_index_swap_and_pop_keeps_the_other_clinics() {
    let f = setup();
    let first = register_active_provider(&f);
    let second = register_active_provider(&f);
    let third = register_active_provider(&f);
    let fourth = register_active_provider(&f);
    let ng = String::from_str(&f.env, "NG");
    let ke = String::from_str(&f.env, "KE");
    assert_eq!(f.client.providers_in(&ng, &0u32, &10u32).len(), 4);

    // The first clinic moves country: the last NG entry swaps into its slot.
    f.client
        .update_provider(&first, &String::from_str(&f.env, "Moved Clinic"), &ke);
    let remaining = f.client.providers_in(&ng, &0u32, &10u32);
    assert_eq!(remaining.len(), 3);
    for provider in [&second, &third, &fourth] {
        assert!(remaining.iter().any(|p| &p.owner == provider));
    }
    assert_eq!(f.client.providers_in(&ke, &0u32, &10u32).len(), 1);

    // Suspending a non-last entry swaps the last one into its place.
    f.client
        .set_provider_status(&f.admin, &second, &ProviderStatus::Suspended, &REASON_FRAUD);
    let remaining = f.client.providers_in(&ng, &0u32, &10u32);
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().any(|p| p.owner == third));
    assert!(remaining.iter().any(|p| p.owner == fourth));

    // Retiring a non-last entry does the same through `retire`.
    f.client.retire(&fourth, &REASON_CLOSED);
    let remaining = f.client.providers_in(&ng, &0u32, &10u32);
    assert_eq!(remaining.len(), 1);
    assert!(remaining.iter().any(|p| p.owner == third));
}

#[test]
fn removing_a_non_last_attester_keeps_the_rest_listed() {
    let f = setup();
    let first = Address::generate(&f.env);
    let second = Address::generate(&f.env);
    let third = Address::generate(&f.env);
    for attester in [&first, &second, &third] {
        f.client.add_attester(&f.admin, attester);
    }

    f.client.remove_attester(&f.admin, &first);
    let listed = f.client.list_attesters(&0u32, &10u32);
    assert_eq!(listed.len(), 2);
    assert!(listed.contains(&second));
    assert!(listed.contains(&third));
    assert!(!f.client.is_attester(&first));
}

#[test]
fn negative_registration_deposit_is_refused() {
    let f = setup();
    let token = Address::generate(&f.env);
    let fee_account = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_set_registration_deposit(&f.admin, &token, &-1i128, &fee_account),
        Err(Ok(RegistryError::InvalidDepositAmount))
    );
    assert_eq!(f.client.registration_deposit(), None);
}

#[test]
fn deposit_against_a_non_token_address_fails_registration() {
    let f = setup();
    // The registry itself is not a token: the balance call cannot succeed,
    // so registration must refuse rather than record a deposit never paid.
    let not_a_token = f.client.address.clone();
    let fee_account = Address::generate(&f.env);
    f.client
        .set_registration_deposit(&f.admin, &not_a_token, &1_000i128, &fee_account);

    let owner = Address::generate(&f.env);
    assert_eq!(
        f.client.try_register_provider(
            &owner,
            &String::from_str(&f.env, "Clinic"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        ),
        Err(Ok(RegistryError::TokenTransferFailed))
    );
    assert!(!f.client.is_active_provider(&owner));
}

/// A token that can be told to skim one unit off every transfer or to fail
/// transfers outright, so the registry's exact-movement checks can be
/// exercised against a token that does not deliver what it was asked to.
mod skim_token {
    use soroban_sdk::{
        contract, contracterror, contractimpl, contracttype, Address, Env, MuxedAddress,
    };

    #[contracterror]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(u32)]
    pub enum Error {
        Refused = 1,
    }

    #[contracttype]
    enum Key {
        Balance(Address),
        Skim,
        Fail,
    }

    #[contract]
    pub struct SkimToken;

    #[contractimpl]
    impl SkimToken {
        pub fn mint(env: Env, to: Address, amount: i128) {
            let balance = Self::balance(env.clone(), to.clone());
            env.storage()
                .persistent()
                .set(&Key::Balance(to), &(balance + amount));
        }

        pub fn set_skim(env: Env, skim: bool) {
            env.storage().instance().set(&Key::Skim, &skim);
        }

        pub fn set_fail(env: Env, fail: bool) {
            env.storage().instance().set(&Key::Fail, &fail);
        }

        pub fn balance(env: Env, id: Address) -> i128 {
            env.storage()
                .persistent()
                .get(&Key::Balance(id))
                .unwrap_or(0)
        }

        pub fn transfer(
            env: Env,
            from: Address,
            to: MuxedAddress,
            amount: i128,
        ) -> Result<(), Error> {
            from.require_auth();
            if env.storage().instance().get(&Key::Fail).unwrap_or(false) {
                return Err(Error::Refused);
            }
            let skim: bool = env.storage().instance().get(&Key::Skim).unwrap_or(false);
            let delivered = if skim { amount - 1 } else { amount };
            let from_balance = Self::balance(env.clone(), from.clone());
            env.storage()
                .persistent()
                .set(&Key::Balance(from), &(from_balance - amount));
            let to = to.address();
            let to_balance = Self::balance(env.clone(), to.clone());
            env.storage()
                .persistent()
                .set(&Key::Balance(to), &(to_balance + delivered));
            Ok(())
        }
    }
}

#[test]
fn skimmed_or_refused_deposit_transfers_are_rejected() {
    use skim_token::{SkimToken, SkimTokenClient};

    let f = setup();
    let token_addr = f.env.register(SkimToken, ());
    let token = SkimTokenClient::new(&f.env, &token_addr);
    let fee_account = Address::generate(&f.env);
    f.client
        .set_registration_deposit(&f.admin, &token_addr, &1_000i128, &fee_account);

    // A token that delivers one unit short: registration refuses and the
    // provider is not recorded.
    let owner = Address::generate(&f.env);
    token.mint(&owner, &10_000i128);
    token.set_skim(&true);
    assert_eq!(
        f.client.try_register_provider(
            &owner,
            &String::from_str(&f.env, "Clinic"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        ),
        Err(Ok(RegistryError::TokenAmountMismatch))
    );

    // A token that refuses the transfer outright.
    token.set_skim(&false);
    token.set_fail(&true);
    assert_eq!(
        f.client.try_register_provider(
            &owner,
            &String::from_str(&f.env, "Clinic"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        ),
        Err(Ok(RegistryError::TokenTransferFailed))
    );

    // Honest token: registration holds the deposit.
    token.set_fail(&false);
    f.client.register_provider(
        &owner,
        &String::from_str(&f.env, "Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    assert_eq!(token.balance(&owner), 9_000);
    assert_eq!(token.balance(&f.client.address), 1_000);

    // Activation cannot return a skimmed deposit: the status change reverts
    // and the deposit stays held.
    token.set_skim(&true);
    assert_eq!(
        f.client.try_set_provider_status(
            &f.admin,
            &owner,
            &ProviderStatus::Active,
            &REASON_VERIFIED,
        ),
        Err(Ok(RegistryError::TokenAmountMismatch))
    );
    assert_eq!(
        f.client.get_provider(&owner).status,
        ProviderStatus::Pending
    );

    // Nor one the token refuses to move.
    token.set_skim(&false);
    token.set_fail(&true);
    assert_eq!(
        f.client.try_set_provider_status(
            &f.admin,
            &owner,
            &ProviderStatus::Suspended,
            &REASON_FRAUD,
        ),
        Err(Ok(RegistryError::TokenTransferFailed))
    );
    assert_eq!(
        f.client.get_provider(&owner).status,
        ProviderStatus::Pending
    );

    // Honest again: activation returns the full deposit.
    token.set_fail(&false);
    f.client
        .set_provider_status(&f.admin, &owner, &ProviderStatus::Active, &REASON_VERIFIED);
    assert_eq!(token.balance(&owner), 10_000);
    assert_eq!(token.balance(&f.client.address), 0);
}

#[test]
fn listings_skip_missing_index_entries() {
    let f = setup();
    let first = register_active_provider(&f);
    let second = register_active_provider(&f);
    let attester = Address::generate(&f.env);
    f.client.add_attester(&f.admin, &attester);

    // Simulate archived index entries: counts still say the entries exist,
    // but the slots are gone. Listings must skip them, not trap.
    f.env.as_contract(&f.client.address, || {
        f.env
            .storage()
            .persistent()
            .remove(&crate::DataKey::ProviderAt(0));
        f.env
            .storage()
            .persistent()
            .remove(&crate::DataKey::CountryAt(
                String::from_str(&f.env, "NG"),
                0,
            ));
        f.env
            .storage()
            .persistent()
            .remove(&crate::DataKey::AttesterAt(0));
    });

    let listed = f.client.list_providers(&0u32, &10u32);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed.get_unchecked(0).owner, second);
    let in_country = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &0u32, &10u32);
    assert_eq!(in_country.len(), 1);
    assert_eq!(in_country.get_unchecked(0).owner, second);
    assert_eq!(f.client.list_attesters(&0u32, &10u32).len(), 0);
    let _ = first;
    assert_eq!(in_country.len(), 1);
    assert_eq!(in_country.get_unchecked(0).owner, second);
    assert_eq!(f.client.list_attesters(&0u32, &10u32).len(), 0);
    let _ = first;
}

// ----- verifier role -----

#[test]
fn verifier_added_event_snapshot() {
    let f = setup();
    let verifier = Address::generate(&f.env);

    f.client.add_verifier(&f.admin, &verifier);

    let e = one_event(&f);
    assert_layout(&e, "verifier_added", &[ScVal::from(&verifier)], &[]);
    golden("verifier_added", &e);
}

#[test]
fn verifier_removed_event_snapshot() {
    let f = setup();
    let verifier = Address::generate(&f.env);
    f.client.add_verifier(&f.admin, &verifier);

    f.client.remove_verifier(&f.admin, &verifier);

    let e = one_event(&f);
    assert_layout(&e, "verifier_removed", &[ScVal::from(&verifier)], &[]);
    golden("verifier_removed", &e);
}

// ----- attester track record -----

#[test]
fn attester_stats_count_outcomes_and_are_rebuilt_from_events() {
    let f = setup();
    let voucher = Address::generate(&f.env);
    let attester = Address::generate(&f.env);
    f.client.set_voucher_contract(&f.admin, &voucher);
    let e = one_event(&f);
    assert_layout(
        &e,
        "voucher_contract_set",
        &[ScVal::from(&f.admin)],
        &["voucher"],
    );
    assert_eq!(f.client.get_voucher_contract(), Some(voucher.clone()));
    assert_eq!(f.client.attester_stats(&attester), AttesterStats::default());

    let topics = [ScVal::from(&attester)];
    let mut rebuilt = AttesterStats::default();
    for id in 1..=3u64 {
        f.client.record_attestation(&voucher, &attester, &id);
        let e = one_event(&f);
        assert_layout(
            &e,
            "attestation_recorded",
            &topics,
            &["voucher_id", "attestations"],
        );
        assert_eq!(field_u64(&e, "voucher_id"), id);
        rebuilt.attestations += 1;
        assert_eq!(field_u32(&e, "attestations"), rebuilt.attestations);
    }
    f.client.record_dispute_upheld(&voucher, &attester, &2);
    let e = one_event(&f);
    assert_layout(
        &e,
        "dispute_upheld_recorded",
        &topics,
        &["voucher_id", "disputes_upheld"],
    );
    rebuilt.disputes_upheld += 1;
    assert_eq!(field_u32(&e, "disputes_upheld"), rebuilt.disputes_upheld);

    assert_eq!(f.client.attester_stats(&attester), rebuilt);
    // Another attester's record is untouched.
    assert_eq!(f.client.attester_stats(&voucher), AttesterStats::default());
}

#[test]
fn only_the_named_voucher_contract_records_outcomes() {
    let f = setup();
    let voucher = Address::generate(&f.env);
    let attester = Address::generate(&f.env);
    let provider = Address::generate(&f.env);
    activate(&f, &provider);

    // Nobody can before it is named, and nobody else can afterwards — the
    // admin and the attester included.
    let refused = |caller: &Address| {
        assert_eq!(
            f.client.try_record_attestation(caller, &attester, &1),
            Err(Ok(RegistryError::NotAuthorized))
        );
        assert_eq!(
            f.client.try_record_dispute_upheld(caller, &attester, &1),
            Err(Ok(RegistryError::NotAuthorized))
        );
        assert_eq!(
            f.client
                .try_record_rating(caller, &attester, &provider, &1, &5),
            Err(Ok(RegistryError::NotAuthorized))
        );
    };
    refused(&voucher);
    f.client.set_voucher_contract(&f.admin, &voucher);
    refused(&f.admin);
    refused(&attester);
    assert_eq!(
        f.client.try_set_voucher_contract(&attester, &attester),
        Err(Ok(RegistryError::NotAuthorized))
    );
    assert_eq!(f.client.attester_stats(&attester), AttesterStats::default());
    assert_eq!(
        f.client.provider_rating(&provider),
        ProviderRating::default()
    );
}

#[test]
fn provider_rating_accumulates_scores_and_rebuilds_from_events() {
    let f = setup();
    let voucher = Address::generate(&f.env);
    let attester = Address::generate(&f.env);
    let provider = Address::generate(&f.env);
    activate(&f, &provider);
    f.client.set_voucher_contract(&f.admin, &voucher);
    assert_eq!(
        f.client.provider_rating(&provider),
        ProviderRating::default()
    );

    let topics = [ScVal::from(&provider)];
    let mut expected = ProviderRating::default();
    for (id, score) in [(1u64, 5u32), (2, 4), (3, 1)] {
        f.client
            .record_rating(&voucher, &attester, &provider, &id, &score);
        let e = one_event(&f);
        assert_layout(
            &e,
            "rating_recorded",
            &topics,
            &["attester", "count", "rating", "total", "voucher_id"],
        );
        assert_eq!(field_u64(&e, "voucher_id"), id);
        assert_eq!(field_u32(&e, "rating"), score);
        expected.total += u64::from(score);
        expected.count += 1;
        assert_eq!(field_u64(&e, "total"), expected.total);
        assert_eq!(field_u32(&e, "count"), expected.count);
    }
    assert_eq!(f.client.provider_rating(&provider), expected);
    // Another provider is untouched.
    assert_eq!(
        f.client.provider_rating(&attester),
        ProviderRating::default()
    );
}

#[test]
fn record_rating_rejects_scores_outside_one_to_five_and_unknown_providers() {
    let f = setup();
    let voucher = Address::generate(&f.env);
    let attester = Address::generate(&f.env);
    let provider = Address::generate(&f.env);
    activate(&f, &provider);
    f.client.set_voucher_contract(&f.admin, &voucher);

    for score in [0u32, 6, u32::MAX] {
        assert_eq!(
            f.client
                .try_record_rating(&voucher, &attester, &provider, &1, &score),
            Err(Ok(RegistryError::InvalidRating))
        );
    }
    assert_eq!(
        f.client
            .try_record_rating(&voucher, &attester, &attester, &1, &5),
        Err(Ok(RegistryError::ProviderNotFound))
    );
    assert_eq!(
        f.client.provider_rating(&provider),
        ProviderRating::default()
    );
}

// ----- upgrade -----

#[test]
fn only_the_admin_upgrades_and_migrates() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let hash = empty_wasm(&f.env);
    assert_eq!(
        f.client.try_upgrade(&stranger, &hash),
        Err(Ok(RegistryError::NotAuthorized))
    );
    assert_eq!(
        f.client.try_migrate(&stranger),
        Err(Ok(RegistryError::NotAuthorized))
    );
    assert_eq!(f.client.get_storage_version(), 0);
    f.client.migrate(&f.admin);
    assert_eq!(f.client.get_storage_version(), 1);
}

// ----- provider updates -----

#[test]
fn moving_an_active_provider_updates_the_country_index() {
    let f = setup();
    let moving = register_active_provider(&f);
    let staying = register_active_provider(&f);
    let ng = String::from_str(&f.env, "NG");
    let ke = String::from_str(&f.env, "KE");

    f.client
        .update_provider(&moving, &String::from_str(&f.env, "Nairobi Clinic"), &ke);
    let e = one_event(&f);
    assert_layout(
        &e,
        "provider_updated",
        &[ScVal::from(&moving)],
        &["name", "country"],
    );

    let in_ng = f.client.providers_in(&ng, &0, &10);
    assert_eq!(in_ng.len(), 1);
    assert_eq!(in_ng.get_unchecked(0).owner, staying);
    let in_ke = f.client.providers_in(&ke, &0, &10);
    assert_eq!(in_ke.len(), 1);
    assert_eq!(in_ke.get_unchecked(0).owner, moving);
}

#[test]
fn over_long_names_and_labels_are_refused() {
    let f = setup();
    let provider = register_active_provider(&f);
    let long = String::from_str(&f.env, &"x".repeat(MAX_NAME_LEN as usize + 1));
    let ng = String::from_str(&f.env, "NG");
    let too_long = Err(Ok(RegistryError::ValueTooLong));

    let other = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_register_provider(&other, &long, &ng, &ProviderCategory::Clinic),
        too_long
    );
    assert_eq!(
        f.client.try_update_provider(&provider, &long, &ng),
        too_long
    );
    assert_eq!(
        f.client
            .try_upsert_service(&provider, &1, &long, &PRICE, &None::<String>),
        too_long
    );
}

// ----- registration deposits -----

#[test]
fn registration_deposit_returns_on_activation_and_is_forfeited_on_rejection() {
    let f = setup();
    let name = String::from_str(&f.env, "Lagos Clinic");
    let ng = String::from_str(&f.env, "NG");

    for (status, returned) in [(ProviderStatus::Active, 5), (ProviderStatus::Suspended, 0)] {
        let owner = Address::generate(&f.env);
        let token = configure_deposit(&f, &owner, 5);
        let fee_account = f.client.registration_deposit().unwrap().fee_account;
        f.client
            .register_provider(&owner, &name, &ng, &ProviderCategory::Clinic);
        assert_eq!(token.balance(&owner), 0);
        assert_eq!(token.balance(&f.client.address), 5);

        f.client
            .set_provider_status(&f.admin, &owner, &status, &REASON_VERIFIED);
        assert_eq!(token.balance(&f.client.address), 0);
        assert_eq!(token.balance(&owner), returned);
        assert_eq!(token.balance(&fee_account), 5 - returned);
    }
}

#[test]
fn deposit_configuration_and_funding_errors() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let token = configure_deposit(&f, &owner, 5);
    assert_eq!(
        f.client
            .try_set_registration_deposit(&f.admin, &token.address, &-1, &owner),
        Err(Ok(RegistryError::InvalidDepositAmount))
    );
    // This owner has no tokens, so the deposit cannot be taken.
    let broke = Address::generate(&f.env);
    assert_eq!(
        f.client.try_register_provider(
            &broke,
            &String::from_str(&f.env, "Lagos Clinic"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        ),
        Err(Ok(RegistryError::TokenTransferFailed))
    );
}

#[test]
fn empty_names_and_bad_countries_are_refused_on_update() {
    let f = setup();
    let provider = register_active_provider(&f);
    let empty = String::from_str(&f.env, "");
    let name = String::from_str(&f.env, "Lagos Clinic");
    let ng = String::from_str(&f.env, "NG");

    assert_eq!(
        f.client.try_update_provider(&provider, &empty, &ng),
        Err(Ok(RegistryError::EmptyName))
    );
    for bad in ["ng", "NGA", "N1"] {
        assert_eq!(
            f.client
                .try_update_provider(&provider, &name, &String::from_str(&f.env, bad)),
            Err(Ok(RegistryError::InvalidCountry))
        );
    }
    assert_eq!(
        f.client
            .try_upsert_service(&provider, &1, &empty, &PRICE, &None::<String>),
        Err(Ok(RegistryError::EmptyName))
    );
    assert_eq!(
        f.client.try_add_category(&f.admin, &1, &empty),
        Err(Ok(RegistryError::EmptyName))
    );
}

#[test]
fn suspending_one_clinic_keeps_the_others_in_the_country_index() {
    let f = setup();
    let first = register_active_provider(&f);
    let second = register_active_provider(&f);
    let third = register_active_provider(&f);
    let ng = String::from_str(&f.env, "NG");

    f.client
        .set_provider_status(&f.admin, &first, &ProviderStatus::Suspended, &3);

    let left = f.client.providers_in(&ng, &0, &10);
    let owners: std::vec::Vec<Address> = left.iter().map(|p| p.owner).collect();
    assert_eq!(owners, [third, second], "the last clinic takes the gap");
}

// ----- delegated operators -----

#[test]
fn provider_delegates_replaces_and_revokes_an_operator() {
    let f = setup();
    let provider = register_active_provider(&f);
    let first = Address::generate(&f.env);
    let second = Address::generate(&f.env);

    assert_eq!(f.client.get_operator(&provider), None);
    assert!(!f.client.is_operator(&provider, &first));

    f.client.delegate_operator(&provider, &first);
    assert_eq!(f.client.get_operator(&provider), Some(first.clone()));
    assert!(f.client.is_operator(&provider, &first));

    // The alias sets a new operator and replaces the old one.
    f.client.set_operator(&provider, &second);
    assert_eq!(f.client.get_operator(&provider), Some(second.clone()));
    assert!(!f.client.is_operator(&provider, &first));
    assert!(f.client.is_operator(&provider, &second));

    f.client.revoke_operator(&provider);
    assert_eq!(f.client.get_operator(&provider), None);
    assert!(!f.client.is_operator(&provider, &second));
}

#[test]
fn provider_cannot_delegate_itself() {
    let f = setup();
    let provider = register_active_provider(&f);
    assert_eq!(
        f.client.try_delegate_operator(&provider, &provider),
        Err(Ok(RegistryError::InvalidOperator))
    );
    assert_eq!(f.client.get_operator(&provider), None);
}

#[test]
fn delegating_an_unknown_provider_is_refused() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let operator = Address::generate(&f.env);
    assert_eq!(
        f.client.try_delegate_operator(&provider, &operator),
        Err(Ok(RegistryError::ProviderNotFound))
    );
    assert_eq!(
        f.client.try_revoke_operator(&provider),
        Err(Ok(RegistryError::ProviderNotFound))
    );
}

#[test]
fn a_batch_registers_every_provider_and_refuses_an_oversized_one() {
    let f = setup();
    let mut batch = soroban_sdk::Vec::new(&f.env);
    for _ in 0..3 {
        batch.push_back(ProviderRegistration {
            owner: Address::generate(&f.env),
            name: String::from_str(&f.env, "Batch Clinic"),
            country: String::from_str(&f.env, "NG"),
            category: ProviderCategory::Clinic,
        });
    }
    assert_eq!(f.client.register_providers_batch(&f.admin, &batch), 3);
    for entry in batch.iter() {
        assert_eq!(
            f.client.get_provider(&entry.owner).status,
            ProviderStatus::Pending
        );
    }

    let mut oversized = soroban_sdk::Vec::new(&f.env);
    for _ in 0..=MAX_PROVIDERS_PER_BATCH {
        oversized.push_back(ProviderRegistration {
            owner: Address::generate(&f.env),
            name: String::from_str(&f.env, "Batch Clinic"),
            country: String::from_str(&f.env, "NG"),
            category: ProviderCategory::Clinic,
        });
    }
    assert_eq!(
        f.client.try_register_providers_batch(&f.admin, &oversized),
        Err(Ok(RegistryError::BatchTooLarge))
    );
}

// ----- restored after the 2026-12-27 merge wave dropped them -----

#[test]
fn non_admin_cannot_add_or_remove_verifier() {
    let f = setup();
    let impostor = Address::generate(&f.env);
    let verifier = Address::generate(&f.env);

    let err = f
        .client
        .try_add_verifier(&impostor, &verifier)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);

    f.client.add_verifier(&f.admin, &verifier);
    let err = f
        .client
        .try_remove_verifier(&impostor, &verifier)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
}

#[test]
fn verifier_can_change_provider_status_and_role_boundaries() {
    let f = setup();
    let verifier = Address::generate(&f.env);
    f.client.add_verifier(&f.admin, &verifier);

    let provider = Address::generate(&f.env);
    f.client.register_provider(
        &provider,
        &String::from_str(&f.env, "Verifier Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );

    // Verifier activates provider
    f.client.set_provider_status(
        &verifier,
        &provider,
        &ProviderStatus::Active,
        &REASON_VERIFIED,
    );
    assert!(f.client.is_active_provider(&provider));

    // Verifier suspends provider
    f.client.set_provider_status(
        &verifier,
        &provider,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );
    assert!(!f.client.is_active_provider(&provider));

    // Verifier cannot add or remove attesters
    let other = Address::generate(&f.env);
    let err = f
        .client
        .try_add_attester(&verifier, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
    let err = f
        .client
        .try_remove_attester(&verifier, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);

    // Verifier cannot add or remove verifiers
    let err = f
        .client
        .try_add_verifier(&verifier, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
    let err = f
        .client
        .try_remove_verifier(&verifier, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);

    // Verifier cannot propose admin
    let err = f
        .client
        .try_propose_admin(&verifier, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);

    // Removed verifier loses access to change status
    f.client.remove_verifier(&f.admin, &verifier);
    let err = f
        .client
        .try_set_provider_status(
            &verifier,
            &provider,
            &ProviderStatus::Active,
            &REASON_VERIFIED,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
}

#[test]
fn verifier_lifecycle() {
    let f = setup();
    let verifier = Address::generate(&f.env);
    assert!(!f.client.is_verifier(&verifier));

    f.client.add_verifier(&f.admin, &verifier);
    assert!(f.client.is_verifier(&verifier));

    f.client.remove_verifier(&f.admin, &verifier);
    assert!(!f.client.is_verifier(&verifier));
}

#[test]
fn verification_until_sets_and_clears_the_expiry() {
    // Both setters write the same field: a provider stays active until the
    // stored time, and zero means "no expiry".
    let f = setup();
    let provider = register_active_provider(&f);
    let now = f.env.ledger().timestamp();

    f.client
        .set_provider_verification_until(&f.admin, &provider, &(now + 100));
    assert_eq!(
        f.client.get_provider(&provider).verification_expires_at,
        now + 100
    );
    assert!(f.client.is_active_provider(&provider));

    f.env.ledger().with_mut(|li| li.timestamp = now + 101);
    assert!(
        !f.client.is_active_provider(&provider),
        "a lapsed verification is not active"
    );

    f.client
        .renew_verification(&f.admin, &provider, &(now + 1_000));
    assert_eq!(
        f.client.get_provider(&provider).verification_expires_at,
        now + 1_000
    );
    assert!(
        f.client.is_active_provider(&provider),
        "renewal restores it"
    );

    f.client
        .set_provider_verification_until(&f.admin, &provider, &0);
    assert_eq!(f.client.get_provider(&provider).verification_expires_at, 0);
    f.env.ledger().with_mut(|li| li.timestamp = now + 1_000_000);
    assert!(f.client.is_active_provider(&provider), "zero never lapses");
}

#[test]
fn only_admin_or_verifier_sets_verification_expiry() {
    let f = setup();
    let provider = register_active_provider(&f);
    let stranger = Address::generate(&f.env);

    let err = f
        .client
        .try_set_provider_verification_until(&stranger, &provider, &1)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
    let err = f
        .client
        .try_renew_verification(&stranger, &provider, &1)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, RegistryError::NotAuthorized);
    assert_eq!(f.client.get_provider(&provider).verification_expires_at, 0);
}
