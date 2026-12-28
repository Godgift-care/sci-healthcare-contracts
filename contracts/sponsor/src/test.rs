#![cfg(test)]
extern crate std;

use std::string::ToString;

use soroban_sdk::{
    testutils::{
        storage::{Instance as _, Persistent as _},
        Address as _, Events as _, Ledger as _,
    },
    token, vec, Address, BytesN, Env, String, Vec,
};

use sci_receipt::{ReceiptBook, ReceiptBookClient};
use sci_registry::{ProviderCategory, ProviderStatus, Registry, RegistryClient};
use sci_voucher::{VoucherEscrow, VoucherEscrowClient};

use crate::{
    GeoRules, RegionTarget, Rules, SponsorDesk, SponsorDeskClient, SponsorError,
    COMMITMENT_ENTRY_COMPLETED, COMMITMENT_ENTRY_CREATED, COMMITMENT_ENTRY_EPOCH,
    DEFAULT_EPOCH_SECS, MAX_COMMITMENT_EPOCHS, MAX_EPOCHS_PER_PROCESS, MAX_EPOCH_SECS,
    MAX_GEO_TARGETS, MAX_MATCH_BPS, MAX_OPEN_MATCHES, MIN_EPOCH_SECS,
};

const START_TIME: u64 = 1_700_000_000;
const CONSULT: u32 = 101;
const CONSULT_PRICE: i128 = 3_000_000; // 0.30 USDC at 7 decimals
/// Registry reason code for a routine activation; see `docs/protocol/trust.md`.
const REASON_VERIFIED: u32 = 1;
/// A cheap service, so a ratio small enough to round down to nothing can
/// be tried.
const CHEAP: u32 = 102;
const CHEAP_PRICE: i128 = 100;
/// One-for-one: the sponsor adds as much as the funder put in.
const ONE_FOR_ONE: u32 = 10_000;
const DAY: u64 = 24 * 60 * 60;
/// The budget the matching tests deposit.
const BUDGET: i128 = 10_000_000;
/// A cap above the price of the care, so the cap never makes a match
/// impossible on its own.
const CAP: i128 = 10_000_000;

struct Fixture {
    env: Env,
    desk_addr: Address,
    registry_addr: Address,
    voucher_addr: Address,
    token_addr: Address,
    desk: SponsorDeskClient<'static>,
    voucher: VoucherEscrowClient<'static>,
    registry: RegistryClient<'static>,
    token: token::Client<'static>,
    admin: Address,
    sponsor: Address,
    funder: Address,
    provider: Address,
    attester: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = START_TIME);

    let admin = Address::generate(&env);
    let sponsor = Address::generate(&env);
    let funder = Address::generate(&env);
    let provider = Address::generate(&env);
    let attester = Address::generate(&env);

    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_addr = sac.address();
    let token_client = token::Client::new(&env, &token_addr);
    token::StellarAssetClient::new(&env, &token_addr).mint(&funder, &1_000_000_000);
    token::StellarAssetClient::new(&env, &token_addr).mint(&sponsor, &1_000_000_000);

    let registry_addr = env.register(Registry, ());
    let registry = RegistryClient::new(&env, &registry_addr);
    registry.initialize(&admin);
    registry.register_provider(
        &provider,
        &String::from_str(&env, "Ikeja General Clinic"),
        &String::from_str(&env, "NG"),
        &ProviderCategory::Clinic,
    );
    registry.set_provider_status(&admin, &provider, &ProviderStatus::Active, &REASON_VERIFIED);
    registry.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&env, "Outpatient consult"),
        &CONSULT_PRICE,
        &None::<String>,
    );
    registry.upsert_service(
        &provider,
        &CHEAP,
        &String::from_str(&env, "Follow-up note"),
        &CHEAP_PRICE,
        &None::<String>,
    );
    registry.add_attester(&admin, &attester);

    // Both instances exist before either is initialised, so the receipt book
    // can name the voucher contract as minter at once — the order
    // scripts/deploy.sh uses.
    let voucher_addr = env.register(VoucherEscrow, ());
    let voucher = VoucherEscrowClient::new(&env, &voucher_addr);
    let receipt_addr = env.register(ReceiptBook, ());
    let receipts = ReceiptBookClient::new(&env, &receipt_addr);
    receipts.initialize(&admin, &voucher_addr);

    voucher.initialize(
        &admin,
        &registry_addr,
        &receipt_addr,
        &token_addr,
        &i128::MAX,
        &(72 * 60 * 60),
        &100,
        &50,
        &admin,
    );

    let desk_addr = env.register(SponsorDesk, ());
    let desk = SponsorDeskClient::new(&env, &desk_addr);
    desk.initialize(&admin, &registry_addr, &voucher_addr, &token_addr);

    Fixture {
        env,
        desk_addr,
        registry_addr,
        voucher_addr,
        token_addr,
        desk,
        voucher,
        registry,
        token: token_client,
        admin,
        sponsor,
        funder,
        provider,
        attester,
    }
}

fn patient(env: &Env) -> BytesN<32> {
    BytesN::from_array(env, &[9u8; 32])
}

/// The rules a sponsor starts with: one-for-one, capped, no country or
/// service restriction.
fn rules(env: &Env, match_bps: u32, cap: i128) -> Rules {
    Rules {
        match_bps,
        cap_per_voucher: cap,
        min_voucher_amount: 0,
        min_voucher_age_secs: 0,
        eligible_countries: Vec::new(env),
        eligible_providers: Vec::new(env),
        eligible_service_codes: Vec::new(env),
        max_match_share_bps: 0,

        starts_at: 0,
        ends_at: 0,
        cap_per_provider: 0,
        cap_per_country: 0,
    }
}

/// Geographic targets from `(country, region)` pairs. An empty `region`
/// means the whole country.
fn geo(env: &Env, targets: &[(&str, &str)]) -> GeoRules {
    let mut list = Vec::new(env);
    for (country, region) in targets {
        list.push_back(RegionTarget {
            country: String::from_str(env, country),
            region: String::from_str(env, region),
        });
    }
    GeoRules {
        eligible_regions: list,
    }
}

fn advance(env: &Env, secs: u64) {
    env.ledger().with_mut(|li| li.timestamp += secs);
}

/// Funds an ordinary voucher for the consult, paid by the funder.
fn fund(f: &Fixture) -> u64 {
    f.voucher.create_voucher(
        &f.funder,
        &patient(&f.env),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 30 * DAY),
    )
}

// ----- deposits -----

#[test]
fn deposit_moves_money_into_the_desk() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &1_000_000);

    assert_eq!(f.desk.available_budget(&f.sponsor), 1_000_000);
    assert_eq!(f.token.balance(&f.sponsor), 999_000_000);
    // The money is in the desk, and the desk says so.
    let (_, balance) = f.desk.budget_summary();
    assert_eq!(balance, 1_000_000);
}

#[test]
fn deposit_rejects_a_non_positive_amount() {
    let f = setup();
    assert_eq!(
        f.desk.try_deposit(&f.sponsor, &0),
        Err(Ok(SponsorError::InvalidAmount))
    );
    assert_eq!(
        f.desk.try_deposit(&f.sponsor, &-1),
        Err(Ok(SponsorError::InvalidAmount))
    );
}

#[test]
fn deposit_needs_the_sponsors_signature() {
    let f = setup();
    f.env.mock_auths(&[]);
    let err = f.desk.try_deposit(&f.sponsor, &1_000_000);
    assert!(err.is_err(), "an unsigned deposit must not go through");
}

// ----- rules -----

#[test]
fn rules_are_stored_and_read_back() {
    let f = setup();
    let rules = Rules {
        match_bps: 5_000,
        cap_per_voucher: 500_000,
        min_voucher_amount: 1_000,
        min_voucher_age_secs: 60,
        eligible_countries: vec![&f.env, String::from_str(&f.env, "NG")],
        eligible_providers: Vec::new(&f.env),
        eligible_service_codes: vec![&f.env, CONSULT],
        max_match_share_bps: 0,

        starts_at: 0,
        ends_at: 0,
        cap_per_provider: 0,
        cap_per_country: 0,
    };
    f.desk.set_rules(&f.sponsor, &rules);

    assert_eq!(f.desk.get_rules(&f.sponsor), Some(rules));
}

#[test]
fn rules_outside_what_the_desk_accepts_are_rejected() {
    let f = setup();

    let mut bad = rules(&f.env, ONE_FOR_ONE, 1_000);
    bad.match_bps = 0;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, 1_000);
    bad.match_bps = MAX_MATCH_BPS + 1;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, 1_000);
    bad.cap_per_voucher = 0;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, 1_000);
    bad.min_voucher_amount = -1;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, 1_000);
    bad.eligible_countries = vec![&f.env, String::from_str(&f.env, "NGA")];
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, 1_000);
    bad.max_match_share_bps = MAX_MATCH_BPS + 1;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );
}

// ----- matching -----

#[test]
fn a_match_creates_a_linked_voucher_for_the_same_care() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    // The matching voucher is an ordinary voucher for the same care.
    let summary = f.voucher.voucher_summary(&matched).unwrap();
    let original_summary = f.voucher.voucher_summary(&original).unwrap();
    assert_eq!(summary.0, original_summary.0, "same beneficiary");
    assert_eq!(summary.2, original_summary.2, "same clinic");
    assert_eq!(summary.3, original_summary.3, "same service");
    assert_eq!(summary.4, CONSULT_PRICE, "matched for the same amount");
    assert_eq!(summary.7, original_summary.7, "expires with the original");

    // It is funded by the desk, and the money is in the voucher's escrow.
    assert_eq!(summary.1, f.desk_addr, "the desk funded the match");
    assert_eq!(f.voucher.escrow_summary().0, 2 * CONSULT_PRICE);

    // The two are linked both ways.
    let record = f.desk.get_match(&original).unwrap();
    assert_eq!(record.original_voucher_id, original);
    assert_eq!(record.matched_voucher_id, matched);
    assert_eq!(record.amount, CONSULT_PRICE);
    assert_eq!(record.sponsor, f.sponsor);
    let back = f.desk.get_match_of(&matched).unwrap();
    assert_eq!(back, record);
}

#[test]
fn a_match_spends_the_budget_and_not_a_penny_more() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);

    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - CONSULT_PRICE);
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(account.deposited, BUDGET);
    assert_eq!(account.committed, CONSULT_PRICE);
    assert_eq!(account.withdrawn, 0);
}

#[test]
fn the_cap_limits_what_one_voucher_costs() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // Ten times the voucher's amount, but only 3_500_000 is allowed (the
    // voucher contract takes at most 20% above the 3_000_000 price).
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, 100_000, 3_500_000));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    let summary = f.voucher.voucher_summary(&matched).unwrap();
    assert_eq!(summary.4, 3_500_000, "the match is capped");
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - 3_500_000);
}

#[test]
fn the_ratio_decides_how_much_is_added() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // 1.2 to 1: the most the voucher contract accepts above the price.
    f.desk.set_rules(&f.sponsor, &rules(&f.env, 12_000, CAP));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    let summary = f.voucher.voucher_summary(&matched).unwrap();
    assert_eq!(
        summary.4,
        CONSULT_PRICE * 6 / 5,
        "1.2 times the funded amount"
    );
}

#[test]
fn max_match_share_bps_rejects_a_match_above_it() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // 1.2 to 1, the most the voucher contract accepts above the price, but
    // capped at matching the voucher's own amount one-for-one: the match
    // would be 3,600,000 and the cap only allows 3,000,000.
    let mut rules = rules(&f.env, 12_000, CAP);
    rules.max_match_share_bps = ONE_FOR_ONE;
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::MatchExceedsShareCap))
    );
}

#[test]
fn max_match_share_bps_allows_a_match_at_or_under_it() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // The same 1.2x match, but the cap is now 150% of the voucher's own
    // amount (4,500,000), well above the 3,600,000 match.
    let mut rules = rules(&f.env, 12_000, CAP);
    rules.max_match_share_bps = 15_000;
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    let summary = f.voucher.voucher_summary(&matched).unwrap();
    assert_eq!(summary.4, CONSULT_PRICE * 6 / 5);
}

