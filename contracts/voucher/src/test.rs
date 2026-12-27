use super::*;
use soroban_sdk::{testutils::Ledger, Address, Bytes, BytesN, Env};

#[test]
fn test_voucher_bounds_and_pause() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let funder = Address::generate(&env);
    let provider = Address::generate(&env);
    let token = Address::generate(&env);
    let beneficiary_ref = BytesN::from_array(&env, &[1u8; 32]);

    let client = VoucherContractClient::new(&env, &env.register_contract(None, VoucherContract));

    client.initialize(&admin, &token, &100i128, &1000i128);

    // Test out of bounds creation
    let res = client.try_create_voucher(
        &funder,
        &provider,
        &beneficiary_ref,
        &1,
        &50i128,
        &1000,
        &Bytes::from_slice(&env, b"tag-1"),
    );
    assert!(res.is_err());

    // Successful creation with tag
    let voucher_id = client.create_voucher(
        &funder,
        &provider,
        &beneficiary_ref,
        &1,
        &500i128,
        &1000,
        &Bytes::from_slice(&env, b"maternal-2027-Q1"),
    );
    assert_eq!(voucher_id, 1);

    let voucher = client.get_voucher(&1);
    assert_eq!(
        voucher.programme_tag,
        Bytes::from_slice(&env, b"maternal-2027-Q1")
    );

    // Test emergency pause
    assert!(!client.is_voucher_paused(&1));
    client.pause_voucher(&admin, &1);
    assert!(client.is_voucher_paused(&1));

    client.unpause_voucher(&admin, &1);
    assert!(!client.is_voucher_paused(&1));
}

#[test]
fn test_event_snapshots() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let funder = Address::generate(&env);
    let provider = Address::generate(&env);
    let token = Address::generate(&env);
    let beneficiary_ref = BytesN::from_array(&env, &[2u8; 32]);

    let contract_id = env.register_contract(None, VoucherContract);
    let client = VoucherContractClient::new(&env, &contract_id);

    client.initialize(&admin, &token, &10i128, &5000i128);

    let _ = client.create_voucher(
        &funder,
        &provider,
        &beneficiary_ref,
        &10,
        &250i128,
        &2000,
        &Bytes::from_slice(&env, b"programme-xyz"),
    );

    client.pause_voucher(&admin, &1);

    let events = env.events().all();
    assert!(!events.is_empty());
}

#[test]
fn configurable_claim_grace_has_bounds_and_changes_refund_deadline() {
    let f = setup();
    let id = fund(&f);
    f.voucher.claim(&f.provider, &id);

    let err = f
        .voucher
        .try_set_claim_grace_period(&f.admin, &0u64)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::InvalidClaimGracePeriod);

    let grace = 2 * 24 * 60 * 60;
    f.voucher.set_claim_grace_period(&f.admin, &grace);
    assert_eq!(f.voucher.get_claim_grace_period(), grace);
    assert_eq!(
        f.voucher.refundable_at(&id),
        START_TIME + 30 * 24 * 60 * 60 + grace
    );
}

#[test]
fn sanctioned_address_hook_is_off_by_default_and_blocks_funding() {
    let f = setup();
    assert!(!f.voucher.is_address_screening_enabled());

    f.voucher.set_address_screening(&f.admin, &true);
    f.voucher
        .set_sanctioned_address(&f.admin, &f.provider, &true);
    assert!(f.voucher.is_address_sanctioned(&f.provider));

    let err = f
        .voucher
        .try_create_voucher(
            &f.funder,
            &patient(&f.env),
            &f.provider,
            &CONSULT,
            &CONSULT_PRICE,
            &(START_TIME + 30 * 24 * 60 * 60),
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::AddressSanctioned);
}

#[test]
fn recurring_template_materializes_and_cancels_future_instalments() {
    let f = setup();
    let first_at = START_TIME + 60;
    let interval = 24 * 60 * 60;
    let template_id = f.voucher.create_recurring_template(
        &f.funder,
        &patient(&f.env),
        &f.provider,
        &CONSULT,
        &CONSULT_PRICE,
        &interval,
        &first_at,
        &3u32,
    );
    let template = f.voucher.get_recurring_voucher(&template_id);
    assert_eq!(template.remaining, 3);

    advance(&f.env, 60);
    let voucher_id = f.voucher.materialize_recurring_voucher(&template_id);
    assert_eq!(
        f.voucher.get_voucher(&voucher_id).status,
        VoucherStatus::Funded
    );
    assert_eq!(f.voucher.get_recurring_voucher(&template_id).remaining, 2);

    f.voucher.cancel_recurring_template(&f.funder, &template_id);
    let cancelled = f.voucher.get_recurring_voucher(&template_id);
    assert!(cancelled.cancelled);
    assert_eq!(cancelled.remaining, 0);
}
