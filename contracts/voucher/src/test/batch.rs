//! Permissionless batch settlement (#4).

use super::*;

fn attested(f: &Fixture) -> u64 {
    let id = fund(f);
    f.voucher.claim(&f.provider, &id);
    f.voucher.attest(&f.attester, &id);
    id
}

fn ids(env: &Env, list: &[u64]) -> soroban_sdk::Vec<u64> {
    soroban_sdk::Vec::from_slice(env, list)
}

fn as_std(v: &soroban_sdk::Vec<u64>) -> std::vec::Vec<u64> {
    let mut out = std::vec::Vec::new();
    for id in v.iter() {
        out.push(id);
    }
    out
}

/// Runs `settle_batch` with the host's own budget lifted.
///
/// The SDK test environment serialises every recorded authorisation for its
/// snapshot hook under a shadow budget that a batch of nested calls exhausts.
/// That is a harness limit, not a network one. Lifting it does not disturb the
/// invocation meter: the meter resets itself at the start of the top-level
/// call, so the batch-at-limit test still measures what the batch really used
/// and asserts it against the real network caps.
fn run_batch(f: &Fixture, list: &[u64]) -> soroban_sdk::Vec<u64> {
    f.env.cost_estimate().budget().reset_unlimited();
    f.voucher.settle_batch(&ids(&f.env, list))
}

#[test]
fn mixed_batch_settles_only_the_eligible_vouchers() {
    let f = setup();
    // All three share the funding timestamp, so they become settleable
    // together.
    let already = attested(&f);
    let eligible = attested(&f);
    let not_attested = fund(&f);
    advance(&f.env, DISPUTE_WINDOW + 1);

    // Already settled outside the batch.
    f.voucher.settle(&already);

    // A voucher attested after the advance still has its dispute window open
    // when the batch runs.
    let window_open = fund_with(&f, &VoucherOptions::default());
    f.voucher.claim(&f.provider, &window_open);
    f.voucher.attest(&f.attester, &window_open);

    let returned = run_batch(
        &f,
        &[
            eligible,
            9_999,
            not_attested,
            window_open,
            already,
            eligible,
        ],
    );

    assert_eq!(as_std(&returned), [eligible]);
    assert_eq!(
        f.voucher.get_voucher(&eligible).status,
        VoucherStatus::Settled
    );
    assert_eq!(
        f.voucher.get_voucher(&not_attested).status,
        VoucherStatus::Funded
    );
    assert_eq!(
        f.voucher.get_voucher(&window_open).status,
        VoucherStatus::Attested
    );
    // One receipt, for the one voucher that settled.
    assert!(f.receipts.try_get_receipt(&eligible).is_ok());
    assert!(f.receipts.try_get_receipt(&not_attested).is_err());
}

#[test]
fn a_fully_eligible_batch_settles_every_id() {
    let f = setup();
    let a = attested(&f);
    let b = attested(&f);
    let c = attested(&f);
    advance(&f.env, DISPUTE_WINDOW + 1);

    let returned = run_batch(&f, &[a, b, c]);

    assert_eq!(as_std(&returned), [a, b, c]);
    for id in [a, b, c] {
        assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Settled);
        assert_eq!(f.receipts.get_receipt(&id).amount, CONSULT_PRICE);
    }
    assert_escrow(&f, 0);
}

#[test]
fn a_duplicate_id_settles_once() {
    let f = setup();
    let id = attested(&f);
    advance(&f.env, DISPUTE_WINDOW + 1);

    let returned = run_batch(&f, &[id, id, id]);

    assert_eq!(as_std(&returned), [id]);
    assert_eq!(f.receipts.count_for(&patient(&f.env)), 1);
}

#[test]
fn an_empty_batch_is_a_no_op() {
    let f = setup();
    let returned = run_batch(&f, &[]);
    assert_eq!(as_std(&returned).len(), 0);
}

#[test]
fn more_ids_than_the_limit_is_rejected() {
    let f = setup();
    let too_many = MAX_SETTLE_BATCH + 1;
    let mut list = std::vec::Vec::new();
    for i in 0..too_many {
        list.push(u64::from(i) + 1);
    }

    let err = f
        .voucher
        .try_settle_batch(&ids(&f.env, &list))
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::BatchTooLarge);
}

/// Funds, claims and attests exactly `MAX_SETTLE_BATCH` vouchers, settles them
/// in one call and records the measured resources.
///
/// The limit is not a guess: this test runs the largest allowed batch in the
/// host, which enforces the same instruction, ledger-entry and write budgets
/// as the network. The printed numbers are what the constant is justified
/// against.
#[test]
fn a_batch_at_the_limit_settles_and_measures_resources() {
    let f = setup();
    let mut list = std::vec::Vec::new();
    for _ in 0..MAX_SETTLE_BATCH {
        list.push(attested(&f));
    }
    advance(&f.env, DISPUTE_WINDOW + 1);

    let returned = run_batch(&f, &list);
    let resources = f.env.cost_estimate().resources();
    assert_eq!(as_std(&returned), list);
    for id in &list {
        assert_eq!(f.voucher.get_voucher(id).status, VoucherStatus::Settled);
        assert_eq!(f.receipts.get_receipt(id).amount, CONSULT_PRICE);
    }
    assert_escrow(&f, 0);

    std::println!("settle_batch({MAX_SETTLE_BATCH}): {:?}", resources);
    assert!(
        resources.instructions <= 100_000_000,
        "a full batch must stay inside the network's 100M instruction cap, got {}",
        resources.instructions
    );
    assert!(
        resources.write_entries <= 200,
        "a full batch must stay inside the network's 200-write cap, got {}",
        resources.write_entries
    );
    assert!(
        resources.memory_read_entries <= 400,
        "a full batch must stay inside the network's 400-entry cap, got {}",
        resources.memory_read_entries
    );
}