#[test]
fn max_match_share_bps_zero_means_no_percentage_cap() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // The default from `rules()`: no percentage cap, only the ratio and the
    // absolute cap apply.
    f.desk.set_rules(&f.sponsor, &rules(&f.env, 12_000, CAP));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);
    let summary = f.voucher.voucher_summary(&matched).unwrap();
    assert_eq!(summary.4, CONSULT_PRICE * 6 / 5);
}

#[test]
fn a_match_below_the_service_price_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // Half of the voucher, which is less than the price of the care.
    f.desk.set_rules(&f.sponsor, &rules(&f.env, 5_000, CAP));

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::MatchBelowPrice))
    );
}

#[test]
fn a_sponsor_cannot_match_its_own_voucher() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let own = f.voucher.create_voucher(
        &f.sponsor,
        &patient(&f.env),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 30 * DAY),
    );
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &own),
        Err(Ok(SponsorError::SelfMatchNotAllowed))
    );
}

#[test]
fn a_voucher_can_only_be_matched_once() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::AlreadyMatched))
    );
}

#[test]
fn a_voucher_that_does_not_exist_cannot_be_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &999),
        Err(Ok(SponsorError::VoucherNotFound))
    );
}

#[test]
fn a_claimed_voucher_cannot_be_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.voucher.claim(&f.provider, &original);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::VoucherNotFunded))
    );
}

#[test]
fn an_expired_voucher_cannot_be_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = f.voucher.create_voucher(
        &f.funder,
        &patient(&f.env),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 60),
    );
    advance(&f.env, 61);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::VoucherExpired))
    );
}

#[test]
fn a_voucher_funded_too_recently_does_not_qualify() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.min_voucher_age_secs = DAY;
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::VoucherTooNew))
    );

    // A day later it qualifies.
    advance(&f.env, DAY);
    f.desk.match_voucher(&f.sponsor, &original);
}

#[test]
fn a_voucher_below_the_minimum_does_not_qualify() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.min_voucher_amount = CONSULT_PRICE * 2;
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::VoucherTooSmall))
    );
}

#[test]
fn a_clinic_outside_the_sponsors_countries_does_not_qualify() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.eligible_countries = vec![&f.env, String::from_str(&f.env, "KE")];
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::CountryNotEligible))
    );
}

#[test]
fn a_clinic_in_one_of_the_sponsors_countries_qualifies() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.eligible_countries = vec![
        &f.env,
        String::from_str(&f.env, "KE"),
        String::from_str(&f.env, "NG"),
    ];
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);
}

#[test]
fn a_service_outside_the_sponsors_list_does_not_qualify() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.eligible_service_codes = vec![&f.env, 999u32];
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::ServiceNotEligible))
    );
}

#[test]
fn a_service_on_the_sponsors_list_qualifies() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.eligible_service_codes = vec![&f.env, CONSULT];
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);
}

#[test]
fn a_sponsor_without_rules_matches_nothing() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::RulesNotSet))
    );
}

#[test]
fn a_sponsor_cannot_match_a_voucher_the_desk_funded() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    // The matching voucher is funded by the desk, so it cannot be matched
    // again: that would pay the payer of the match.
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &matched),
        Err(Ok(SponsorError::SelfMatchNotAllowed))
    );
}

#[test]
fn a_clinic_that_is_no_longer_active_cannot_be_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.registry.set_provider_status(
        &f.admin,
        &f.provider,
        &ProviderStatus::Suspended,
        &REASON_VERIFIED,
    );
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::ProviderNotEligible))
    );
}

#[test]
fn a_paused_service_cannot_be_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.registry
        .set_service_available(&f.provider, &CONSULT, &false);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::ServiceUnavailable))
    );
}

#[test]
fn a_service_the_clinic_delisted_cannot_be_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.registry.remove_service(&f.provider, &CONSULT);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::ServiceNotEligible))
    );
}

#[test]
fn a_match_of_nothing_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // A hundredth of a percent of a cheap voucher rounds down to nothing.
    f.desk.set_rules(&f.sponsor, &rules(&f.env, 1, CAP));

    let cheap = f.voucher.create_voucher(
        &f.funder,
        &patient(&f.env),
        &f.provider,
        &CHEAP,
        &CHEAP_PRICE,
        &(START_TIME + 30 * DAY),
    );
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &cheap),
        Err(Ok(SponsorError::MatchTooSmall))
    );
}

// ----- budget -----

#[test]
fn the_budget_runs_out() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &CONSULT_PRICE);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let first = fund(&f);
    f.desk.match_voucher(&f.sponsor, &first);
    assert_eq!(f.desk.available_budget(&f.sponsor), 0);

    let second = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &second),
        Err(Ok(SponsorError::BudgetExhausted))
    );
}

#[test]
fn a_sponsor_cannot_match_more_than_its_budget() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &(CONSULT_PRICE - 1));
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::BudgetExhausted))
    );
}

#[test]
fn too_many_open_matches_are_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &1_000_000_000);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    for _ in 0..MAX_OPEN_MATCHES {
        let original = fund(&f);
        f.desk.match_voucher(&f.sponsor, &original);
    }
    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::TooManyOpenMatches))
    );
}

// ----- exposure caps -----

#[test]
fn the_per_provider_cap_limits_total_matches_to_one_clinic() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.cap_per_provider = CONSULT_PRICE + CONSULT_PRICE / 2;
    f.desk.set_rules(&f.sponsor, &rules);

    let first = fund(&f);
    f.desk.match_voucher(&f.sponsor, &first);
    assert_eq!(
        f.desk.get_exposure(&f.sponsor, &f.provider),
        (CONSULT_PRICE, CONSULT_PRICE)
    );

    let second = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &second),
        Err(Ok(SponsorError::CapExceeded))
    );
}

#[test]
fn the_per_country_cap_limits_total_matches_in_one_country() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.cap_per_country = CONSULT_PRICE + CONSULT_PRICE / 2;
    f.desk.set_rules(&f.sponsor, &rules);

    let first = fund(&f);
    f.desk.match_voucher(&f.sponsor, &first);

    // A second clinic in the same country is still under the clinic cap but
    // takes the country above its cap.
    let other = Address::generate(&f.env);
    f.registry.register_provider(
        &other,
        &String::from_str(&f.env, "Second Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    f.registry
        .set_provider_status(&f.admin, &other, &ProviderStatus::Active, &REASON_VERIFIED);
    f.registry.upsert_service(
        &other,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &CONSULT_PRICE,
        &None::<String>,
    );
    let second = f.voucher.create_voucher(
        &f.funder,
        &patient(&f.env),
        &other,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 30 * DAY),
    );
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &second),
        Err(Ok(SponsorError::CountryCapExceeded))
    );
    assert_eq!(f.desk.get_exposure(&f.sponsor, &other), (0, CONSULT_PRICE));
}

#[test]
fn rules_reject_a_negative_country_cap() {
    let f = setup();
    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.cap_per_country = -1;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );
}

// ----- withdrawal -----

#[test]
fn a_sponsor_withdraws_its_unused_budget() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);

    // The match is escrowed, so only the rest is the sponsor's to take.
    f.desk.withdraw(&f.sponsor, &(BUDGET - CONSULT_PRICE));
    assert_eq!(f.desk.available_budget(&f.sponsor), 0);
    assert_eq!(
        f.token.balance(&f.sponsor),
        1_000_000_000 - BUDGET + BUDGET - CONSULT_PRICE
    );
}

#[test]
fn a_sponsor_cannot_withdraw_money_it_matched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);

    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &BUDGET),
        Err(Ok(SponsorError::WithdrawExceedsBudget))
    );
}

#[test]
fn a_withdrawal_of_nothing_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &0),
        Err(Ok(SponsorError::InvalidAmount))
    );
}

// ----- reclaiming expired budget -----

#[test]
fn reclaim_without_a_configured_expiry_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // `rules()` leaves `ends_at` at its default, `0`.
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    assert_eq!(
        f.desk.try_reclaim_expired_budget(&f.sponsor),
        Err(Ok(SponsorError::NoExpiryConfigured))
    );
}

#[test]
fn reclaim_before_the_sponsors_own_rules_have_ever_been_set_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    // No `set_rules` call at all: `ends_at` reads as `0`, same as an
    // explicit but unset campaign.
    assert_eq!(
        f.desk.try_reclaim_expired_budget(&f.sponsor),
        Err(Ok(SponsorError::NoExpiryConfigured))
    );
}

#[test]
fn reclaim_before_the_expiry_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.ends_at = START_TIME + DAY;
    f.desk.set_rules(&f.sponsor, &rules);

    assert_eq!(
        f.desk.try_reclaim_expired_budget(&f.sponsor),
        Err(Ok(SponsorError::CampaignNotExpired))
    );

    // Still refused exactly at the expiry: it must have passed, not merely
    // arrived.
    advance(&f.env, DAY);
    assert_eq!(
        f.desk.try_reclaim_expired_budget(&f.sponsor),
        Err(Ok(SponsorError::CampaignNotExpired))
    );
}

#[test]
fn reclaim_after_the_expiry_returns_all_unmatched_budget() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.ends_at = START_TIME + DAY;
    f.desk.set_rules(&f.sponsor, &rules);

    advance(&f.env, DAY + 1);
    let reclaimed = f.desk.reclaim_expired_budget(&f.sponsor);

    assert_eq!(reclaimed, BUDGET);
    assert_eq!(f.desk.available_budget(&f.sponsor), 0);
    assert_eq!(f.token.balance(&f.sponsor), 1_000_000_000);
}

#[test]
fn reclaim_leaves_an_already_matched_voucher_untouched() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.ends_at = START_TIME + DAY;
    f.desk.set_rules(&f.sponsor, &rules);

    // Matched before the campaign expires.
    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    advance(&f.env, DAY + 1);
    let reclaimed = f.desk.reclaim_expired_budget(&f.sponsor);

    // Only the unmatched remainder came back; the match itself, and its
    // escrow, are untouched.
    assert_eq!(reclaimed, BUDGET - CONSULT_PRICE);
    assert_eq!(f.desk.available_budget(&f.sponsor), 0);
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(account.committed, CONSULT_PRICE);
    let summary = f.voucher.voucher_summary(&matched).unwrap();
    assert_eq!(
        summary.4, CONSULT_PRICE,
        "the matching voucher is unaffected"
    );

    // The clinic can still claim, be attested and settled normally.
    f.voucher.claim(&f.provider, &matched);
    f.voucher.attest(&f.attester, &matched);
    advance(&f.env, 72 * 60 * 60 + 1);
    f.voucher.settle(&matched);
}

#[test]
fn reclaiming_twice_in_a_row_reclaims_nothing_the_second_time() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.ends_at = START_TIME + DAY;
    f.desk.set_rules(&f.sponsor, &rules);

    advance(&f.env, DAY + 1);
    f.desk.reclaim_expired_budget(&f.sponsor);
    let second = f.desk.reclaim_expired_budget(&f.sponsor);

    assert_eq!(second, 0, "there is nothing left to reclaim");
    assert_eq!(f.token.balance(&f.sponsor), 1_000_000_000);
}

#[test]
fn reclaim_needs_the_sponsors_signature() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.ends_at = START_TIME + DAY;
    f.desk.set_rules(&f.sponsor, &rules);
    advance(&f.env, DAY + 1);

    f.env.mock_auths(&[]);
    let err = f.desk.try_reclaim_expired_budget(&f.sponsor);
    assert!(err.is_err(), "an unsigned reclaim must not go through");
}

// ----- refunds and settlement -----

#[test]
fn a_refunded_match_gives_the_budget_back() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - CONSULT_PRICE);

    // The care never happened, so the matching voucher is refunded and the
    // money comes back to the desk.
    advance(&f.env, 31 * DAY);
    f.voucher.refund(&matched);

    // The books are only up to date once they are reconciled.
    f.desk.reconcile_sponsor(&f.sponsor);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET);
    assert_eq!(f.desk.budget_summary(), (BUDGET, BUDGET));
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(account.committed, CONSULT_PRICE);
    assert_eq!(account.refunded, CONSULT_PRICE);
    assert_eq!(account.committed, CONSULT_PRICE);
    assert!(account.open_matches.is_empty());
    assert_eq!(f.desk.get_exposure(&f.sponsor, &f.provider), (0, 0));
}

