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
