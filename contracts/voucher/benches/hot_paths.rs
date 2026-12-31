//! Criterion benchmarks for the voucher contract's hot paths: `fund`,
//! `claim`, `attest` and `settle`.
//!
//! Cost is otherwise only measured ad hoc — a one-off `cost_estimate()` read
//! in a test, never tracked over time. This suite runs the same four calls
//! `scripts/build-wasm.sh`'s deployment actually makes, on the host build of
//! the contract (not the wasm one: criterion needs wall-clock timing, which
//! only the native build gives it), and records wall-clock time so a
//! regression shows up as a trend across commits rather than a single
//! anecdote.
//!
//! Run locally with:
//!
//! ```text
//! cargo bench -p sci-voucher
//! ```
//!
//! `.github/workflows/benchmark.yml` runs this nightly and on a schedule,
//! storing each run's `target/criterion` output and diffing it against the
//! previous run with `github-action-benchmark`, so a regression is visible
//! as a trend rather than discovered the day it becomes a problem.

use criterion::{criterion_group, criterion_main, Criterion};
use soroban_sdk::{
    testutils::{Address as _, Ledger as _, StellarAssetContract},
    token, Address, BytesN, Env, String,
};

use sci_receipt::{ReceiptBook, ReceiptBookClient};
use sci_registry::{ProviderCategory, ProviderStatus, Registry, RegistryClient};
use sci_voucher::{VoucherEscrow, VoucherEscrowClient};

const FEE_BPS: u32 = 100;
const ATTESTER_SHARE_BPS: u32 = 50;
const START_TIME: u64 = 1_700_000_000;
const CONSULT: u32 = 101;
const CONSULT_PRICE: i128 = 30_000_000;
const MAX_VOUCHER_AMOUNT: i128 = 1_000_000_000;
const DISPUTE_WINDOW: u64 = 72 * 60 * 60;
const REASON_VERIFIED: u32 = 1;

/// Everything one benchmark iteration needs. Rebuilt fresh for every
/// iteration (see `fund_fresh`/`claim_fresh`/...) rather than shared: a
/// criterion iteration must not leak state — such as a voucher already
/// claimed — into the next one.
struct Fixture {
    env: Env,
    voucher: VoucherEscrowClient<'static>,
    registry: RegistryClient<'static>,
    funder: Address,
    provider: Address,
    attester: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = START_TIME);

    let admin = Address::generate(&env);
    let funder = Address::generate(&env);
    let provider = Address::generate(&env);
    let attester = Address::generate(&env);
    let fee_account = Address::generate(&env);

    let issuer = Address::generate(&env);
    let sac: StellarAssetContract = env.register_stellar_asset_contract_v2(issuer);
    let token_addr = sac.address();
    token::StellarAssetClient::new(&env, &token_addr).mint(&funder, &1_000_000_000i128);

    let registry_addr = env.register(Registry, ());
    let registry = RegistryClient::new(&env, &registry_addr);
    registry.initialize(&admin);

    let voucher_addr = env.register(VoucherEscrow, ());
    let voucher = VoucherEscrowClient::new(&env, &voucher_addr);

    let receipt_addr = env.register(ReceiptBook, ());
    ReceiptBookClient::new(&env, &receipt_addr).initialize(&admin, &voucher_addr);

    voucher.initialize(
        &admin,
        &registry_addr,
        &receipt_addr,
        &token_addr,
        &MAX_VOUCHER_AMOUNT,
        &DISPUTE_WINDOW,
        &FEE_BPS,
        &ATTESTER_SHARE_BPS,
        &fee_account,
    );

    registry.register_provider(
        &provider,
        &String::from_str(&env, "Benchmark Clinic"),
        &String::from_str(&env, "NG"),
        &ProviderCategory::Clinic,
    );
    registry.set_provider_status(&admin, &provider, &ProviderStatus::Active, &REASON_VERIFIED);
    registry.upsert_service(
        &provider,
        &CONSULT,
        &String::from_str(&env, "Outpatient consult"),
        &CONSULT_PRICE,
        &None,
    );
    registry.add_attester(&admin, &attester);

    Fixture {
        env,
        voucher,
        registry,
        funder,
        provider,
        attester,
    }
}

fn patient(env: &Env) -> BytesN<32> {
    BytesN::from_array(env, &[9u8; 32])
}

fn fund(f: &Fixture) -> u64 {
    f.voucher.create_voucher(
        &f.funder,
        &patient(&f.env),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &(START_TIME + 30 * 24 * 60 * 60),
    )
}

fn bench_fund(c: &mut Criterion) {
    c.bench_function("voucher::fund", |b| {
        b.iter_batched(
            setup,
            |f| {
                fund(&f);
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

fn bench_claim(c: &mut Criterion) {
    c.bench_function("voucher::claim", |b| {
        b.iter_batched(
            || {
                let f = setup();
                let id = fund(&f);
                (f, id)
            },
            |(f, id)| {
                f.voucher.claim(&f.provider, &id);
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

fn bench_attest(c: &mut Criterion) {
    c.bench_function("voucher::attest", |b| {
        b.iter_batched(
            || {
                let f = setup();
                let id = fund(&f);
                f.voucher.claim(&f.provider, &id);
                (f, id)
            },
            |(f, id)| {
                f.voucher.attest(&f.attester, &id);
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

fn bench_settle(c: &mut Criterion) {
    c.bench_function("voucher::settle", |b| {
        b.iter_batched(
            || {
                let f = setup();
                let id = fund(&f);
                f.voucher.claim(&f.provider, &id);
                f.voucher.attest(&f.attester, &id);
                f.env
                    .ledger()
                    .with_mut(|li| li.timestamp += DISPUTE_WINDOW + 1);
                (f, id)
            },
            |(f, id)| {
                f.voucher.settle(&id);
                // Keep `registry` alive for the whole iteration: `settle`
                // calls back into it, and a dropped client would make that
                // call's cost invisible to this benchmark.
                let _ = &f.registry;
            },
            criterion::BatchSize::SmallInput,
        );
    });
}

criterion_group!(
    hot_paths,
    bench_fund,
    bench_claim,
    bench_attest,
    bench_settle
);
criterion_main!(hot_paths);