#[test]
fn a_settled_match_stays_spent() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    // The clinic delivers and an attester confirms it.
    f.voucher.claim(&f.provider, &matched);
    f.voucher.attest(&f.attester, &matched);
    // Settlement waits for the dispute window to close.
    advance(&f.env, 73 * 60 * 60);
    f.voucher.settle(&matched);

    f.desk.reconcile_sponsor(&f.sponsor);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - CONSULT_PRICE);
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(account.committed, CONSULT_PRICE);
    assert_eq!(account.refunded, 0);
    assert!(account.open_matches.is_empty());
}

// ----- administration -----

#[test]
fn the_desk_can_be_paused_and_unpaused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &1_000);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    f.desk.set_paused(&f.admin, &true);

    assert_eq!(
        f.desk.try_deposit(&f.sponsor, &1_000),
        Err(Ok(SponsorError::Paused))
    );
    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::Paused))
    );

    // Withdrawals keep working while paused: money already here is not
    // trapped.
    f.desk.withdraw(&f.sponsor, &1_000);
    f.desk.set_paused(&f.admin, &false);
    f.desk.deposit(&f.sponsor, &1_000);
}

#[test]
fn only_the_admin_can_pause_the_desk() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.desk.try_set_paused(&stranger, &true),
        Err(Ok(SponsorError::NotAuthorized))
    );
}

#[test]
fn the_admin_role_moves_in_two_steps() {
    let f = setup();
    let new_admin = Address::generate(&f.env);

    f.desk.propose_admin(&f.admin, &new_admin);
    assert_eq!(f.desk.get_pending_admin(), Some(new_admin.clone()));
    // The old admin is still the admin until the nomination is accepted.
    assert_eq!(f.desk.get_config().admin, f.admin);

    f.desk.accept_admin(&new_admin);
    assert_eq!(f.desk.get_config().admin, new_admin);
    assert_eq!(f.desk.get_pending_admin(), None);
}

#[test]
fn accepting_an_admin_nomination_needs_the_nominee() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    let stranger = Address::generate(&f.env);

    f.desk.propose_admin(&f.admin, &new_admin);
    assert_eq!(
        f.desk.try_accept_admin(&stranger),
        Err(Ok(SponsorError::NotAuthorized))
    );
}

#[test]
fn there_is_no_admin_to_accept_without_a_nomination() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    assert_eq!(
        f.desk.try_accept_admin(&new_admin),
        Err(Ok(SponsorError::NoPendingAdmin))
    );
}

#[test]
fn a_desk_cannot_be_initialised_twice() {
    let f = setup();
    assert_eq!(
        f.desk
            .try_initialize(&f.admin, &f.registry_addr, &f.voucher_addr, &f.token_addr,),
        Err(Ok(SponsorError::AlreadyInitialized))
    );
}

// ----- views -----

#[test]
fn an_unknown_sponsor_has_an_empty_account() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let account = f.desk.get_sponsor(&stranger);
    assert_eq!(account.deposited, 0);
    assert_eq!(account.sponsor, stranger);
    assert_eq!(f.desk.get_rules(&stranger), None);
    assert_eq!(f.desk.available_budget(&stranger), 0);
}

#[test]
fn the_version_is_the_crate_version() {
    let f = setup();
    assert_eq!(
        f.desk.version(),
        String::from_str(&f.env, env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn contract_info_is_stored_in_instance_storage() {
    let f = setup();
    let info = f.desk.contract_info();
    assert_eq!(info.version, sci_common::CONTRACT_VERSION);
    assert_eq!(info.features, crate::FEATURES);
    assert!(info.has_feature(crate::FEATURE_PAUSE));
    assert!(info.has_feature(crate::FEATURE_PER_PROVIDER_CAP));
    assert!(info.has_feature(crate::FEATURE_RECONCILE));
    let contract = f.desk_addr.clone();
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

// ----- authorisation matrix -----
//
// One row per public function: the exact signer it must demand, and nothing
// else. The host records one entry per address a `require_auth()` was made
// for during an invocation, so comparing `env.auths()` with the expected
// signer catches both kinds of mistake:
//
//   * a missing `require_auth()` — anyone could spend another party's
//     budget, and
//   * an extra `require_auth()` — a call that a relayer could have made
//     would start needing a signature.
//
// The table in `docs/developers/contracts.md` is the rendered form of this
// same list, and `authorisation_table_in_the_docs_matches_the_matrix` fails
// when the two drift.
//
// What breaks if this is wrong: `reconcile_sponsor` is deliberately
// permissionless — it only brings the books up to date — while every call
// that moves money has to be signed by the party whose money it is.

use soroban_sdk::xdr::{ContractEvent, ContractEventBody, ScVal};

/// A plain fixture plus the address the `accept_admin` row needs. It is
/// generated here rather than in `setup()` so every other test keeps the same
/// generated addresses — and therefore the same snapshots.
struct AuthFixture {
    f: Fixture,
    /// Never used as admin: the nominee for the `accept_admin` row.
    new_admin: Address,
}

impl AuthFixture {
    fn new() -> Self {
        let f = setup();
        let new_admin = Address::generate(&f.env);
        Self { f, new_admin }
    }
}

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

fn sponsor_addr(f: &AuthFixture) -> Address {
    f.f.sponsor.clone()
}

fn admin_addr(f: &AuthFixture) -> Address {
    f.f.admin.clone()
}

fn new_admin_addr(f: &AuthFixture) -> Address {
    f.new_admin.clone()
}

/// Every public function of the sponsorship desk, in declaration order.
const AUTH_MATRIX: &[AuthCase] = &[
    AuthCase {
        function: "initialize",
        auth: Auth::Free("none (one-shot)"),
    },
    AuthCase {
        function: "deposit",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "set_rules",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "set_geo_rules",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "match_voucher",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "set_epoch_config",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "create_commitment",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "process_commitment",
        auth: Auth::Free("none (permissionless)"),
    },
    AuthCase {
        function: "cancel_commitment",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "withdraw",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "reclaim_expired_budget",
        auth: signer("`sponsor`", sponsor_addr),
    },
    AuthCase {
        function: "reconcile_sponsor",
        auth: Auth::Free("none (permissionless)"),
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
        function: "set_paused",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "get_config",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_sponsor",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_rules",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_geo_rules",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_epoch_config",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "current_epoch",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_commitment",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "commitments_of",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "commitment_ledger",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "reserved_budget",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "epoch_stats",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "leaderboard",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "available_budget",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_match",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_exposure",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_match_of",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "budget_summary",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_pending_admin",
        auth: Auth::Free("none (view)"),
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
}

fn case_run(env: &Env) -> CaseRun {
    let resources = env.cost_estimate().resources();
    CaseRun {
        auths: recorded_auths(env),
        reads: resources.memory_read_entries,
        writes: resources.write_entries,
    }
}

/// Runs `function` in the state that makes it a valid call, so the only thing
/// under test is who it demands. Every arm leaves the function under test as
/// the last invocation, which is what `env.auths()` and the resource meter
/// report.
fn run_case(f: &AuthFixture, function: &str) -> CaseRun {
    let desk = &f.f.desk;
    let env = &f.f.env;

    match function {
        // One-shot setup needs a fresh contract, so it cannot share the
        // fixture: assert on an env that has never been initialised.
        "initialize" => {
            let env = Env::default();
            env.mock_all_auths();
            let a = Address::generate(&env);
            let address = env.register(SponsorDesk, ());
            SponsorDeskClient::new(&env, &address).initialize(&a, &a, &a, &a);
            return case_run(&env);
        }
        "deposit" => {
            desk.deposit(&f.f.sponsor, &BUDGET);
        }
        "set_rules" => {
            desk.set_rules(&f.f.sponsor, &rules(env, ONE_FOR_ONE, CAP));
        }
        "set_geo_rules" => {
            desk.set_geo_rules(&f.f.sponsor, &geo(env, &[("NG", "LA")]));
        }
        "set_epoch_config" => {
            desk.set_epoch_config(&f.f.admin, &DAY, &START_TIME);
        }
        "create_commitment" => {
            desk.set_epoch_config(&f.f.admin, &DAY, &START_TIME);
            desk.deposit(&f.f.sponsor, &BUDGET);
            desk.set_rules(&f.f.sponsor, &rules(env, ONE_FOR_ONE, CAP));
            desk.create_commitment(&f.f.sponsor, &1_000, &START_TIME, &(START_TIME + DAY));
        }
        "process_commitment" => {
            desk.set_epoch_config(&f.f.admin, &DAY, &START_TIME);
            desk.deposit(&f.f.sponsor, &BUDGET);
            desk.set_rules(&f.f.sponsor, &rules(env, ONE_FOR_ONE, CAP));
            let id = desk.create_commitment(&f.f.sponsor, &1_000, &START_TIME, &(START_TIME + DAY));
            desk.process_commitment(&id);
        }
        "cancel_commitment" => {
            desk.set_epoch_config(&f.f.admin, &DAY, &START_TIME);
            desk.deposit(&f.f.sponsor, &BUDGET);
            desk.set_rules(&f.f.sponsor, &rules(env, ONE_FOR_ONE, CAP));
            let id = desk.create_commitment(&f.f.sponsor, &1_000, &START_TIME, &(START_TIME + DAY));
            desk.cancel_commitment(&f.f.sponsor, &id);
        }
        "match_voucher" => {
            desk.deposit(&f.f.sponsor, &BUDGET);
            desk.set_rules(&f.f.sponsor, &rules(env, ONE_FOR_ONE, CAP));
            let id = fund(&f.f);
            desk.match_voucher(&f.f.sponsor, &id);
        }
        "withdraw" => {
            desk.deposit(&f.f.sponsor, &BUDGET);
            desk.withdraw(&f.f.sponsor, &BUDGET);
        }
        "reclaim_expired_budget" => {
            desk.deposit(&f.f.sponsor, &BUDGET);
            let mut r = rules(env, ONE_FOR_ONE, CAP);
            r.ends_at = f.f.env.ledger().timestamp() + 1;
            desk.set_rules(&f.f.sponsor, &r);
            advance(&f.f.env, 2);
            desk.reclaim_expired_budget(&f.f.sponsor);
        }
        "reconcile_sponsor" => {
            desk.reconcile_sponsor(&f.f.sponsor);
        }
        "propose_admin" => {
            desk.propose_admin(&f.f.admin, &f.new_admin);
        }
        "accept_admin" => {
            desk.propose_admin(&f.f.admin, &f.new_admin);
            desk.accept_admin(&f.new_admin);
        }
        "set_paused" => {
            desk.set_paused(&f.f.admin, &true);
        }
        "get_config" => {
            desk.get_config();
        }
        "get_sponsor" => {
            desk.get_sponsor(&f.f.sponsor);
        }
        "get_rules" => {
            desk.get_rules(&f.f.sponsor);
        }
        "get_geo_rules" => {
            desk.get_geo_rules(&f.f.sponsor);
        }
        "get_epoch_config" => {
            desk.get_epoch_config();
        }
        "current_epoch" => {
            desk.current_epoch();
        }
        "get_commitment" => {
            desk.get_commitment(&0);
        }
        "commitments_of" => {
            desk.commitments_of(&f.f.sponsor);
        }
        "commitment_ledger" => {
            desk.commitment_ledger(&f.f.sponsor, &0, &10);
        }
        "reserved_budget" => {
            desk.reserved_budget(&f.f.sponsor);
        }
        "epoch_stats" => {
            desk.epoch_stats(&0, &f.f.sponsor);
        }
        "leaderboard" => {
            desk.leaderboard(&0, &0, &10);
        }
        "available_budget" => {
            desk.available_budget(&f.f.sponsor);
        }
        "get_match" => {
            desk.get_match(&1);
        }
        "get_exposure" => {
            desk.get_exposure(&f.f.sponsor, &f.f.provider);
        }
        "get_match_of" => {
            desk.get_match_of(&1);
        }
        "budget_summary" => {
            desk.budget_summary();
        }
        "get_pending_admin" => {
            desk.get_pending_admin();
        }
        "version" => {
            desk.version();
        }
        "contract_info" => {
            desk.contract_info();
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
             If that is intentional, every caller and relayer has to change",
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

    let rows = doc_rows(DOCS, "sponsor");
    assert_eq!(
        rows.len(),
        AUTH_MATRIX.len(),
        "docs/developers/contracts.md documents {} sponsor functions but the matrix has {}",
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
        "storage reads or writes changed for a sponsor entry point. If the change is \
         intentional, run `just storage-counts` and explain the new cost in the pull \
         request; if it is not, the call is doing more ledger work than it used to",
    );
}

// ----- event snapshots -----
//
// Every event this contract can publish is pinned here: the topic list and
// the exact set of data fields. A change to any of them fails with a message
// naming the decoder that would break, because the indexer in
// sci-healthcare-backend reads these by name.

/// The event's topics, as published (topic 0 is the event name).
fn topics(e: &ContractEvent) -> &[ScVal] {
    match &e.body {
        ContractEventBody::V0(v0) => &v0.topics,
    }
}

/// The event's data map, or `None` when it is not a map.
fn data(e: &ContractEvent) -> Option<&soroban_sdk::xdr::VecM<soroban_sdk::xdr::ScMapEntry>> {
    let data = match &e.body {
        ContractEventBody::V0(v0) => &v0.data,
    };
    match data {
        ScVal::Map(Some(map)) => Some(map),
        _ => None,
    }
}

/// The text of a `Symbol` value, or `None` when it is not one.
fn symbol(v: &ScVal) -> Option<&str> {
    match v {
        ScVal::Symbol(s) => (&s.0).try_into().ok(),
        _ => None,
    }
}

fn field(e: &ContractEvent, name: &str) -> ScVal {
    let entries = data(e).unwrap_or_else(|| panic!("event has no data map: {e:?}"));
    for entry in entries.iter() {
        if symbol(&entry.key) == Some(name) {
            return entry.val.clone();
        }
    }
    panic!("event has no field `{name}`: {e:?}");
}

/// The declared fields present on the event, in the order the data map
/// carries them (an XDR map is sorted by key, so this is stable).
fn field_names(e: &ContractEvent) -> std::vec::Vec<&str> {
    let entries = data(e).unwrap_or_else(|| panic!("event data is not a map: {e:?}"));
    entries
        .iter()
        .filter_map(|entry| symbol(&entry.key))
        .collect()
}

fn field_u32(e: &ContractEvent, name: &str) -> u32 {
    match field(e, name) {
        ScVal::U32(v) => v,
        other => panic!("event field {name} is {other:?}, want u32"),
    }
}

fn field_u64(e: &ContractEvent, name: &str) -> u64 {
    match field(e, name) {
        ScVal::U64(v) => v,
        other => panic!("event field {name} is {other:?}, want u64"),
    }
}

fn field_i128(e: &ContractEvent, name: &str) -> i128 {
    match field(e, name) {
        ScVal::I128(parts) => i128::from(&parts),
        other => panic!("event field {name} is {other:?}, want i128"),
    }
}

fn field_address(env: &Env, e: &ContractEvent, name: &str) -> Address {
    use soroban_sdk::TryFromVal;

    let value = field(e, name);
    match &value {
        ScVal::Address(_) => Address::try_from_val(env, &value)
            .unwrap_or_else(|_| panic!("event field `{name}` is not a usable address")),
        other => panic!("event field `{name}` is {other:?}, want an address"),
    }
}

/// Asserts the event name (topic 0), the extra topics, and the exact set of
/// data fields — the layout an indexer decodes.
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

/// The desk's own events, so the voucher's events do not get in the way.
fn desk_events(f: &Fixture) -> std::vec::Vec<ContractEvent> {
    let events = f.env.events().all().filter_by_contract(&f.desk.address);
    events.events().to_vec()
}

/// Golden-checks `event`'s XDR against the committed fixture at
/// `fixtures/event_xdr/<name>.hex`. Regenerate with
/// `UPDATE_EVENT_XDR_FIXTURES=1 cargo test -p sci-sponsor`.
fn golden(name: &str, event: &ContractEvent) {
    sci_common::testutils::event_xdr_fixture::check_event_xdr(
        env!("CARGO_MANIFEST_DIR"),
        name,
        event,
    );
}

#[test]
fn initialized_event_snapshot() {
    let env = Env::default();
    env.mock_all_auths();
    let a = Address::generate(&env);
    let address = env.register(SponsorDesk, ());
    SponsorDeskClient::new(&env, &address).initialize(&a, &a, &a, &a);

    let events = env.events().all().filter_by_contract(&address);
    let list = events.events();
    assert_eq!(list.len(), 1, "initialize publishes one event");
    let e = list[0].clone();

    assert_layout(&e, "initialized", &[], &["admin"]);
    assert_eq!(field_address(&env, &e, "admin"), a);
    golden("initialized", &e);
}

#[test]
fn budget_deposited_event_snapshot() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);

    let list = desk_events(&f);
    assert_eq!(list.len(), 1, "deposit publishes one event");
    let e = list[0].clone();

    assert_layout(
        &e,
        "budget_deposited",
        &[ScVal::from(&f.sponsor)],
        &["amount", "available"],
    );
    assert_eq!(field_i128(&e, "amount"), BUDGET);
    assert_eq!(field_i128(&e, "available"), BUDGET);
    golden("budget_deposited", &e);
}

#[test]
fn rules_set_event_snapshot() {
    let f = setup();
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let list = desk_events(&f);
    assert_eq!(list.len(), 1, "set_rules publishes one event");
    let e = list[0].clone();

    assert_layout(
        &e,
        "rules_set",
        &[ScVal::from(&f.sponsor)],
        &[
            "match_bps",
            "cap_per_voucher",
            "min_voucher_amount",
            "min_voucher_age_secs",
            "starts_at",
            "ends_at",
            "cap_per_provider",
            "cap_per_country",
            "max_match_share_bps",
        ],
    );
    assert_eq!(field_u32(&e, "match_bps"), ONE_FOR_ONE);
    assert_eq!(field_i128(&e, "cap_per_voucher"), CAP);
    assert_eq!(field_i128(&e, "min_voucher_amount"), 0);
    assert_eq!(field_u64(&e, "min_voucher_age_secs"), 0);
    assert_eq!(field_u32(&e, "max_match_share_bps"), 0);
    golden("rules_set", &e);
}

#[test]
fn match_created_event_snapshot() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    let list = desk_events(&f);
    assert_eq!(list.len(), 1, "a match publishes one event");
    let e = list[0].clone();

    assert_layout(
        &e,
        "match_created",
        &[ScVal::from(&f.sponsor), ScVal::U64(original)],
        &[
            "matched_voucher_id",
            "provider",
            "service_code",
            "amount",
            "matched_at",
        ],
    );
    assert_eq!(field_u64(&e, "matched_voucher_id"), matched);
    assert_eq!(field_address(&f.env, &e, "provider"), f.provider);
    assert_eq!(field_u32(&e, "service_code"), CONSULT);
    assert_eq!(field_i128(&e, "amount"), CONSULT_PRICE);
    assert_eq!(field_u64(&e, "matched_at"), START_TIME);
    golden("match_created", &e);
}

#[test]
fn match_settled_and_refunded_event_snapshots() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);

    // The care never happened: the matching voucher is refunded and the
    // money comes back.
    advance(&f.env, 31 * DAY);
    f.voucher.refund(&matched);
    f.desk.reconcile_sponsor(&f.sponsor);

    let list = desk_events(&f);
    let refunded = list
        .iter()
        .find(|e| symbol(&topics(e)[0]) == Some("match_refunded"))
        .expect("the refund publishes an event");
    assert_layout(
        refunded,
        "match_refunded",
        &[ScVal::from(&f.sponsor)],
        &["matched_voucher_id", "amount"],
    );
    assert_eq!(field_u64(refunded, "matched_voucher_id"), matched);
    assert_eq!(field_i128(refunded, "amount"), CONSULT_PRICE);
    golden("match_refunded", refunded);

    // A settled match publishes the other event.
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);
    f.voucher.claim(&f.provider, &matched);
    f.voucher.attest(&f.attester, &matched);
    advance(&f.env, 73 * 60 * 60);
    f.voucher.settle(&matched);
    f.desk.reconcile_sponsor(&f.sponsor);

    let list = desk_events(&f);
    let settled = list
        .iter()
        .find(|e| symbol(&topics(e)[0]) == Some("match_settled"))
        .expect("the settlement publishes an event");
    assert_layout(
        settled,
        "match_settled",
        &[ScVal::from(&f.sponsor)],
        &["matched_voucher_id", "amount"],
    );
    assert_eq!(field_u64(settled, "matched_voucher_id"), matched);
    assert_eq!(field_i128(settled, "amount"), CONSULT_PRICE);
    golden("match_settled", settled);
}

#[test]
fn budget_withdrawn_event_snapshot() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk.withdraw(&f.sponsor, &1_000);

    let list = desk_events(&f);
    let withdrawn = list
        .iter()
        .find(|e| symbol(&topics(e)[0]) == Some("budget_withdrawn"))
        .expect("the withdrawal publishes an event");
    assert_layout(
        withdrawn,
        "budget_withdrawn",
        &[ScVal::from(&f.sponsor)],
        &["amount", "available"],
    );
    assert_eq!(field_i128(withdrawn, "amount"), 1_000);
    assert_eq!(field_i128(withdrawn, "available"), BUDGET - 1_000);
    golden("budget_withdrawn", withdrawn);
}

#[test]
fn budget_reclaimed_event_snapshot() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.ends_at = START_TIME + DAY;
    f.desk.set_rules(&f.sponsor, &rules);
    advance(&f.env, DAY + 1);
    f.desk.reclaim_expired_budget(&f.sponsor);

    let list = desk_events(&f);
    let reclaimed = list
        .iter()
        .find(|e| symbol(&topics(e)[0]) == Some("budget_reclaimed"))
        .expect("the reclaim publishes an event");
    assert_layout(
        reclaimed,
        "budget_reclaimed",
        &[ScVal::from(&f.sponsor)],
        &["amount", "available"],
    );
    assert_eq!(field_i128(reclaimed, "amount"), BUDGET);
    assert_eq!(field_i128(reclaimed, "available"), 0);
    golden("budget_reclaimed", reclaimed);
}

#[test]
fn admin_events_snapshot() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    f.desk.propose_admin(&f.admin, &new_admin);

    let list = desk_events(&f);
    let proposed = list
        .iter()
        .find(|e| symbol(&topics(e)[0]) == Some("admin_proposed"))
        .expect("the nomination publishes an event");
    assert_layout(
        proposed,
        "admin_proposed",
        &[ScVal::from(&f.admin)],
        &["pending_admin"],
    );
    assert_eq!(field_address(&f.env, proposed, "pending_admin"), new_admin);
    golden("admin_proposed", proposed);

    f.desk.accept_admin(&new_admin);
    let list = desk_events(&f);
    let changed = list
        .iter()
        .find(|e| symbol(&topics(e)[0]) == Some("admin_changed"))
        .expect("the handover publishes an event");
    assert_layout(changed, "admin_changed", &[], &["new_admin"]);
    assert_eq!(field_address(&f.env, changed, "new_admin"), new_admin);
    golden("admin_changed", changed);
}

// ----- storage lifetime (TTL) -----
//
// Soroban archives persistent entries whose TTL lapses. This contract extends
// TTL on every sponsor account it reads or writes, and on every instance
// write, so a sponsor that comes back after a quiet month finds its budget
// and its rules where it left them.
//
// The tests below also jump past each entry's TTL outright — the persistent
// `Sponsor`, `Match` and `OriginalOf` entries (90 days) and the whole
// instance holding `Config`, `PendingAdmin` and `Totals` (30 days) — and
// exercise the first access after archival. That access is an ordinary
// contract call with no explicit restore step, which is the actual host
// behaviour, in the test host and on chain alike: a lapsed persistent or
// instance entry is archived, not deleted, and the host restores it when a
// transaction's footprint touches it, so the contract never sees an
// "archived" error and has no restore call to make. On chain the restore is
// charged to that transaction, and a transaction whose footprint does not
// declare the archived entry fails cleanly at the host level, before any
// contract code runs, leaving state untouched; the caller resubmits with
// the restore in the footprint. So access after archival cannot half-apply
// inside this contract: it either restores-and-runs or does not run at all.
// What the contract itself owes is the bump afterwards, so the restored
// entry is pushed back out to a full TTL instead of lapsing again at the
// host's minimum restored TTL — that is what each test asserts alongside
// the intact value.
//
// What breaks if this is wrong: a sponsor whose budget, rules or match
// record came back wrong (or not at all) after a quiet quarter loses money
// it deposited or double-matches a voucher; totals that did not survive
// archival break the solvency view the desk is audited by.

const DAY_IN_LEDGERS: u32 = 17_280;
const SEVEN_DAYS: u32 = 7 * DAY_IN_LEDGERS;
const THIRTY_DAYS: u32 = 30 * DAY_IN_LEDGERS;
const NINETY_DAYS: u32 = 90 * DAY_IN_LEDGERS;

fn advance_days(f: &Fixture, days: u32) {
    f.env.ledger().with_mut(|li| {
        li.sequence_number += days * DAY_IN_LEDGERS;
        li.timestamp += u64::from(days) * 24 * 60 * 60;
    });
}

fn instance_ttl(f: &Fixture) -> u32 {
    let contract = f.desk.address.clone();
    f.env
        .as_contract(&contract, || f.env.storage().instance().get_ttl())
}

fn sponsor_ttl(f: &Fixture) -> u32 {
    let contract = f.desk.address.clone();
    let key = crate::DataKey::Sponsor(f.sponsor.clone());
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

fn persistent_ttl(f: &Fixture, key: &crate::DataKey) -> u32 {
    let contract = f.desk.address.clone();
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(key))
}

/// Whether a persistent entry exists at all, live or archived. The test
/// host's entry set includes archived entries, so this distinguishes a
/// never-written entry from one that is present — it does not by itself say
/// whether the entry is still live. Reading the entry set does not restore
/// anything.
fn persistent_entry_exists(f: &Fixture, key: &crate::DataKey) -> bool {
    use soroban_sdk::IntoVal;

    let contract = f.desk.address.clone();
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
fn persistent_live_until(f: &Fixture, key: &crate::DataKey) -> u32 {
    f.env.ledger().sequence() + persistent_ttl(f, key)
}

/// Asserts a persistent entry is archived: the ledger has moved past the
/// sequence its TTL ran to, yet the entry still exists — archived, not
/// deleted — waiting for the host to restore it on first access.
fn assert_persistent_archived(f: &Fixture, key: &crate::DataKey, live_until: u32) {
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
/// `persistent_live_until`. Every instance key (`Config`, `PendingAdmin`,
/// `Totals`) shares this one deadline.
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
    let contract = f.desk.address.clone();
    assert!(
        f.env
            .as_contract(&contract, || !f.env.storage().instance().all().is_empty()),
        "the instance was deleted instead of archived"
    );
}

#[test]
fn a_sponsor_account_survives_sixty_days_of_activity() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    // Ten days at a time, the way a wallet or the indexer polls.
    for day in 1..=6 {
        advance_days(&f, 10);
        assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET);
        // Reads extend the entry once it falls below the 30-day threshold,
        // so it never gets close to lapsing (see "Storage lifetime" in
        // docs/developers/contracts.md).
        let ttl = sponsor_ttl(&f);
        assert!(
            (THIRTY_DAYS..=NINETY_DAYS).contains(&ttl),
            "the sponsor's account had {ttl} ledgers left on day {}",
            day * 10,
        );
    }
}

#[test]
fn writes_extend_the_contract_instance() {
    let f = setup();
    // Setup left it with a 30-day TTL; 25 days of silence leaves five.
    advance_days(&f, 25);
    assert!(instance_ttl(&f) < SEVEN_DAYS);

    f.desk.deposit(&f.sponsor, &BUDGET);

    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
}

#[test]
fn archived_sponsor_account_is_restored_intact_and_extended_on_read() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let sponsor_rules = rules(&f.env, ONE_FOR_ONE, CAP);
    f.desk.set_rules(&f.sponsor, &sponsor_rules);
    let key = crate::DataKey::Sponsor(f.sponsor.clone());
    assert_eq!(sponsor_ttl(&f), NINETY_DAYS);
    let account_live_until = persistent_live_until(&f, &key);
    let instance_deadline = instance_live_until(&f);

    // The sponsor goes quiet for 95 days: past the account's 90-day TTL and
    // the instance's 30, so both archive.
    advance_days(&f, 95);
    assert_persistent_archived(&f, &key, account_live_until);
    assert_instance_archived(&f, instance_deadline);

    // The first access is an ordinary read with no explicit restore: the
    // host restores the archived entries, the budget and rules come back
    // exactly as left, and the read path bumps the account back out to a
    // full 90 days.
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(account.sponsor, f.sponsor);
    assert_eq!(account.deposited, BUDGET);
    assert_eq!(account.committed, 0);
    assert_eq!(account.refunded, 0);
    assert_eq!(account.withdrawn, 0);
    assert_eq!(account.rules, sponsor_rules);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET);
    assert_eq!(sponsor_ttl(&f), NINETY_DAYS);

    // A sponsor that never used the desk still reads as an empty account
    // after the same silence, cleanly, and the read creates no entry.
    let stranger = Address::generate(&f.env);
    assert_eq!(f.desk.available_budget(&stranger), 0);
    assert!(!persistent_entry_exists(
        &f,
        &crate::DataKey::Sponsor(stranger)
    ));
}

#[test]
fn archived_match_and_original_of_are_restored_intact_and_extended_on_read() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let original = fund(&f);
    let matched = f.desk.match_voucher(&f.sponsor, &original);
    let record = f.desk.get_match(&original).unwrap();
    let match_key = crate::DataKey::Match(original);
    let original_of_key = crate::DataKey::OriginalOf(matched);
    assert_eq!(persistent_ttl(&f, &match_key), NINETY_DAYS);
    assert_eq!(persistent_ttl(&f, &original_of_key), NINETY_DAYS);
    let live_until = persistent_live_until(&f, &match_key);

    // Nobody looks the match up for 95 days, so both link entries (and the
    // sponsor account and instance) archive.
    advance_days(&f, 95);
    assert_persistent_archived(&f, &match_key, live_until);
    assert_persistent_archived(&f, &original_of_key, live_until);

    // Looking the match up from the matching voucher is the first access,
    // with no explicit restore: it walks `OriginalOf` then `Match`, both
    // come back intact, and each read bumps its entry back out to 90 days.
    // The link surviving archival is what stops the original being matched
    // a second time after a quiet quarter.
    assert_eq!(f.desk.get_match_of(&matched), Some(record.clone()));
    assert_eq!(persistent_ttl(&f, &original_of_key), NINETY_DAYS);
    assert_eq!(persistent_ttl(&f, &match_key), NINETY_DAYS);
    assert_eq!(f.desk.get_match(&original), Some(record));

    // A voucher that was never matched still reads as no match, cleanly,
    // from either direction, and creates no entry.
    assert_eq!(f.desk.get_match(&999u64), None);
    assert_eq!(f.desk.get_match_of(&999u64), None);
    assert!(!persistent_entry_exists(&f, &crate::DataKey::Match(999)));
    assert!(!persistent_entry_exists(
        &f,
        &crate::DataKey::OriginalOf(999)
    ));
}

#[test]
fn archived_instance_restores_config_pending_admin_and_totals_intact_and_write_bumps_ttl() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let nominee = Address::generate(&f.env);
    f.desk.propose_admin(&f.admin, &nominee);
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
    let instance_deadline = instance_live_until(&f);

    // Forty days of silence: past the instance's 30-day TTL, so `Config`,
    // `PendingAdmin` and `Totals` archive together — but inside the sponsor
    // account's 90 days, so only the instance is being exercised here.
    advance_days(&f, 40);
    assert_instance_archived(&f, instance_deadline);
    assert_eq!(sponsor_ttl(&f), NINETY_DAYS - 40 * DAY_IN_LEDGERS);

    // Ordinary views, with no explicit restore, bring every key back
    // exactly as it was left: the config still names the admin and the
    // contracts it works with, the handover is still pending, and the
    // totals still account for the deposit, so the solvency view agrees
    // with the money actually held.
    let config = f.desk.get_config();
    assert_eq!(config.admin, f.admin);
    assert_eq!(config.registry, f.registry_addr);
    assert_eq!(config.voucher, f.voucher_addr);
    assert_eq!(config.token, f.token_addr);
    assert!(!config.paused);
    assert_eq!(f.desk.get_pending_admin(), Some(nominee.clone()));
    assert_eq!(f.desk.budget_summary(), (BUDGET, BUDGET));

    // The pending handover is still usable, and accepting it is a write
    // that bumps the restored instance back out to a full 30 days.
    f.desk.accept_admin(&nominee);
    assert_eq!(f.desk.get_config().admin, nominee);
    assert_eq!(f.desk.get_pending_admin(), None);
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
}

// ----- the errors that are hard to reach -----

#[test]
fn not_initialized_errors() {
    let env = Env::default();
    env.mock_all_auths();
    let a = Address::generate(&env);
    let addr = env.register(SponsorDesk, ());
    let desk = SponsorDeskClient::new(&env, &addr);

    let err = desk.try_get_config().err().unwrap().unwrap();
    assert_eq!(err, SponsorError::NotInitialized);
    let err = desk.try_deposit(&a, &100).err().unwrap().unwrap();
    assert_eq!(err, SponsorError::NotInitialized);
    let err = desk.try_withdraw(&a, &100).err().unwrap().unwrap();
    assert_eq!(err, SponsorError::NotInitialized);
}

#[test]
fn a_desk_pointed_at_the_wrong_token_cannot_match() {
    let f = setup();
    // A second settlement token, which the voucher contract knows nothing
    // about: the money it moves is not the money the desk authorised.
    let issuer = Address::generate(&f.env);
    let other = f.env.register_stellar_asset_contract_v2(issuer);
    let desk_addr = f.env.register(SponsorDesk, ());
    let desk = SponsorDeskClient::new(&f.env, &desk_addr);
    desk.initialize(
        &f.admin,
        &f.registry_addr,
        &f.voucher_addr,
        &other.address(),
    );

    // The sponsor holds the other token, so the deposit succeeds and the
    // failure comes from the voucher contract, where it belongs.
    token::StellarAssetClient::new(&f.env, &other.address()).mint(&f.sponsor, &BUDGET);
    desk.deposit(&f.sponsor, &BUDGET);
    desk.set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let original = fund(&f);

    assert_eq!(
        desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::VoucherCallFailed))
    );
}

#[test]
fn a_budget_counter_that_would_overflow_is_refused() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = START_TIME);

    let admin = Address::generate(&env);
    let sponsor = Address::generate(&env);

    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_addr = sac.address();
    token::StellarAssetClient::new(&env, &token_addr).mint(&sponsor, &i128::MAX);

    let registry_addr = env.register(Registry, ());
    let registry = RegistryClient::new(&env, &registry_addr);
    registry.initialize(&admin);

    let voucher_addr = env.register(VoucherEscrow, ());
    let voucher = VoucherEscrowClient::new(&env, &voucher_addr);
    let receipt_addr = env.register(ReceiptBook, ());
    let receipts = ReceiptBookClient::new(&env, &receipt_addr);
    receipts.initialize(&admin, &voucher_addr);
    voucher.initialize(
        &admin,
        &registry_addr,
        &receipt_addr,
        &token_addr,
        &i128::MAX,
        &(72 * 60 * 60),
        &100,
        &50,
        &admin,
    );

    let desk_addr = env.register(SponsorDesk, ());
    let desk = SponsorDeskClient::new(&env, &desk_addr);
    desk.initialize(&admin, &registry_addr, &voucher_addr, &token_addr);

    // The whole supply goes in, comes back, and goes in once more: the
    // running total of deposits would no longer fit in an i128.
    desk.deposit(&sponsor, &i128::MAX);
    desk.withdraw(&sponsor, &(i128::MAX - 1));
    let err = desk.try_deposit(&sponsor, &1).err().unwrap().unwrap();
    assert_eq!(err, SponsorError::MathOverflow);
}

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
    let rows = doc_event_rows(DOCS, "sponsor");
    assert_eq!(
        rows.len(),
        source.len(),
        "docs/developers/contracts.md documents {} sponsor events but the source has {}",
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
                     to the sponsor event table with topics {:?} and data {:?}",
                    event.name, event.topics, event.data,
                )
            });
        assert_eq!(
            split_doc_fields(&row[1]),
            event.topics,
            "the topics documented for `{}` do not match the #[topic] fields in \
             contracts/sponsor/src/events.rs",
            event.name,
        );
        assert_eq!(
            split_doc_fields(&row[2]),
            event.data,
            "the data fields documented for `{}` do not match the non-topic fields in \
             contracts/sponsor/src/events.rs. The indexer decodes them by name \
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
// pointed at existing state) loses access to sponsor budgets already in the
// ledger.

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
    use crate::{Config, MatchRecord, OpenMatch, SponsorAccount, Totals};

    let env = Env::default();
    let sponsor = Address::from_str(
        &env,
        "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
    );
    let contract = Address::from_str(
        &env,
        "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4",
    );
    let rules = Rules {
        match_bps: ONE_FOR_ONE,
        cap_per_voucher: CAP,
        min_voucher_amount: 1_000,
        min_voucher_age_secs: 3_600,
        eligible_countries: vec![&env, String::from_str(&env, "NG")],
        eligible_providers: Vec::new(&env),
        eligible_service_codes: vec![&env, CONSULT],
        max_match_share_bps: 0,

        starts_at: 0,
        ends_at: 0,
        cap_per_provider: 0,
        cap_per_country: 0,
    };

    check_stored_type(
        &env,
        "config",
        Config {
            admin: sponsor.clone(),
            registry: contract.clone(),
            voucher: contract.clone(),
            token: contract.clone(),
            paused: false,
        },
    );
    check_stored_type(&env, "rules", rules.clone());
    check_stored_type(
        &env,
        "open_match",
        OpenMatch {
            matched_voucher_id: 42,
            amount: CONSULT_PRICE,
        },
    );
    check_stored_type(
        &env,
        "sponsor_account",
        SponsorAccount {
            sponsor: sponsor.clone(),
            deposited: 10 * CONSULT_PRICE,
            committed: 2 * CONSULT_PRICE,
            refunded: CONSULT_PRICE,
            withdrawn: CONSULT_PRICE,
            rules,
            open_matches: vec![
                &env,
                OpenMatch {
                    matched_voucher_id: 42,
                    amount: CONSULT_PRICE,
                },
            ],
            committed_per_provider: Vec::new(&env),
            committed_per_country: Vec::new(&env),
        },
    );
    check_stored_type(
        &env,
        "totals",
        Totals {
            deposited: 10 * CONSULT_PRICE,
            committed: 2 * CONSULT_PRICE,
            refunded: CONSULT_PRICE,
            withdrawn: CONSULT_PRICE,
        },
    );
    check_stored_type(
        &env,
        "match_record",
        MatchRecord {
            original_voucher_id: 41,
            matched_voucher_id: 42,
            sponsor: sponsor.clone(),
            amount: CONSULT_PRICE,
            provider: contract,
            service_code: CONSULT,
            matched_at: START_TIME,
        },
    );
}

// ----- withdrawal notice -----

#[test]
fn withdrawal_notice_delays_and_guards_unmatched_funds() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk.set_withdraw_notice(&f.admin, &DAY);
    assert_eq!(f.desk.get_withdraw_notice(), DAY);

    // No request yet.
    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &1_000),
        Err(Ok(SponsorError::NoWithdrawRequest))
    );

    f.desk.request_withdraw(&f.sponsor, &1_000);
    let request = f.desk.get_withdraw_request(&f.sponsor).unwrap();
    assert_eq!(request.amount, 1_000);
    assert_eq!(request.unlock_at, START_TIME + DAY);

    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &2_000),
        Err(Ok(SponsorError::WithdrawAmountMismatch))
    );
    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &1_000),
        Err(Ok(SponsorError::WithdrawNoticeNotElapsed))
    );

    advance(&f.env, DAY);
    f.desk.withdraw(&f.sponsor, &1_000);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - 1_000);
    assert_eq!(f.desk.get_withdraw_request(&f.sponsor), None);
}

#[test]
fn a_match_during_notice_prevents_the_withdrawal() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    f.desk.set_withdraw_notice(&f.admin, &DAY);

    f.desk.request_withdraw(&f.sponsor, &BUDGET);
    let original = fund(&f);
    f.desk.match_voucher(&f.sponsor, &original);

    advance(&f.env, DAY);
    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &BUDGET),
        Err(Ok(SponsorError::WithdrawExceedsBudget))
    );
}

#[test]
fn extra_rule_and_withdrawal_errors_are_typed() {
    let f = setup();

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.cap_per_provider = -1;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.starts_at = 10;
    bad.ends_at = 5;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    for _ in 0..21 {
        bad.eligible_providers.push_back(Address::generate(&f.env));
    }
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    f.desk.deposit(&f.sponsor, &BUDGET);
    assert_eq!(
        f.desk.try_request_withdraw(&f.sponsor, &0),
        Err(Ok(SponsorError::InvalidAmount))
    );
    assert_eq!(
        f.desk.try_request_withdraw(&f.sponsor, &(BUDGET + 1)),
        Err(Ok(SponsorError::WithdrawExceedsBudget))
    );

    assert_eq!(
        f.desk.try_cancel_withdraw_request(&f.sponsor),
        Err(Ok(SponsorError::NoWithdrawRequest))
    );
    f.desk.request_withdraw(&f.sponsor, &1_000);
    f.desk.cancel_withdraw_request(&f.sponsor);
    assert_eq!(f.desk.get_withdraw_request(&f.sponsor), None);
}

#[test]
fn provider_and_cap_rules_are_enforced() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let other = Address::generate(&f.env);

    let mut r = rules(&f.env, ONE_FOR_ONE, CAP);
    r.eligible_providers = vec![&f.env, other];
    f.desk.set_rules(&f.sponsor, &r);
    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::ProviderNotEligible))
    );

    let mut r = rules(&f.env, ONE_FOR_ONE, CAP);
    r.cap_per_provider = 1;
    f.desk.set_rules(&f.sponsor, &r);
    let original2 = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original2),
        Err(Ok(SponsorError::CapExceeded))
    );
}

// ----- per-clinic rules -----

#[test]
fn per_clinic_and_campaign_rules_are_validated() {
    let f = setup();
    let refused = |bad: &Rules| {
        assert_eq!(
            f.desk.try_set_rules(&f.sponsor, bad),
            Err(Ok(SponsorError::InvalidRules))
        );
    };

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.cap_per_provider = -1;
    refused(&bad);

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    for _ in 0..21 {
        bad.eligible_providers.push_back(Address::generate(&f.env));
    }
    refused(&bad);

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.starts_at = 2;
    bad.ends_at = 1;
    refused(&bad);
}

#[test]
fn a_clinic_outside_the_sponsors_list_does_not_qualify() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.eligible_providers = vec![&f.env, Address::generate(&f.env)];
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::ProviderNotEligible))
    );
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET);
}

#[test]
fn per_provider_cap_refuses_the_match_that_would_cross_it() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut capped = rules(&f.env, ONE_FOR_ONE, CAP);
    // One consult fits under the cap; a second for the same clinic does not.
    capped.cap_per_provider = CONSULT_PRICE + CONSULT_PRICE / 2;
    f.desk.set_rules(&f.sponsor, &capped);

    let first = fund(&f);
    f.desk.match_voucher(&f.sponsor, &first);
    let second = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &second),
        Err(Ok(SponsorError::CapExceeded))
    );
    assert_eq!(
        f.desk.available_budget(&f.sponsor),
        BUDGET - CONSULT_PRICE,
        "the refused match spent nothing"
    );
}

#[test]
fn rules_with_negative_provider_cap_or_inverted_campaign_are_rejected() {
    let f = setup();

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.cap_per_provider = -1;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );

    let mut bad = rules(&f.env, ONE_FOR_ONE, CAP);
    bad.starts_at = START_TIME + DAY;
    bad.ends_at = START_TIME;
    assert_eq!(
        f.desk.try_set_rules(&f.sponsor, &bad),
        Err(Ok(SponsorError::InvalidRules))
    );
}

#[test]
fn reconcile_keeps_a_match_the_voucher_contract_no_longer_knows() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    // An open match pointing at a voucher id that does not exist: reconcile
    // must keep it open rather than guessing the money came back.
    let mut account = f.desk.get_sponsor(&f.sponsor);
    account.open_matches.push_back(crate::OpenMatch {
        matched_voucher_id: 999_999,
        amount: CONSULT_PRICE,
    });
    f.env.as_contract(&f.desk_addr, || {
        f.env
            .storage()
            .persistent()
            .set(&crate::DataKey::Sponsor(f.sponsor.clone()), &account);
    });

    f.desk.reconcile_sponsor(&f.sponsor);
    let after = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(after.open_matches.len(), 1);
    assert_eq!(after.refunded, 0);
}

#[test]
fn two_matches_for_one_clinic_and_a_partial_refund_reconcile() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut capped = rules(&f.env, ONE_FOR_ONE, CAP);
    capped.cap_per_provider = 2 * CONSULT_PRICE;
    f.desk.set_rules(&f.sponsor, &capped);

    let first = fund(&f);
    let matched_first = f.desk.match_voucher(&f.sponsor, &first);
    let second = fund(&f);
    f.desk.match_voucher(&f.sponsor, &second);
    assert_eq!(
        f.desk.available_budget(&f.sponsor),
        BUDGET - 2 * CONSULT_PRICE
    );

    // The first matching voucher expires unclaimed and is refunded; the
    // second is still open, so only half the committed value comes back.
    advance(&f.env, 31 * DAY);
    f.voucher.refund(&matched_first);
    f.desk.reconcile_sponsor(&f.sponsor);

    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(account.refunded, CONSULT_PRICE);
    assert_eq!(account.open_matches.len(), 1);
    assert_eq!(
        account.committed_per_provider.get(0),
        Some((f.provider.clone(), CONSULT_PRICE)),
        "one match for this clinic is still committed"
    );
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - CONSULT_PRICE);
}

#[test]
fn per_provider_committed_tracking_keeps_other_clinics() {
    let f = setup();
    let other = Address::generate(&f.env);
    let mut account = f.desk.get_sponsor(&f.sponsor);

    crate::storage::add_committed_for_provider(
        &mut account,
        &f.env,
        f.provider.clone(),
        CONSULT_PRICE,
    )
    .unwrap();
    crate::storage::add_committed_for_provider(&mut account, &f.env, other.clone(), 500).unwrap();
    // Adding to an existing clinic rebuilds the list around the other entry.
    crate::storage::add_committed_for_provider(
        &mut account,
        &f.env,
        f.provider.clone(),
        CONSULT_PRICE,
    )
    .unwrap();
    assert_eq!(
        crate::storage::committed_for_provider(&account, &f.provider),
        2 * CONSULT_PRICE
    );
    assert_eq!(
        crate::storage::committed_for_provider(&account, &other),
        500
    );

    // Reducing one clinic to zero removes only its entry.
    crate::storage::reduce_committed_for_provider(
        &mut account,
        &f.env,
        &f.provider,
        2 * CONSULT_PRICE,
    )
    .unwrap();
    assert_eq!(
        crate::storage::committed_for_provider(&account, &f.provider),
        0
    );
    assert_eq!(
        crate::storage::committed_for_provider(&account, &other),
        500
    );
    assert_eq!(account.committed_per_provider.len(), 1);
}

#[test]
fn a_match_over_the_per_clinic_cap_is_refused() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.cap_per_provider = 1;
    f.desk.set_rules(&f.sponsor, &rules);

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::CapExceeded))
    );
}

// ----- dashboard and category restrictions -----

#[test]
fn dashboard_tracks_matched_total_and_unique_beneficiaries() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let r = rules(&f.env, ONE_FOR_ONE, CAP);
    f.desk.set_rules(&f.sponsor, &r);

    let first = fund(&f);
    f.desk.match_voucher(&f.sponsor, &first);
    let second = f.voucher.create_voucher(
        &f.funder,
        &BytesN::from_array(&f.env, &[7u8; 32]),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 30 * DAY),
    );
    f.desk.match_voucher(&f.sponsor, &second);

    let dashboard = f.desk.get_sponsor_dashboard(&f.sponsor);
    assert_eq!(dashboard.total_matched, 2 * CONSULT_PRICE);
    assert_eq!(dashboard.remaining_budget, BUDGET - 2 * CONSULT_PRICE);
    assert_eq!(dashboard.beneficiaries_reached, 2);
    assert_eq!(dashboard.active_rules, r);
    assert!(dashboard.eligible_categories.is_empty());
    assert_eq!(f.desk.sponsor_dashboard(&f.sponsor), dashboard);
}

#[test]
fn sponsor_restricts_matches_to_active_categories() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let categories = vec![&f.env, CONSULT];
    f.desk.set_eligible_categories(&f.sponsor, &categories);
    assert_eq!(f.desk.get_eligible_categories(&f.sponsor), categories);

    // The category does not exist yet, so matching is refused.
    let first = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &first),
        Err(Ok(SponsorError::ServiceNotEligible))
    );

    f.registry.add_category(
        &f.admin,
        &CONSULT,
        &String::from_str(&f.env, "Consultation"),
    );
    let matched = f.desk.match_voucher(&f.sponsor, &first);
    assert!(matched > first);

    // A deprecated category no longer qualifies.
    f.registry.deprecate_category(&f.admin, &CONSULT);
    let second = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &second),
        Err(Ok(SponsorError::ServiceNotEligible))
    );
}

// ----- recovered from PR #528 (2f06b71d), dropped by the 12-27 merge wave -----

#[test]
fn the_per_clinic_cap_counts_every_match() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &12_000_000);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.cap_per_provider = 10_000_000;
    f.desk.set_rules(&f.sponsor, &rules);

    for _ in 0..3 {
        let original = fund(&f);
        f.desk.match_voucher(&f.sponsor, &original);
    }
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(
        account.committed_per_provider.get(0),
        Some((f.provider.clone(), 3 * CONSULT_PRICE))
    );

    let fourth = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &fourth),
        Err(Ok(SponsorError::CapExceeded))
    );
}

#[test]
fn a_refunded_match_frees_the_per_clinic_cap() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.cap_per_provider = CONSULT_PRICE + CONSULT_PRICE / 2;
    f.desk.set_rules(&f.sponsor, &rules);

    let first = fund(&f);
    let second = f.voucher.create_voucher(
        &f.funder,
        &patient(&f.env),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 90 * DAY),
    );
    let matched = f.desk.match_voucher(&f.sponsor, &first);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &second),
        Err(Ok(SponsorError::CapExceeded))
    );

    advance(&f.env, 31 * DAY);
    f.voucher.refund(&matched);

    let second_match = f.desk.match_voucher(&f.sponsor, &second);
    assert!(f.voucher.voucher_summary(&second_match).is_some());
    let account = f.desk.get_sponsor(&f.sponsor);
    assert_eq!(
        account.committed_per_provider.get(0),
        Some((f.provider.clone(), CONSULT_PRICE))
    );
    assert_eq!(account.committed, 2 * CONSULT_PRICE);
    assert_eq!(account.refunded, CONSULT_PRICE);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - CONSULT_PRICE);
}

/// A second active clinic in another country, with the same consult service.
fn clinic_in(f: &Fixture, country: &str) -> Address {
    let owner = Address::generate(&f.env);
    f.registry.register_provider(
        &owner,
        &String::from_str(&f.env, "Clinic"),
        &String::from_str(&f.env, country),
        &ProviderCategory::Clinic,
    );
    f.registry
        .set_provider_status(&f.admin, &owner, &ProviderStatus::Active, &REASON_VERIFIED);
    f.registry.upsert_service(
        &owner,
        &CONSULT,
        &String::from_str(&f.env, "Outpatient consult"),
        &CONSULT_PRICE,
        &None::<String>,
    );
    owner
}

/// Funds a voucher at a chosen clinic for a chosen beneficiary.
fn fund_at(f: &Fixture, provider: &Address, beneficiary: BytesN<32>) -> u64 {
    f.voucher.create_voucher(
        &f.funder,
        &beneficiary,
        provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(f.env.ledger().timestamp() + 30 * DAY),
    )
}

fn ready_sponsor(f: &Fixture) {
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
}

#[test]
fn geo_rules_are_stored_and_read_back() {
    let f = setup();
    let rules = geo(&f.env, &[("NG", "LA"), ("KE", "")]);
    f.desk.set_geo_rules(&f.sponsor, &rules);
    assert_eq!(f.desk.get_geo_rules(&f.sponsor), Some(rules));
}

#[test]
fn a_sponsor_without_geo_rules_reads_none() {
    let f = setup();
    assert_eq!(f.desk.get_geo_rules(&f.sponsor), None);
}

#[test]
fn geo_rules_outside_iso_codes_are_refused() {
    let f = setup();
    for (country, region) in [
        ("NGA", "LA"),
        ("ng", "LA"),
        ("NG", "la"),
        ("NG", "TOOLONG1"),
        ("NG", "-LA"),
        ("NG", "L A"),
    ] {
        assert_eq!(
            f.desk
                .try_set_geo_rules(&f.sponsor, &geo(&f.env, &[(country, region)])),
            Err(Ok(SponsorError::InvalidGeoRules)),
            "({country}, {region}) is not a valid target"
        );
    }
}

#[test]
fn too_many_geo_targets_are_refused() {
    let f = setup();
    let mut list = Vec::new(&f.env);
    for _ in 0..(MAX_GEO_TARGETS + 1) {
        list.push_back(RegionTarget {
            country: String::from_str(&f.env, "NG"),
            region: String::from_str(&f.env, "LA"),
        });
    }
    assert_eq!(
        f.desk.try_set_geo_rules(
            &f.sponsor,
            &GeoRules {
                eligible_regions: list
            }
        ),
        Err(Ok(SponsorError::InvalidGeoRules))
    );
}

#[test]
fn a_region_target_matches_a_clinic_in_that_region() {
    let f = setup();
    ready_sponsor(&f);
    f.registry
        .set_provider_region(&f.provider, &String::from_str(&f.env, "LA"));
    f.desk
        .set_geo_rules(&f.sponsor, &geo(&f.env, &[("NG", "LA")]));

    let original = fund(&f);
    assert!(f.desk.try_match_voucher(&f.sponsor, &original).is_ok());
}

#[test]
fn a_region_target_refuses_a_clinic_in_another_region() {
    let f = setup();
    ready_sponsor(&f);
    f.registry
        .set_provider_region(&f.provider, &String::from_str(&f.env, "AB"));
    f.desk
        .set_geo_rules(&f.sponsor, &geo(&f.env, &[("NG", "LA")]));

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::RegionNotEligible))
    );
}

#[test]
fn a_region_target_refuses_a_clinic_with_no_declared_region() {
    let f = setup();
    ready_sponsor(&f);
    // The fixture's clinic never declared a region: it is not guessed into
    // Lagos, it is simply ineligible.
    f.desk
        .set_geo_rules(&f.sponsor, &geo(&f.env, &[("NG", "LA")]));

    let original = fund(&f);
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::RegionNotEligible))
    );
}

#[test]
fn a_whole_country_target_accepts_any_region() {
    let f = setup();
    ready_sponsor(&f);
    f.registry
        .set_provider_region(&f.provider, &String::from_str(&f.env, "AB"));
    // Nigeria only, no subdivision: the whole country qualifies, with or
    // without a declared region.
    f.desk
        .set_geo_rules(&f.sponsor, &geo(&f.env, &[("NG", "")]));

    let original = fund(&f);
    assert!(f.desk.try_match_voucher(&f.sponsor, &original).is_ok());
}

#[test]
fn a_geo_target_refuses_a_clinic_in_another_country() {
    let f = setup();
    ready_sponsor(&f);
    let nairobi = clinic_in(&f, "KE");
    f.registry
        .set_provider_region(&nairobi, &String::from_str(&f.env, "LA"));
    // Same region spelling, different country: the pair is what has to match.
    f.desk
        .set_geo_rules(&f.sponsor, &geo(&f.env, &[("NG", "LA")]));

    let original = fund_at(&f, &nairobi, patient(&f.env));
    assert_eq!(
        f.desk.try_match_voucher(&f.sponsor, &original),
        Err(Ok(SponsorError::RegionNotEligible))
    );
}

#[test]
fn a_sponsor_without_geo_rules_still_matches_by_country() {
    let f = setup();
    ready_sponsor(&f);
    let mut rules = rules(&f.env, ONE_FOR_ONE, CAP);
    rules.eligible_countries = vec![&f.env, String::from_str(&f.env, "NG")];
    f.desk.set_rules(&f.sponsor, &rules);

    // Backward compatibility: no geo rules means the country rule alone
    // decides, exactly as before regions existed.
    let original = fund(&f);
    assert!(f.desk.try_match_voucher(&f.sponsor, &original).is_ok());
}

fn set_daily_epochs(f: &Fixture) {
    f.desk.set_epoch_config(&f.admin, &DAY, &START_TIME);
}

#[test]
fn an_admin_sets_the_epoch_length_and_start() {
    let f = setup();
    let config = f.desk.get_epoch_config();
    assert_eq!(config.epoch_secs, DEFAULT_EPOCH_SECS);
    assert_eq!(config.epoch_start, 0);

    f.desk.set_epoch_config(&f.admin, &DAY, &START_TIME);
    let config = f.desk.get_epoch_config();
    assert_eq!(config.epoch_secs, DAY);
    assert_eq!(config.epoch_start, START_TIME);
    assert_eq!(f.desk.current_epoch(), 0);
}

#[test]
fn an_epoch_outside_the_bounds_is_refused() {
    let f = setup();
    assert_eq!(
        f.desk
            .try_set_epoch_config(&f.admin, &(MIN_EPOCH_SECS - 1), &0),
        Err(Ok(SponsorError::InvalidEpochConfig))
    );
    assert_eq!(
        f.desk
            .try_set_epoch_config(&f.admin, &(MAX_EPOCH_SECS + 1), &0),
        Err(Ok(SponsorError::InvalidEpochConfig))
    );
}

#[test]
fn a_commitment_reserves_its_whole_schedule() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 3 * DAY));

    let commitment = f.desk.get_commitment(&id).unwrap();
    assert_eq!(commitment.epochs, 3);
    assert_eq!(commitment.reserved, 3_000);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 3_000);
    // Reserved money is not matchable and not withdrawable.
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - 3_000);
    assert_eq!(
        f.desk.try_withdraw(&f.sponsor, &(BUDGET - 2_999)),
        Err(Ok(SponsorError::WithdrawExceedsBudget))
    );
    // The ledger records the reservation.
    let ledger = f.desk.commitment_ledger(&f.sponsor, &0, &10);
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger.get(0).unwrap().kind, COMMITMENT_ENTRY_CREATED);
    assert_eq!(ledger.get(0).unwrap().amount, 3_000);
}

#[test]
fn processing_releases_one_epoch_and_is_idempotent() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 3 * DAY));

    assert_eq!(f.desk.process_commitment(&id), 1);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - 2_000);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 2_000);

    // A second call in the same epoch releases nothing and moves nothing.
    assert_eq!(f.desk.process_commitment(&id), 0);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - 2_000);

    advance(&f.env, DAY);
    assert_eq!(f.desk.process_commitment(&id), 1);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 1_000);
}

#[test]
fn a_missed_epoch_is_caught_up_later() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 4 * DAY));

    // Three days pass without anyone calling. Epoch 0 began at `START_TIME`,
    // epochs 1 and 2 began after one and two days, and epoch 3 begins only at
    // exactly three days, so three epochs are due one second before that.
    advance(&f.env, 3 * DAY - 1);
    assert_eq!(f.desk.process_commitment(&id), 3);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 1_000);
    let ledger = f.desk.commitment_ledger(&f.sponsor, &0, &10);
    // One reservation plus three epoch releases.
    assert_eq!(ledger.len(), 4);
    assert_eq!(ledger.get(3).unwrap().kind, COMMITMENT_ENTRY_EPOCH);
    assert_eq!(ledger.get(3).unwrap().epoch, 2);
}

#[test]
fn processing_after_the_last_epoch_marks_the_commitment_complete() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + DAY));

    assert_eq!(f.desk.process_commitment(&id), 1);
    let commitment = f.desk.get_commitment(&id).unwrap();
    assert!(commitment.completed);
    assert_eq!(commitment.reserved, 0);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 0);

    // A finished commitment releases nothing and cannot be cancelled.
    assert_eq!(f.desk.process_commitment(&id), 0);
    assert_eq!(
        f.desk.try_cancel_commitment(&f.sponsor, &id),
        Err(Ok(SponsorError::CommitmentNotActive))
    );
    let ledger = f.desk.commitment_ledger(&f.sponsor, &0, &10);
    assert_eq!(ledger.get(2).unwrap().kind, COMMITMENT_ENTRY_COMPLETED);
}

#[test]
fn cancelling_returns_the_unreleased_reserve() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 4 * DAY));

    // One epoch released, three still reserved.
    assert_eq!(f.desk.process_commitment(&id), 1);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET - 3_000);
    f.desk.cancel_commitment(&f.sponsor, &id);

    let commitment = f.desk.get_commitment(&id).unwrap();
    assert!(commitment.cancelled);
    assert_eq!(commitment.reserved, 0);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 0);
    // Cancelling returns the 3,000 still reserved. The 1,000 released for the
    // first epoch had already become available; it is not refunded a second
    // time, so the full budget is available again.
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET);

    // A cancelled commitment never pays out again.
    advance(&f.env, 2 * DAY);
    assert_eq!(f.desk.process_commitment(&id), 0);
    assert_eq!(
        f.desk.try_cancel_commitment(&f.sponsor, &id),
        Err(Ok(SponsorError::CommitmentNotActive))
    );
}

#[test]
fn a_commitment_cannot_reserve_more_than_the_available_budget() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    // Five epochs of 100,000,000 each is more than the 10,000,000 deposited.
    assert_eq!(
        f.desk.try_create_commitment(
            &f.sponsor,
            &100_000_000,
            &START_TIME,
            &(START_TIME + 5 * DAY)
        ),
        Err(Ok(SponsorError::BudgetExhausted))
    );
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 0);
}

#[test]
fn a_commitment_needs_rules_and_a_positive_amount() {
    let f = setup();
    f.desk.deposit(&f.sponsor, &BUDGET);
    set_daily_epochs(&f);

    assert_eq!(
        f.desk
            .try_create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + DAY)),
        Err(Ok(SponsorError::RulesNotSet))
    );

    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    assert_eq!(
        f.desk
            .try_create_commitment(&f.sponsor, &0, &START_TIME, &(START_TIME + DAY)),
        Err(Ok(SponsorError::InvalidAmount))
    );
}

#[test]
fn a_commitment_schedule_in_the_past_or_too_long_is_refused() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));

    // Starts before now.
    assert_eq!(
        f.desk
            .try_create_commitment(&f.sponsor, &1_000, &(START_TIME - 1), &(START_TIME + DAY)),
        Err(Ok(SponsorError::InvalidSchedule))
    );
    // Ends at or before it starts.
    assert_eq!(
        f.desk
            .try_create_commitment(&f.sponsor, &1_000, &START_TIME, &START_TIME),
        Err(Ok(SponsorError::InvalidSchedule))
    );
    // More epochs than one commitment may cover.
    let too_long = START_TIME + (MAX_COMMITMENT_EPOCHS as u64 + 1) * DAY;
    assert_eq!(
        f.desk
            .try_create_commitment(&f.sponsor, &1, &START_TIME, &too_long),
        Err(Ok(SponsorError::InvalidSchedule))
    );
}

#[test]
fn a_missing_commitment_cannot_be_processed_or_cancelled() {
    let f = setup();
    assert_eq!(
        f.desk.try_process_commitment(&42),
        Err(Ok(SponsorError::CommitmentNotFound))
    );
    assert_eq!(
        f.desk.try_cancel_commitment(&f.sponsor, &42),
        Err(Ok(SponsorError::CommitmentNotFound))
    );
}

#[test]
fn only_the_owner_may_cancel_a_commitment() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 2 * DAY));

    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.desk.try_cancel_commitment(&stranger, &id),
        Err(Ok(SponsorError::NotAuthorized))
    );
}

#[test]
fn releasing_a_commitment_moves_no_money_out_of_the_desk() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let before = f.token.balance(&f.desk_addr);
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 2 * DAY));
    assert_eq!(f.desk.process_commitment(&id), 1);
    advance(&f.env, DAY);
    assert_eq!(f.desk.process_commitment(&id), 1);
    // A release turns reserved money into spendable budget; it does not move
    // tokens. The desk still holds everything deposited.
    assert_eq!(f.token.balance(&f.desk_addr), before);
    assert_eq!(f.desk.available_budget(&f.sponsor), BUDGET);
}

#[test]
fn a_commitment_released_budget_can_be_withdrawn_but_reserved_money_cannot() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let id = f
        .desk
        .create_commitment(&f.sponsor, &1_000, &START_TIME, &(START_TIME + 2 * DAY));

    // Only the 8,000 not reserved is available to withdraw.
    f.desk.withdraw(&f.sponsor, &(BUDGET - 2_000));
    assert_eq!(f.desk.available_budget(&f.sponsor), 0);

    assert_eq!(f.desk.process_commitment(&id), 1);
    assert_eq!(f.desk.available_budget(&f.sponsor), 1_000);
    f.desk.withdraw(&f.sponsor, &1_000);
    assert_eq!(f.desk.reserved_budget(&f.sponsor), 1_000);
}

#[test]
fn processing_is_capped_at_one_page_of_epochs_per_call() {
    let f = setup();
    ready_sponsor(&f);
    set_daily_epochs(&f);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CAP));
    let epochs = 2 * MAX_EPOCHS_PER_PROCESS + 2;
    let id = f.desk.create_commitment(
        &f.sponsor,
        &1,
        &START_TIME,
        &(START_TIME + epochs as u64 * DAY),
    );

    advance(&f.env, epochs as u64 * DAY);
    // One call releases at most MAX_EPOCHS_PER_PROCESS; two more pages finish it.
    assert_eq!(f.desk.process_commitment(&id), 12);
    assert_eq!(f.desk.process_commitment(&id), 12);
    assert_eq!(f.desk.process_commitment(&id), 2);
    assert!(f.desk.get_commitment(&id).unwrap().completed);
}

fn beneficiary(env: &Env, tag: u8) -> BytesN<32> {
    BytesN::from_array(env, &[tag; 32])
}

#[test]
fn the_leaderboard_ranks_by_matched_amount() {
    let f = setup();
    set_daily_epochs(&f);
    let second = Address::generate(&f.env);
    token::StellarAssetClient::new(&f.env, &f.token_addr).mint(&second, &1_000_000_000);

    // The first sponsor adds 20% on top of the price and the second matches
    // one-for-one. Both amounts are valid vouchers (at least the service
    // price, at most 20% above it), yet the first sponsor's matched total is
    // genuinely larger.
    for (sponsor, bps) in [(&f.sponsor, 12_000u32), (&second, ONE_FOR_ONE)] {
        f.desk.deposit(sponsor, &BUDGET);
        f.desk.set_rules(sponsor, &rules(&f.env, bps, CAP));
    }

    let first = fund_at(&f, &f.provider, beneficiary(&f.env, 1));
    f.desk.match_voucher(&f.sponsor, &first);
    let second_voucher = fund_at(&f, &f.provider, beneficiary(&f.env, 2));
    f.desk.match_voucher(&second, &second_voucher);

    let board = f.desk.leaderboard(&0, &0, &10);
    assert_eq!(board.len(), 2);
    assert_eq!(board.get(0).unwrap().sponsor, f.sponsor);
    assert_eq!(board.get(0).unwrap().rank, 1);
    assert_eq!(board.get(1).unwrap().sponsor, second);
    assert_eq!(board.get(1).unwrap().rank, 2);
}

#[test]
fn more_beneficiaries_break_a_tie_on_amount() {
    let f = setup();
    set_daily_epochs(&f);
    let other = Address::generate(&f.env);
    token::StellarAssetClient::new(&f.env, &f.token_addr).mint(&other, &1_000_000_000);
    for sponsor in [&f.sponsor, &other] {
        f.desk.deposit(sponsor, &BUDGET);
        f.desk
            .set_rules(sponsor, &rules(&f.env, ONE_FOR_ONE, CONSULT_PRICE));
    }

    // The sponsor matches two patients for the same total as `other` matches
    // one. Matching one each first keeps the totals equal, then the sponsor
    // adds a second patient.
    let a = fund_at(&f, &f.provider, beneficiary(&f.env, 1));
    f.desk.match_voucher(&f.sponsor, &a);
    let b = fund_at(&f, &f.provider, beneficiary(&f.env, 2));
    f.desk.match_voucher(&other, &b);
    // Same matched amount; the sponsor now has two beneficiaries.
    let c = fund_at(&f, &f.provider, beneficiary(&f.env, 3));
    f.desk.match_voucher(&f.sponsor, &c);

    let board = f.desk.leaderboard(&0, &0, &10);
    assert_eq!(board.get(0).unwrap().sponsor, f.sponsor);
    assert_eq!(board.get(0).unwrap().beneficiaries, 2);
    assert_eq!(board.get(1).unwrap().sponsor, other);
    assert_eq!(board.get(1).unwrap().beneficiaries, 1);
}

#[test]
fn a_repeated_beneficiary_is_counted_once() {
    let f = setup();
    set_daily_epochs(&f);
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CONSULT_PRICE));

    for _ in 0..3 {
        let voucher = fund_at(&f, &f.provider, beneficiary(&f.env, 7));
        f.desk.match_voucher(&f.sponsor, &voucher);
    }

    let stats = f.desk.epoch_stats(&0, &f.sponsor);
    assert_eq!(stats.beneficiaries, 1);
    assert_eq!(stats.matched, 3 * CONSULT_PRICE);
}

#[test]
fn the_leaderboard_pages_without_reordering() {
    let f = setup();
    set_daily_epochs(&f);
    let mut sponsor_addresses = std::vec::Vec::new();
    for _ in 0..3 {
        let sponsor = Address::generate(&f.env);
        token::StellarAssetClient::new(&f.env, &f.token_addr).mint(&sponsor, &1_000_000_000);
        f.desk.deposit(&sponsor, &BUDGET);
        f.desk
            .set_rules(&sponsor, &rules(&f.env, ONE_FOR_ONE, CONSULT_PRICE));
        sponsor_addresses.push(sponsor);
    }
    for (i, _) in sponsor_addresses.iter().enumerate() {
        let voucher = fund_at(&f, &f.provider, beneficiary(&f.env, (i + 20) as u8));
        f.desk.match_voucher(&sponsor_addresses[i], &voucher);
    }

    let all = f.desk.leaderboard(&0, &0, &10);
    assert_eq!(all.len(), 3);
    let page1 = f.desk.leaderboard(&0, &0, &2);
    let page2 = f.desk.leaderboard(&0, &2, &2);
    assert_eq!(page1.len(), 2);
    assert_eq!(page2.len(), 1);
    assert_eq!(page1.get(0).unwrap().sponsor, all.get(0).unwrap().sponsor);
    assert_eq!(page1.get(1).unwrap().sponsor, all.get(1).unwrap().sponsor);
    assert_eq!(page2.get(0).unwrap().rank, 3);
    assert_eq!(page2.get(0).unwrap().sponsor, all.get(2).unwrap().sponsor);
    // Past the end, and a zero limit, return nothing.
    assert_eq!(f.desk.leaderboard(&0, &10, &2).len(), 0);
    assert_eq!(f.desk.leaderboard(&0, &0, &0).len(), 0);
}

#[test]
fn a_new_epoch_starts_an_empty_leaderboard() {
    let f = setup();
    set_daily_epochs(&f);
    f.desk.deposit(&f.sponsor, &BUDGET);
    f.desk
        .set_rules(&f.sponsor, &rules(&f.env, ONE_FOR_ONE, CONSULT_PRICE));
    let voucher = fund_at(&f, &f.provider, beneficiary(&f.env, 1));
    f.desk.match_voucher(&f.sponsor, &voucher);
    assert_eq!(f.desk.leaderboard(&0, &0, &10).len(), 1);

    advance(&f.env, DAY);
    assert_eq!(f.desk.current_epoch(), 1);
    assert_eq!(f.desk.leaderboard(&1, &0, &10).len(), 0);
    // The old epoch's ranking stays readable.
    assert_eq!(f.desk.leaderboard(&0, &0, &10).len(), 1);
}
