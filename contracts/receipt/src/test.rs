#![cfg(test)]

use std::string::ToString;

use soroban_sdk::{testutils::Address as _, Address, BytesN, Env, String, Vec};

use crate::{
    BatchReceiptItem, DataKey, ReceiptBook, ReceiptBookClient, ReceiptError, MAX_RECEIPTS_PAGE,
    MAX_RECEIPTS_PER_BATCH, MAX_RECEIPTS_PER_BUMP, MAX_RECEIPTS_PER_CALL,
};

struct Fixture {
    env: Env,
    client: ReceiptBookClient<'static>,
    admin: Address,
    minter: Address,
}

#[test]
fn global_receipt_count_overflow_is_refused() {
    let f = setup();
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .instance()
            .set(&DataKey::TotalCount, &u32::MAX);
    });

    let provider = Address::generate(&f.env);
    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &10i128,
            &0i128,
            &10i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::MathOverflow);
    assert!(f.client.try_get_receipt(&1u64).is_err());
    assert_eq!(f.client.totals(), (u32::MAX, 0));
}

#[test]
fn global_receipt_total_overflow_is_refused() {
    let f = setup();
    let contract = f.client.address.clone();
    let near_max = i128::MAX - 5;
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .instance()
            .set(&DataKey::TotalAmount, &near_max);
    });

    let provider = Address::generate(&f.env);
    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &10i128,
            &0i128,
            &10i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::MathOverflow);
    assert!(f.client.try_get_receipt(&1u64).is_err());
    assert_eq!(f.client.totals(), (0, near_max));
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(ReceiptBook, ());
    let client = ReceiptBookClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let minter = Address::generate(&env);
    client.initialize(&admin, &minter);

    Fixture {
        env,
        client,
        admin,
        minter,
    }
}

#[test]
fn bump_extends_receipt_ttl_without_changing_fields() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000i128,
        &0i128,
        &30_000_000,
        &None,
    );
    let before = f.client.get_receipt(&1u64);

    advance_days(&f, 95);
    let mut ids = Vec::new(&f.env);
    ids.push_back(1);
    ids.push_back(999);
    f.client.bump(&ids);

    assert_eq!(receipt_ttl(&f, 1), NINETY_DAYS);
    assert_eq!(f.client.get_receipt(&1u64), before);
}

#[test]
fn bump_refuses_batches_over_the_limit() {
    let f = setup();
    let mut ids = Vec::new(&f.env);
    for id in 0..=MAX_RECEIPTS_PER_BUMP {
        ids.push_back(u64::from(id));
    }

    let err = f.client.try_bump(&ids).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::BatchTooLarge);
}

fn mint_receipt(f: &Fixture, voucher_id: u64, provider: &Address, amount: i128) {
    f.client.mint(
        &f.minter,
        &voucher_id,
        &bref(&f.env, 7),
        provider,
        &101u32,
        &amount,
        &0i128,
        &amount,
        &None::<String>,
    );
}

#[test]
fn receipt_proofs_form_a_hash_chain() {
    let f = setup();
    let provider = Address::generate(&f.env);
    assert_eq!(
        f.client.get_receipt_chain_head(),
        BytesN::from_array(&f.env, &[0u8; 32])
    );

    mint_receipt(&f, 1, &provider, 30_000_000);
    let first = f.client.get_receipt_proof(&1u64);
    assert_eq!(first.chain_index, 0);
    assert_eq!(first.previous_hash, BytesN::from_array(&f.env, &[0u8; 32]));
    assert_eq!(first.receipt, f.client.get_receipt(&1u64));
    assert!(f.client.verify_receipt_proof(&first));
    assert_eq!(f.client.get_receipt_chain_head(), first.receipt_hash);

    mint_receipt(&f, 2, &provider, 12_500_000);
    let second = f.client.get_receipt_proof(&2u64);
    assert_eq!(second.chain_index, 1);
    assert_eq!(second.previous_hash, first.receipt_hash);
    assert!(f.client.verify_receipt_proof(&second));
    assert_eq!(f.client.get_receipt_chain_head(), second.receipt_hash);
}

#[test]
fn tampered_receipt_proof_does_not_verify() {
    let f = setup();
    let provider = Address::generate(&f.env);
    mint_receipt(&f, 1, &provider, 30_000_000);
    let proof = f.client.get_receipt_proof(&1u64);
    assert!(f.client.verify_receipt_proof(&proof));

    let mut tampered = proof.clone();
    tampered.receipt.amount += 1;
    tampered.receipt.net += 1;
    assert!(!f.client.verify_receipt_proof(&tampered));

    let mut tampered = proof.clone();
    tampered.receipt.provider = Address::generate(&f.env);
    assert!(!f.client.verify_receipt_proof(&tampered));

    let mut tampered = proof.clone();
    tampered.receipt.settled_at += 1;
    assert!(!f.client.verify_receipt_proof(&tampered));

    let mut tampered = proof.clone();
    tampered.chain_index += 1;
    assert!(!f.client.verify_receipt_proof(&tampered));

    let mut tampered = proof.clone();
    tampered.previous_hash = BytesN::from_array(&f.env, &[9u8; 32]);
    assert!(!f.client.verify_receipt_proof(&tampered));

    // A split that no longer adds up fails even before the hash is checked.
    let mut tampered = proof;
    tampered.receipt.fee += 1;
    assert!(!f.client.verify_receipt_proof(&tampered));
}

#[test]
fn proof_for_unknown_or_pre_proof_receipt_is_not_fabricated() {
    let f = setup();
    assert_eq!(
        f.client
            .try_get_receipt_proof(&404u64)
            .err()
            .unwrap()
            .unwrap(),
        ReceiptError::ReceiptNotFound
    );

    let provider = Address::generate(&f.env);
    mint_receipt(&f, 1, &provider, 30_000_000);
    // Simulate a receipt minted before proofs existed.
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .remove(&DataKey::ReceiptProof(1));
    });
    assert_eq!(
        f.client
            .try_get_receipt_proof(&1u64)
            .err()
            .unwrap()
            .unwrap(),
        ReceiptError::ProofNotFound
    );
    // The receipt itself is still readable.
    assert_eq!(f.client.get_receipt(&1u64).amount, 30_000_000);
}

#[test]
fn failed_mint_does_not_advance_the_chain() {
    let f = setup();
    let provider = Address::generate(&f.env);
    mint_receipt(&f, 1, &provider, 30_000_000);
    let head = f.client.get_receipt_chain_head();

    // Duplicate voucher id.
    assert!(f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &10i128,
            &0i128,
            &10i128,
            &None::<String>,
        )
        .is_err());
    // Split that does not add up.
    assert!(f
        .client
        .try_mint(
            &f.minter,
            &2u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &10i128,
            &3i128,
            &6i128,
            &None::<String>,
        )
        .is_err());
    assert_eq!(f.client.get_receipt_chain_head(), head);

    mint_receipt(&f, 2, &provider, 10);
    assert_eq!(f.client.get_receipt_proof(&2u64).chain_index, 1);
}

/// Uploads the smallest wasm the host accepts — a header and the environment
/// metadata section — for calls that only need a hash that is on the ledger.
fn empty_wasm(env: &Env) -> BytesN<32> {
    let mut wasm = std::vec::Vec::from(*b"\0asm\x01\0\0\0\0\x1e\x11contractenvmetav0");
    wasm.extend([0, 0, 0, 0, 0, 0, 0, 23, 0, 0, 0, 0]);
    env.deployer()
        .upload_contract_wasm(soroban_sdk::Bytes::from_slice(env, &wasm))
}

fn bref(env: &Env, seed: u8) -> BytesN<32> {
    BytesN::from_array(env, &[seed; 32])
}

#[test]
fn initialize_sets_admin_and_minter() {
    let f = setup();
    assert_eq!(f.client.get_admin(), f.admin);
    assert_eq!(f.client.get_minter(), f.minter);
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
    assert!(info.has_feature(crate::FEATURE_PROVIDER_TRACK_RECORD));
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
    let err = f
        .client
        .try_initialize(&other, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::AlreadyInitialized);
}

#[test]
fn minter_mints_receipt() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000i128,
        &0i128,
        &30_000_000i128,
        &None,
    );

    let r = f.client.get_receipt(&1u64);
    assert_eq!(r.voucher_id, 1);
    assert_eq!(r.provider, provider);
    assert_eq!(r.service_code, 101);
    assert_eq!(r.amount, 30_000_000i128);
    assert_eq!(r.fee, 0);
    assert_eq!(r.net, 30_000_000i128);
    assert_eq!(r.beneficiary_ref, patient);
}

#[test]
fn fee_and_net_are_recorded_on_the_receipt() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    // A 1% protocol fee on a 30 USDC voucher, as the voucher contract pays it.
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000i128,
        &300_000i128,
        &29_700_000i128,
        &None,
    );

    let r = f.client.get_receipt(&1u64);
    assert_eq!(r.amount, 30_000_000);
    assert_eq!(r.fee, 300_000);
    assert_eq!(r.net, 29_700_000);
    assert_eq!(r.net + r.fee, r.amount);
}

#[test]
fn fee_and_net_must_add_up_to_the_amount() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    // A split that does not add up would misstate what the clinic received.
    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &patient,
            &provider,
            &101u32,
            &30_000_000i128,
            &300_000i128,
            &29_000_000i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::AmountSplitMismatch);
    assert!(f.client.try_get_receipt(&1u64).is_err());

    // A negative side is not an amount at all.
    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &patient,
            &provider,
            &101u32,
            &30_000_000i128,
            &-1i128,
            &30_000_001i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::InvalidAmount);
    assert!(f.client.try_get_receipt(&1u64).is_err());
}

#[test]
fn get_receipts_keeps_the_input_order_and_skips_unknown_ids() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    for id in 1..=3u64 {
        f.client.mint(
            &f.minter,
            &id,
            &patient,
            &provider,
            &101u32,
            &(id as i128 * 10),
            &0i128,
            &(id as i128 * 10),
            &None,
        );
    }

    // 9 does not exist; the known ids keep the order they were asked for.
    let ids = soroban_sdk::Vec::from_array(&f.env, [3u64, 9u64, 1u64]);
    let receipts = f.client.get_receipts(&ids);
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts.get(0).unwrap().voucher_id, 3);
    assert_eq!(receipts.get(0).unwrap().net, 30);
    assert_eq!(receipts.get(1).unwrap().voucher_id, 1);

    // Nothing asked for is an empty list, not an error.
    let none = f.client.get_receipts(&soroban_sdk::Vec::new(&f.env));
    assert_eq!(none.len(), 0);
}

#[test]
fn get_receipts_caps_the_batch() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    let total = MAX_RECEIPTS_PER_CALL + 5;
    let mut ids = soroban_sdk::Vec::new(&f.env);
    for id in 1..=total as u64 {
        f.client.mint(
            &f.minter, &id, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
        );
        ids.push_back(id);
    }

    // The cap is enforced: ids past it are ignored, exactly like unknown ids.
    let receipts = f.client.get_receipts(&ids);
    assert_eq!(receipts.len(), MAX_RECEIPTS_PER_CALL);
    assert_eq!(receipts.get(0).unwrap().voucher_id, 1);
    assert_eq!(
        receipts.get(MAX_RECEIPTS_PER_CALL - 1).unwrap().voucher_id,
        MAX_RECEIPTS_PER_CALL as u64,
    );
}

#[test]
fn non_minter_cannot_mint() {
    let f = setup();
    let impostor = Address::generate(&f.env);
    let provider = Address::generate(&f.env);

    let err = f
        .client
        .try_mint(
            &impostor,
            &1u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &30_000_000i128,
            &0i128,
            &30_000_000i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);
}

#[test]
fn receipts_are_not_mintable_twice() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000i128,
        &0i128,
        &30_000_000i128,
        &None,
    );

    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &patient,
            &provider,
            &101u32,
            &30_000_000i128,
            &0i128,
            &30_000_000i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::ReceiptExists);
}

#[test]
fn non_positive_amount_rejected() {
    let f = setup();
    let provider = Address::generate(&f.env);

    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &0i128,
            &0i128,
            &0i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::InvalidAmount);
}

#[test]
fn count_tracks_episodes_per_beneficiary() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let alice = bref(&f.env, 1);
    let bob = bref(&f.env, 2);

    assert_eq!(f.client.count_for(&alice), 0);

    f.client.mint(
        &f.minter, &1u64, &alice, &provider, &101u32, &10i128, &0i128, &10i128, &None,
    );
    f.client.mint(
        &f.minter, &2u64, &alice, &provider, &202u32, &20i128, &0i128, &20i128, &None,
    );
    f.client.mint(
        &f.minter, &3u64, &bob, &provider, &101u32, &30i128, &0i128, &30i128, &None,
    );

    assert_eq!(f.client.count_for(&alice), 2);
    assert_eq!(f.client.count_for(&bob), 1);
}

#[test]
fn provider_stats_report_exact_count_and_total() {
    let f = setup();
    let clinic_a = Address::generate(&f.env);
    let clinic_b = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    // A clinic nobody has minted for yet reports zeros, not an error.
    assert_eq!(f.client.provider_stats(&clinic_a), (0, 0));

    // Interleave the two clinics so a shared or leaky counter would show.
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &clinic_a,
        &101u32,
        &30_000_000i128,
        &0i128,
        &30_000_000i128,
        &None,
    );
    f.client.mint(
        &f.minter,
        &2u64,
        &patient,
        &clinic_b,
        &101u32,
        &10_000_000i128,
        &0i128,
        &10_000_000i128,
        &None,
    );
    f.client.mint(
        &f.minter,
        &3u64,
        &patient,
        &clinic_a,
        &202u32,
        &40_000_000i128,
        &0i128,
        &40_000_000i128,
        &None,
    );
    f.client.mint(
        &f.minter, &4u64, &patient, &clinic_a, &101u32, &5i128, &0i128, &5i128, &None,
    );

    assert_eq!(f.client.provider_stats(&clinic_a), (3, 70_000_005));
    assert_eq!(f.client.provider_stats(&clinic_b), (1, 10_000_000));
    assert_eq!(f.client.totals(), (4, 80_000_005));

    // The count agrees with the per-beneficiary and per-clinic views: one
    // set of receipts, three ways of reading it.
    assert_eq!(f.client.count_for(&patient), 4);
    assert_eq!(
        f.client
            .receipts_of_provider(&clinic_a, &0u32, &50u32)
            .len(),
        3
    );
}

#[test]
fn provider_count_overflow_is_refused() {
    // The count is the clinic's index length as well as its track record.
    // One more receipt would wrap it, so the mint must be refused rather
    // than report a clinic with u32::MAX receipts and a fresh index.
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter, &1u64, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
    );

    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::ProviderCount(provider.clone()), &u32::MAX);
    });

    let err = f
        .client
        .try_mint(
            &f.minter, &2u64, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::MathOverflow);

    // The refused mint wrote nothing: no receipt, no wrapped counter.
    assert!(f.client.try_get_receipt(&2u64).is_err());
    assert_eq!(f.client.provider_stats(&provider), (u32::MAX, 10i128));
}

#[test]
fn provider_total_overflow_is_refused() {
    // The total is the money a clinic has been paid. Wrapping it would
    // understate the record everyone is meant to check, so the mint fails.
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter, &1u64, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
    );

    let contract = f.client.address.clone();
    let near_max = i128::MAX - 5;
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::ProviderTotal(provider.clone()), &near_max);
    });

    let err = f
        .client
        .try_mint(
            &f.minter, &2u64, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::MathOverflow);

    // No receipt, and the running total still says what it said before.
    assert!(f.client.try_get_receipt(&2u64).is_err());
    assert_eq!(f.client.provider_stats(&provider), (1, near_max));
}

#[test]
fn provider_receipts_are_in_mint_order_and_never_mix() {
    let f = setup();
    let clinic_a = Address::generate(&f.env);
    let clinic_b = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    // Interleave the two clinics' receipts: the index must keep each
    // clinic's own order, not the global mint order.
    f.client.mint(
        &f.minter, &1u64, &patient, &clinic_a, &101u32, &10i128, &0i128, &10i128, &None,
    );
    f.client.mint(
        &f.minter, &2u64, &patient, &clinic_b, &101u32, &20i128, &0i128, &20i128, &None,
    );
    f.client.mint(
        &f.minter, &3u64, &patient, &clinic_a, &202u32, &30i128, &0i128, &30i128, &None,
    );
    f.client.mint(
        &f.minter, &4u64, &patient, &clinic_b, &202u32, &40i128, &0i128, &40i128, &None,
    );

    let a = f.client.receipts_of_provider(&clinic_a, &0u32, &10u32);
    assert_eq!(a.len(), 2);
    assert_eq!(a.get(0).unwrap().voucher_id, 1);
    assert_eq!(a.get(1).unwrap().voucher_id, 3);

    let b = f.client.receipts_of_provider(&clinic_b, &0u32, &10u32);
    assert_eq!(b.len(), 2);
    assert_eq!(b.get(0).unwrap().voucher_id, 2);
    assert_eq!(b.get(1).unwrap().voucher_id, 4);

    // A clinic with no receipts gets an empty list, not another's history.
    let clinic_c = Address::generate(&f.env);
    assert_eq!(
        f.client
            .receipts_of_provider(&clinic_c, &0u32, &10u32)
            .len(),
        0
    );
}

#[test]
fn provider_receipts_page_and_cap_the_limit() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    for id in 1..=60u64 {
        f.client.mint(
            &f.minter, &id, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
        );
    }

    // A limit above MAX_RECEIPTS_PAGE is capped.
    let first = f.client.receipts_of_provider(&provider, &0u32, &u32::MAX);
    assert_eq!(first.len(), MAX_RECEIPTS_PAGE);
    assert_eq!(first.get(0).unwrap().voucher_id, 1);
    assert_eq!(first.get(49).unwrap().voucher_id, 50);

    // The next page continues in mint order.
    let second = f.client.receipts_of_provider(&provider, &50u32, &50u32);
    assert_eq!(second.len(), 10);
    assert_eq!(second.get(0).unwrap().voucher_id, 51);
    assert_eq!(second.get(9).unwrap().voucher_id, 60);

    // Zero, a start past the end, and an exact end are all empty.
    assert_eq!(
        f.client.receipts_of_provider(&provider, &0u32, &0u32).len(),
        0
    );
    assert_eq!(
        f.client
            .receipts_of_provider(&provider, &60u32, &10u32)
            .len(),
        0
    );
    assert_eq!(
        f.client
            .receipts_of_provider(&provider, &999u32, &10u32)
            .len(),
        0
    );
}

#[test]
fn provider_index_skips_a_corrupted_entry() {
    // The index is written by `mint` and should always be complete. If a
    // bug ever leaves a hole, one bad entry must not make the rest of a
    // clinic's history unreadable.
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter, &1u64, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
    );
    f.client.mint(
        &f.minter, &2u64, &patient, &provider, &101u32, &20i128, &0i128, &20i128, &None,
    );

    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .remove(&DataKey::ProviderReceipt(provider.clone(), 0));
    });

    let receipts = f.client.receipts_of_provider(&provider, &0u32, &10u32);
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts.get(0).unwrap().voucher_id, 2);
}

#[test]
fn missing_receipt_errors() {
    let f = setup();
    let err = f.client.try_get_receipt(&404u64).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::ReceiptNotFound);
}

#[test]
fn name_symbol_and_receipt_uri_are_wallet_metadata() {
    let f = setup();
    assert_eq!(
        f.client.name(),
        String::from_str(&f.env, "SCI Care Receipt")
    );
    assert_eq!(f.client.symbol(), String::from_str(&f.env, "SCIREC"));
    assert_eq!(
        f.client.receipt_uri(&1u64),
        String::from_str(&f.env, "https://receipts.sci.health/v1/receipt/1")
    );
    assert_eq!(
        f.client.receipt_uri(&42u64),
        String::from_str(&f.env, "https://receipts.sci.health/v1/receipt/42")
    );
}

#[test]
fn receipt_uri_contains_no_patient_data() {
    let f = setup();
    let patient = bref(&f.env, 7);
    let provider = Address::generate(&f.env);
    f.client.mint(
        &f.minter, &1u64, &patient, &provider, &101u32, &10i128, &0i128, &10i128, &None,
    );

    let uri = f.client.receipt_uri(&1u64);
    // Derived from the voucher id only: no patient data, no beneficiary ref.
    assert_eq!(
        uri,
        String::from_str(&f.env, "https://receipts.sci.health/v1/receipt/1")
    );
}

#[test]
fn no_transfer_entry_points() {
    for case in AUTH_MATRIX {
        assert!(
            case.function != "transfer" && case.function != "transfer_from",
            "`{}` would make receipts transferable; receipts are soulbound",
            case.function,
        );
    }
}

#[test]
fn minter_handover_takes_two_steps() {
    let f = setup();
    let new_minter = Address::generate(&f.env);
    f.client.propose_minter(&f.admin, &new_minter);
    assert_eq!(f.client.get_minter(), f.minter);
    assert_eq!(f.client.get_pending_minter(), Some(new_minter.clone()));

    f.client.accept_minter(&new_minter);
    assert_eq!(f.client.get_minter(), new_minter);
    assert_eq!(f.client.get_pending_minter(), None);

    // Old minter loses the right to mint.
    let provider = Address::generate(&f.env);
    let err = f
        .client
        .try_mint(
            &f.minter,
            &1u64,
            &bref(&f.env, 7),
            &provider,
            &101u32,
            &10i128,
            &0i128,
            &10i128,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);
}

#[test]
fn non_admin_cannot_propose_minter() {
    let f = setup();
    let impostor = Address::generate(&f.env);
    let err = f
        .client
        .try_propose_minter(&impostor, &impostor)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);
}

#[test]
fn only_the_nominee_can_accept_minter() {
    let f = setup();
    let nominee = Address::generate(&f.env);

    // Nothing proposed yet.
    let err = f.client.try_accept_minter(&nominee).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::NoPendingMinter);

    f.client.propose_minter(&f.admin, &nominee);
    let intruder = Address::generate(&f.env);
    let err = f
        .client
        .try_accept_minter(&intruder)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);

    // The failed acceptance did not consume the nomination.
    f.client.accept_minter(&nominee);
    assert_eq!(f.client.get_minter(), nominee);
}

#[test]
fn admin_handover_takes_two_steps() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &new_admin);
    assert_eq!(f.client.get_admin(), f.admin);

    f.client.accept_admin(&new_admin);
    assert_eq!(f.client.get_admin(), new_admin);
    assert_eq!(f.client.get_pending_admin(), None);

    // The old admin can no longer propose a minter.
    let err = f
        .client
        .try_propose_minter(&f.admin, &new_admin)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);
}

#[test]
fn only_the_nominee_can_accept_admin() {
    let f = setup();
    let nominee = Address::generate(&f.env);
    let err = f.client.try_accept_admin(&nominee).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::NoPendingAdmin);

    f.client.propose_admin(&f.admin, &nominee);
    let intruder = Address::generate(&f.env);
    let err = f.client.try_accept_admin(&intruder).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);
}

// ----- authorisation matrix -----
//
// One row per public function: the exact signer it must demand, and nothing
// else. The host records one entry per address a `require_auth()` was made
// for during an invocation, so comparing `env.auths()` with the expected
// signer catches both kinds of mistake:
//
//   * a missing `require_auth()` — anyone could mint a receipt, and
//   * an extra `require_auth()` — the voucher contract could not mint one at
//     settlement, because a contract address cannot produce a signature.
//
// The table in `docs/developers/contracts.md` is the rendered form of this
// same list, and `authorisation_table_in_the_docs_matches_the_matrix` fails
// when the two drift.
//
// What breaks if this is wrong: a receipt is the patient's proof that care was
// paid for. If `mint` accepts anyone, that proof is worthless.

extern crate std;

use soroban_sdk::testutils::storage::{Instance as _, Persistent as _};
use soroban_sdk::testutils::{Events as _, Ledger as _};
use soroban_sdk::xdr::{ContractEvent, ContractEventBody, ScVal};

const DAY_IN_LEDGERS: u32 = 17_280;
const SEVEN_DAYS: u32 = 7 * DAY_IN_LEDGERS;
const THIRTY_DAYS: u32 = 30 * DAY_IN_LEDGERS;
const NINETY_DAYS: u32 = 90 * DAY_IN_LEDGERS;

/// A plain fixture plus the address the `accept_admin` row needs. It is
/// generated here rather than in `setup()` so every other test keeps the same
/// generated addresses — and therefore the same snapshots.
struct AuthFixture {
    f: Fixture,
    /// Never used as admin: the nominee for the `accept_admin` row.
    new_admin: Address,
    /// Never used as minter: the nominee for the `accept_minter` row.
    new_minter: Address,
}

impl AuthFixture {
    fn new() -> Self {
        let f = setup();
        let new_admin = Address::generate(&f.env);
        let new_minter = Address::generate(&f.env);
        Self {
            f,
            new_admin,
            new_minter,
        }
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
    /// No signature at all; the note says why (a view, a one-shot setup).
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

fn minter_addr(f: &AuthFixture) -> Address {
    f.f.minter.clone()
}

fn new_admin_addr(f: &AuthFixture) -> Address {
    f.new_admin.clone()
}

fn new_minter_addr(f: &AuthFixture) -> Address {
    f.new_minter.clone()
}

/// Every public function of the receipt book, in declaration order.
const AUTH_MATRIX: &[AuthCase] = &[
    AuthCase {
        function: "initialize",
        auth: Auth::Free("none (one-shot)"),
    },
    AuthCase {
        function: "propose_minter",
        auth: signer("`admin`", admin_addr),
    },
    AuthCase {
        function: "accept_minter",
        auth: signer("`new_minter`", new_minter_addr),
    },
    AuthCase {
        function: "mint",
        auth: signer("`minter`", minter_addr),
    },
    AuthCase {
        function: "correct_receipt",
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
        function: "get_pending_admin",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_pending_minter",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_receipt",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_receipts",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "bump",
        auth: Auth::Free("none (permissionless)"),
    },
    AuthCase {
        function: "get_receipt_proof",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_receipt_chain_head",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "verify_receipt_proof",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "count_for",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "provider_stats",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "totals",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "receipts_of_provider",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "name",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "symbol",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "receipt_uri",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_minter",
        auth: Auth::Free("none (view)"),
    },
    AuthCase {
        function: "get_admin",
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
        function: "mint_with_created_at",
        auth: signer("`minter`", minter_addr),
    },
    AuthCase {
        function: "provider_settlement_stats",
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

/// The signers the host recorded for the invocation that just ran.
fn recorded_auths(env: &Env) -> std::vec::Vec<Address> {
    env.auths()
        .into_iter()
        .map(|(address, _)| address)
        .collect()
}

fn mint_one(f: &Fixture) {
    f.client.mint(
        &f.minter,
        &1u64,
        &bref(&f.env, 7),
        &Address::generate(&f.env),
        &101u32,
        &30_000_000i128,
        &0i128,
        &30_000_000i128,
        &None,
    );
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
    let client = &f.f.client;
    let env = &f.f.env;

    match function {
        // One-shot setup needs a fresh contract, so it cannot share the
        // fixture: assert on an env that has never been initialised.
        "initialize" => {
            let env = Env::default();
            env.mock_all_auths();
            let a = Address::generate(&env);
            let address = env.register(ReceiptBook, ());
            ReceiptBookClient::new(&env, &address).initialize(&a, &a);
            return case_run(&env);
        }
        "propose_minter" => {
            client.propose_minter(&f.f.admin, &f.new_minter);
        }
        "accept_minter" => {
            client.propose_minter(&f.f.admin, &f.new_minter);
            client.accept_minter(&f.new_minter);
        }
        "bump" => {
            mint_one(&f.f);
            client.bump(&soroban_sdk::Vec::from_array(env, [1u64]));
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
        "mint" => {
            mint_one(&f.f);
        }
        "mint_with_created_at" => {
            f.f.env.ledger().with_mut(|li| li.timestamp = 1_700_000_000);
            f.f.client.mint_with_created_at(
                &f.f.minter,
                &1u64,
                &bref(&f.f.env, 7),
                &Address::generate(&f.f.env),
                &101u32,
                &30_000_000i128,
                &0i128,
                &30_000_000i128,
                &1_699_999_000u64,
            );
        }
        "issue_receipts_batch" => {
            client.issue_receipts_batch(
                &f.f.minter,
                &Address::generate(env),
                &101u32,
                &soroban_sdk::Vec::from_array(
                    env,
                    [BatchReceiptItem {
                        voucher_id: 1,
                        beneficiary_ref: bref(env, 7),
                        amount: 30_000_000,
                        fee: 300_000,
                        net: 29_700_000,
                    }],
                ),
            );
        }
        "correct_receipt" => {
            mint_one(&f.f);
            client.correct_receipt(
                &f.f.admin,
                &1u64,
                &2u64,
                &30_000_000i128,
                &300_000i128,
                &29_700_000i128,
                &String::from_str(env, "wrong amount recorded"),
            );
        }
        "propose_admin" => {
            client.propose_admin(&f.f.admin, &f.new_admin);
        }
        "accept_admin" => {
            client.propose_admin(&f.f.admin, &f.new_admin);
            client.accept_admin(&f.new_admin);
        }
        "get_pending_admin" => {
            client.get_pending_admin();
        }
        "get_pending_minter" => {
            client.get_pending_minter();
        }
        "get_receipt" => {
            mint_one(&f.f);
            client.get_receipt(&1u64);
        }
        "get_receipts" => {
            mint_one(&f.f);
            client.get_receipts(&soroban_sdk::Vec::from_array(env, [1u64, 404u64]));
        }
        "get_receipt_proof" => {
            mint_one(&f.f);
            client.get_receipt_proof(&1u64);
        }
        "get_receipt_chain_head" => {
            client.get_receipt_chain_head();
        }
        "verify_receipt_proof" => {
            mint_one(&f.f);
            let proof = client.get_receipt_proof(&1u64);
            client.verify_receipt_proof(&proof);
        }
        "count_for" => {
            client.count_for(&bref(env, 7));
        }
        "provider_stats" => {
            client.provider_stats(&f.f.minter);
        }
        "provider_settlement_stats" => {
            client.provider_settlement_stats(&f.f.minter);
        }
        "totals" => {
            client.totals();
        }
        "receipts_of_provider" => {
            client.receipts_of_provider(&f.f.minter, &0u32, &10u32);
        }
        "name" => {
            client.name();
        }
        "symbol" => {
            client.symbol();
        }
        "receipt_uri" => {
            client.receipt_uri(&1u64);
        }
        "get_minter" => {
            client.get_minter();
        }
        "get_admin" => {
            client.get_admin();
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
                 a missing require_auth() would let anyone mint, and an extra one \
                 would stop the voucher contract minting at settlement",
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
            "`{}` is documented as {note}, but it demanded {} signature(s)",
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

    let rows = doc_rows(DOCS, "receipt");
    assert_eq!(
        rows.len(),
        AUTH_MATRIX.len(),
        "docs/developers/contracts.md documents {} receipt functions but the matrix has {}",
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
        "storage reads or writes changed for a receipt entry point. If the change is \
         intentional, run `just storage-counts` and explain the new cost in the pull \
         request; if it is not, the call is doing more ledger work than it used to",
    );
}

// ----- event snapshots -----
//
// Events are an API for the indexer in `sci-healthcare-backend`, which decodes
// them by event name and field name. These tests read the decoded XDR event the
// contract publishes and pin both the topic list and the data map.
//
// What breaks if this is wrong: a renamed field turns into `undefined` in the
// indexer, and the patient's care history silently loses a column.

/// The single event published by the last invocation, from `contract`.
fn one_event(env: &Env, contract: &Address) -> ContractEvent {
    let events = env.events().all().filter_by_contract(contract);
    let list = events.events();
    assert_eq!(
        list.len(),
        1,
        "expected the invocation to publish exactly one receipt event, got {:?}",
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
            .unwrap_or_else(|_| panic!("event field `{name}` is not a usable address")),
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

/// Golden-checks `event`'s XDR against the committed fixture at
/// `fixtures/event_xdr/<name>.hex`. Regenerate with
/// `UPDATE_EVENT_XDR_FIXTURES=1 cargo test -p sci-receipt`.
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
    let admin = Address::generate(&env);
    let minter = Address::generate(&env);
    let address = env.register(ReceiptBook, ());
    ReceiptBookClient::new(&env, &address).initialize(&admin, &minter);

    let e = one_event(&env, &address);
    assert_layout(&e, "initialized", &[], &["admin"]);
    assert_eq!(field_address(&env, &e, "admin"), admin);
    golden("initialized", &e);
}

#[test]
fn minter_proposed_event_snapshot() {
    let f = setup();
    let new_minter = Address::generate(&f.env);

    f.client.propose_minter(&f.admin, &new_minter);

    let e = one_event(&f.env, &f.client.address);
    assert_layout(
        &e,
        "minter_proposed",
        &[ScVal::from(&f.admin)],
        &["pending_minter"],
    );
    assert_eq!(field_address(&f.env, &e, "pending_minter"), new_minter);
    golden("minter_proposed", &e);
}

#[test]
fn minter_changed_event_snapshot() {
    let f = setup();
    let new_minter = Address::generate(&f.env);

    f.client.propose_minter(&f.admin, &new_minter);
    f.client.accept_minter(&new_minter);

    let e = one_event(&f.env, &f.client.address);
    // `minter` is data, not a topic: an indexer reading it from the topic list
    // gets undefined, so the layout is pinned here.
    assert_layout(&e, "minter_changed", &[], &["minter"]);
    assert_eq!(field_address(&f.env, &e, "minter"), new_minter);
    golden("minter_changed", &e);
}

#[test]
fn receipt_minted_event_snapshot() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);

    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000i128,
        &0i128,
        &30_000_000i128,
        &None,
    );

    let e = one_event(&f.env, &f.client.address);
    assert_layout(
        &e,
        "receipt_minted",
        &[ScVal::from(&patient), ScVal::from(&provider)],
        &["voucher_id", "service_code", "amount", "settled_at"],
    );
    assert_eq!(field_u64(&e, "voucher_id"), 1);
    assert_eq!(field_u32(&e, "service_code"), 101);
    assert_eq!(field_i128(&e, "amount"), 30_000_000);
    assert_eq!(field_u64(&e, "settled_at"), 0);
    golden("receipt_minted", &e);
}

#[test]
fn admin_proposed_event_snapshot() {
    let f = setup();
    let nominee = Address::generate(&f.env);

    f.client.propose_admin(&f.admin, &nominee);

    let e = one_event(&f.env, &f.client.address);
    assert_layout(
        &e,
        "admin_proposed",
        &[ScVal::from(&f.admin)],
        &["pending_admin"],
    );
    assert_eq!(field_address(&f.env, &e, "pending_admin"), nominee);
    golden("admin_proposed", &e);
}

#[test]
fn admin_changed_event_snapshot() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &new_admin);

    f.client.accept_admin(&new_admin);

    let e = one_event(&f.env, &f.client.address);
    assert_layout(&e, "admin_changed", &[], &["new_admin"]);
    assert_eq!(field_address(&f.env, &e, "new_admin"), new_admin);
    golden("admin_changed", &e);
}

// ----- storage lifetime (TTL) -----
//
// A receipt is the patient's proof that care was paid for. It is only worth
// anything if it outlives the voucher, so these tests jump the ledger past the
// contract's own thresholds and prove the entries are still there.
//
// What breaks if this is wrong: a receipt that lapses has to be restored before
// it can be read, and a patient asking for their history pays for that.

fn advance_days(f: &Fixture, days: u32) {
    f.env.ledger().with_mut(|li| {
        li.sequence_number += days * DAY_IN_LEDGERS;
        li.timestamp += u64::from(days) * 24 * 60 * 60;
    });
}

fn receipt_ttl(f: &Fixture, voucher_id: u64) -> u32 {
    let contract = f.client.address.clone();
    let key = DataKey::Receipt(voucher_id);
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

fn count_ttl(f: &Fixture, beneficiary: &BytesN<32>) -> u32 {
    let contract = f.client.address.clone();
    let key = DataKey::Count(beneficiary.clone());
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

fn provider_count_ttl(f: &Fixture, provider: &Address) -> u32 {
    let contract = f.client.address.clone();
    let key = DataKey::ProviderCount(provider.clone());
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

fn provider_entry_ttl(f: &Fixture, provider: &Address, index: u32) -> u32 {
    let contract = f.client.address.clone();
    let key = DataKey::ProviderReceipt(provider.clone(), index);
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

fn provider_total_ttl(f: &Fixture, provider: &Address) -> u32 {
    let contract = f.client.address.clone();
    let key = DataKey::ProviderTotal(provider.clone());
    f.env
        .as_contract(&contract, || f.env.storage().persistent().get_ttl(&key))
}

fn instance_ttl(f: &Fixture) -> u32 {
    let contract = f.client.address.clone();
    f.env
        .as_contract(&contract, || f.env.storage().instance().get_ttl())
}

fn mint_default(f: &Fixture, voucher_id: u64, patient: &BytesN<32>, provider: &Address) {
    f.client.mint(
        &f.minter,
        &voucher_id,
        patient,
        provider,
        &101u32,
        &30_000_000,
        &0i128,
        &30_000_000,
        &None,
    );
}

#[test]
fn receipt_survives_sixty_days_of_activity() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000,
        &0i128,
        &30_000_000,
        &None,
    );

    // Ten days at a time, the way the app lists a patient's history.
    for day in 1..=6 {
        advance_days(&f, 10);
        let r = f.client.get_receipt(&1u64);
        assert_eq!(
            r.amount,
            30_000_000,
            "the receipt was archived on day {}",
            day * 10
        );
        assert_eq!(r.provider, provider);
        assert_eq!(f.client.count_for(&patient), 1);
    }

    // Day 60: the read above crossed the 30-day threshold and pushed the
    // entry back out to a full 90 days.
    assert_eq!(receipt_ttl(&f, 1), NINETY_DAYS);
}

#[test]
fn receipt_read_restores_a_lapsed_entry() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000,
        &0i128,
        &30_000_000,
        &None,
    );

    // 95 days of silence: past the 90-day TTL the mint set on the receipt.
    advance_days(&f, 95);

    // The host restores the lapsed entry on the first read; the contract's
    // read path then extends it again. Nothing is lost.
    assert_eq!(f.client.get_receipt(&1u64).amount, 30_000_000);
    assert_eq!(receipt_ttl(&f, 1), NINETY_DAYS);
    assert_eq!(f.client.count_for(&patient), 1);
}

#[test]
fn count_for_extends_its_own_entry() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000,
        &0i128,
        &30_000_000,
        &None,
    );

    // Day 61: the counter has crossed the 30-day threshold. Only a read of
    // `count_for` can extend it — the receipt's own TTL does not cover it.
    advance_days(&f, 61);
    assert_eq!(f.client.count_for(&patient), 1);
    assert_eq!(count_ttl(&f, &patient), NINETY_DAYS);

    // And an unknown beneficiary is still an ordinary zero, not an error.
    advance_days(&f, 30);
    assert_eq!(f.client.count_for(&bref(&f.env, 9)), 0);
}

#[test]
fn provider_index_extends_its_own_entries() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000,
        &0i128,
        &30_000_000,
        &None,
    );

    // Day 61: the index entries are past their 30-day threshold. Only a
    // read through `receipts_of_provider` extends them.
    advance_days(&f, 61);
    let receipts = f.client.receipts_of_provider(&provider, &0u32, &10u32);
    assert_eq!(receipts.len(), 1);
    assert_eq!(provider_count_ttl(&f, &provider), NINETY_DAYS);
    assert_eq!(provider_entry_ttl(&f, &provider, 0), NINETY_DAYS);
}

#[test]
fn provider_stats_extend_their_own_entries() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    f.client.mint(
        &f.minter,
        &1u64,
        &patient,
        &provider,
        &101u32,
        &30_000_000,
        &0i128,
        &30_000_000,
        &None,
    );

    // Day 61: the counters are past their 30-day threshold. Only a read of
    // `provider_stats` extends them — the receipt's own TTL does not cover
    // them, and neither does `receipts_of_provider` extend the total.
    advance_days(&f, 61);
    assert_eq!(f.client.provider_stats(&provider), (1, 30_000_000));
    assert_eq!(provider_count_ttl(&f, &provider), NINETY_DAYS);
    assert_eq!(provider_total_ttl(&f, &provider), NINETY_DAYS);

    // An unknown provider is still an ordinary (0, 0), not an error.
    assert_eq!(f.client.provider_stats(&Address::generate(&f.env)), (0, 0));
}

// The tests above cross the 30-day *threshold* (day 61) for the counter and
// index entries. The ones below go past the full 90-day TTL (day 95), so the
// entry has actually lapsed and been archived: the Soroban test host
// restores it on the first access (on chain that restore is a fee the caller
// pays), and the contract's own read/write path must then push the TTL back
// out to 90 days with the value intact. Every persistent key gets that
// treatment, not just `Receipt(id)`.

#[test]
fn count_read_restores_a_lapsed_entry() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);

    advance_days(&f, 95);
    assert!(
        count_ttl(&f, &patient) < THIRTY_DAYS,
        "the counter should have lapsed after 95 days"
    );

    assert_eq!(f.client.count_for(&patient), 1);
    assert_eq!(count_ttl(&f, &patient), NINETY_DAYS);
}

#[test]
fn provider_index_read_restores_lapsed_entries() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);

    advance_days(&f, 95);
    assert!(provider_count_ttl(&f, &provider) < THIRTY_DAYS);
    assert!(provider_entry_ttl(&f, &provider, 0) < THIRTY_DAYS);

    let receipts = f.client.receipts_of_provider(&provider, &0u32, &10u32);
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts.get_unchecked(0).amount, 30_000_000);
    assert_eq!(provider_count_ttl(&f, &provider), NINETY_DAYS);
    assert_eq!(provider_entry_ttl(&f, &provider, 0), NINETY_DAYS);
    assert_eq!(receipt_ttl(&f, 1), NINETY_DAYS);
}

#[test]
fn provider_stats_read_restores_lapsed_entries() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);

    advance_days(&f, 95);
    assert!(provider_count_ttl(&f, &provider) < THIRTY_DAYS);
    assert!(provider_total_ttl(&f, &provider) < THIRTY_DAYS);

    assert_eq!(f.client.provider_stats(&provider), (1, 30_000_000));
    assert_eq!(provider_count_ttl(&f, &provider), NINETY_DAYS);
    assert_eq!(provider_total_ttl(&f, &provider), NINETY_DAYS);
}

#[test]
fn mint_write_restores_every_lapsed_entry() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);

    // Everything lapses: the persistent entries at day 90 and the instance
    // (Admin/Minter/TotalCount/TotalAmount) long before, at day 30. The
    // second mint is the first access, so it must restore and then extend
    // every entry it touches, building on the restored values rather than
    // starting the counters again from zero.
    advance_days(&f, 95);
    f.client.mint(
        &f.minter,
        &2u64,
        &patient,
        &provider,
        &102u32,
        &10_000_000,
        &0i128,
        &10_000_000,
        &None,
    );

    assert_eq!(f.client.get_receipt(&1u64).amount, 30_000_000);
    assert_eq!(f.client.count_for(&patient), 2);
    assert_eq!(f.client.provider_stats(&provider), (2, 40_000_000));
    assert_eq!(f.client.totals(), (2, 40_000_000));
    assert_eq!(count_ttl(&f, &patient), NINETY_DAYS);
    assert_eq!(provider_count_ttl(&f, &provider), NINETY_DAYS);
    assert_eq!(provider_entry_ttl(&f, &provider, 1), NINETY_DAYS);
    assert_eq!(provider_total_ttl(&f, &provider), NINETY_DAYS);
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);

    // The one entry mint does not touch is the old index slot: it stays
    // lapsed until a provider read walks it, which restores and extends it.
    assert!(provider_entry_ttl(&f, &provider, 0) < THIRTY_DAYS);
    assert_eq!(
        f.client
            .receipts_of_provider(&provider, &0u32, &10u32)
            .len(),
        2
    );
    assert_eq!(provider_entry_ttl(&f, &provider, 0), NINETY_DAYS);
}

#[test]
fn totals_read_bumps_the_instance_before_it_lapses() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);

    // Setup/mint left the instance with a 30-day TTL; 25 days of silence
    // leaves five, below the 7-day threshold. `totals` is the read that
    // extends it, carrying TotalCount/TotalAmount with it.
    advance_days(&f, 25);
    assert!(instance_ttl(&f) < SEVEN_DAYS);

    assert_eq!(f.client.totals(), (1, 30_000_000));
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
}

#[test]
fn instance_keys_survive_archival_and_acceptance_bumps() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);
    let new_admin = Address::generate(&f.env);
    let new_minter = Address::generate(&f.env);
    f.client.propose_admin(&f.admin, &new_admin);
    f.client.propose_minter(&f.admin, &new_minter);
    f.client.migrate(&f.admin);
    assert_eq!(f.client.get_storage_version(), 1);

    // 35 days: past the instance's 30-day TTL, so Admin, Minter,
    // PendingAdmin, PendingMinter, TotalCount, TotalAmount and
    // StorageVersion are archived together with the whole contract. The
    // host restores the instance on first access; every value must be the
    // one that was archived, not a default.
    advance_days(&f, 35);
    assert!(instance_ttl(&f) < SEVEN_DAYS);
    assert_eq!(f.client.get_admin(), f.admin);
    assert_eq!(f.client.get_minter(), f.minter);
    assert_eq!(f.client.get_pending_admin(), Some(new_admin.clone()));
    assert_eq!(f.client.get_pending_minter(), Some(new_minter.clone()));
    assert_eq!(f.client.get_storage_version(), 1);
    assert_eq!(f.client.totals(), (1, 30_000_000));

    // The pending handovers still complete against the restored entries,
    // and accepting pushes the instance back out to a full 30 days.
    f.client.accept_admin(&new_admin);
    f.client.accept_minter(&new_minter);
    assert_eq!(f.client.get_admin(), new_admin);
    assert_eq!(f.client.get_minter(), new_minter);
    assert_eq!(instance_ttl(&f), THIRTY_DAYS);
}

#[test]
fn archived_access_without_a_restore_fails_cleanly() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let patient = bref(&f.env, 7);
    mint_default(&f, 1, &patient, &provider);

    advance_days(&f, 95);

    // Ids and addresses that never existed are ordinary typed errors /
    // zeroes after archival, never a host trap: there is nothing to
    // restore, and the contract must say so cleanly.
    let err = f.client.try_get_receipt(&999u64).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::ReceiptNotFound);
    assert_eq!(f.client.count_for(&bref(&f.env, 9)), 0);
    assert_eq!(f.client.provider_stats(&Address::generate(&f.env)), (0, 0));
    assert_eq!(
        f.client
            .receipts_of_provider(&Address::generate(&f.env), &0u32, &10u32)
            .len(),
        0
    );
    let mut ids = Vec::new(&f.env);
    ids.push_back(999);
    assert_eq!(f.client.get_receipts(&ids).len(), 0);
    // `bump` on a missing id is likewise a no-op, not an error.
    f.client.bump(&ids);

    // And the entry that does exist is restored by the host on access and
    // re-extended by the read path, as documented.
    assert_eq!(f.client.get_receipt(&1u64).amount, 30_000_000);
    assert_eq!(receipt_ttl(&f, 1), NINETY_DAYS);
}

#[test]
fn not_initialized_errors() {
    let env = Env::default();
    env.mock_all_auths();
    let _a = Address::generate(&env);
    let _patient = BytesN::from_array(&env, &[1u8; 32]);
    let addr = env.register(ReceiptBook, ());
    let client = ReceiptBookClient::new(&env, &addr);

    // Calls that read the admin/minter before initialize should return NotInitialized.
    let err = client.try_get_admin().err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::NotInitialized);
    let err = client.try_get_minter().err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::NotInitialized);
}

// ----- event table in the docs -----
//
// Events are the indexer's API. This test reads the `#[contractevent]` structs
// in `lib.rs` and compares the event names, topics and data fields with the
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
    const SOURCE: &str = include_str!("lib.rs");

    let source = events_in_source(SOURCE);
    let rows = doc_event_rows(DOCS, "receipt");
    assert_eq!(
        rows.len(),
        source.len(),
        "docs/developers/contracts.md documents {} receipt events but the source has {}",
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
                     to the receipt event table with topics {:?} and data {:?}",
                    event.name, event.topics, event.data,
                )
            });
        assert_eq!(
            split_doc_fields(&row[1]),
            event.topics,
            "the topics documented for `{}` do not match the #[topic] fields in \
             contracts/receipt/src/lib.rs",
            event.name,
        );
        assert_eq!(
            split_doc_fields(&row[2]),
            event.data,
            "the data fields documented for `{}` do not match the non-topic fields in \
             contracts/receipt/src/lib.rs. The indexer decodes them by name \
             (TOPIC_FIELDS in sci-healthcare-backend/src/stellar/events.ts)",
            event.name,
        );
    }
}

// ----- stored-type upgrade safety -----
//
// The fixtures in `fixtures/stored_types/` pin both historical layouts and
// the current layout. If a change to a `#[contracttype]` struct makes a
// historical fixture undecodable, every entry written by that release is
// unreadable unless the change is handled deliberately. Regenerate only at
// release time with `just stored-type-fixtures`.
//
// What breaks if this is wrong: a deployed contract upgrade (or a redeploy
// pointed at existing state) loses access to receipts already in the ledger.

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
    let provider = Address::from_str(
        &env,
        "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
    );

    // The fixture is the named layout the release before fee/net recorded,
    // and must keep decoding: `fee = 0`, `net = amount`.
    check_stored_type(
        &env,
        "receipt",
        crate::storage::StoredReceiptV1 {
            voucher_id: 42,
            beneficiary_ref: bref(&env, 7),
            provider: provider.clone(),
            service_code: 101,
            amount: 30_000_000,
            settled_at: 1_700_000_000,
        },
    );

    // The previous positional layout had eight fields. Keep decoding this
    // historical fixture as that versioned type; it must not be overwritten
    // with the current nine-field layout.
    check_stored_type(
        &env,
        "receipt_v2",
        crate::storage::StoredReceiptV2(
            42,
            bref(&env, 7),
            provider.clone(),
            101,
            30_000_000,
            300_000,
            29_700_000,
            1_700_000_000,
        ),
    );

    // The nine-field positional layout written before the external reference
    // and the correction fields were recorded. It is a historical fixture and
    // must keep decoding as `StoredReceiptV3`, not be overwritten with the
    // current layout: `read_receipt` dispatches on the stored field count and
    // migrates a nine-field entry lazily on first read.
    check_stored_type(
        &env,
        "receipt_v3",
        crate::storage::StoredReceiptV3(
            42,
            bref(&env, 7),
            provider.clone(),
            101,
            30_000_000,
            300_000,
            29_700_000,
            1_700_000_000,
            1_699_000_000,
        ),
    );

    // The current thirteen-field positional layout gets its own fixture, so a
    // future change cannot silently replace the record of what this release
    // writes.
    check_stored_type(
        &env,
        "receipt_v4",
        crate::storage::StoredReceipt::from_receipt(&crate::Receipt {
            voucher_id: 42,
            beneficiary_ref: bref(&env, 7),
            provider,
            service_code: 101,
            amount: 30_000_000,
            fee: 300_000,
            net: 29_700_000,
            external_ref: Some(String::from_str(&env, "record-1234")),
            settled_at: 1_700_000_000,
            created_at: 1_699_000_000,
            // An ordinary receipt: never corrected, and not a correction.
            superseded_by: None,
            corrects: None,
            correction_reason: None,
        }),
    );
}

#[test]
fn nine_field_receipt_reads_and_is_rewritten_in_the_current_layout() {
    // A receipt minted before the external reference and the correction
    // fields existed reads back with them empty, and the first read rewrites
    // it in the current thirteen-field layout.
    let f = setup();
    let provider = Address::generate(&f.env);
    let id = 43u64;
    let old = crate::storage::StoredReceiptV3(
        id,
        bref(&f.env, 7),
        provider.clone(),
        101,
        30_000_000,
        300_000,
        29_700_000,
        1_700_000_000,
        1_699_000_000,
    );
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::Receipt(id), &old);
    });

    let r = f.client.get_receipt(&id);
    assert_eq!(r.provider, provider);
    assert_eq!((r.amount, r.fee, r.net), (30_000_000, 300_000, 29_700_000));
    assert_eq!(r.settled_at, 1_700_000_000);
    assert_eq!(r.created_at, 1_699_000_000);
    assert_eq!(r.external_ref, None);
    assert_eq!(r.superseded_by, None);
    assert_eq!(r.corrects, None);
    assert_eq!(r.correction_reason, None);

    f.env.as_contract(&contract, || {
        let raw: soroban_sdk::Val = f
            .env
            .storage()
            .persistent()
            .get(&DataKey::Receipt(id))
            .unwrap();
        let fields =
            <Vec<soroban_sdk::Val> as soroban_sdk::TryFromVal<_, _>>::try_from_val(&f.env, &raw)
                .unwrap();
        assert_eq!(fields.len(), 13, "migrated on first read");
    });
    assert_eq!(
        f.client.get_receipt(&id),
        r,
        "and reads the same afterwards"
    );
}

#[test]
fn receipt_with_an_unexpected_layout_is_not_found() {
    // A stored value that is neither a current nor a legacy receipt must not
    // be decoded into one: report it missing, exactly like an absent entry.
    let f = setup();
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        let bad = soroban_sdk::Vec::<soroban_sdk::Val>::from_array(
            &f.env,
            [soroban_sdk::Val::from(1u32)],
        );
        f.env
            .storage()
            .persistent()
            .set(&DataKey::Receipt(1u64), &bad);
    });

    let err = f.client.try_get_receipt(&1u64).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::ReceiptNotFound);
}

#[test]
fn old_format_receipt_still_decodes() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let id = 42u64;

    // Exactly what the previous release wrote: a named receipt without the
    // split. It must read back, with the gross amount as the net.
    let old = crate::storage::StoredReceiptV1 {
        voucher_id: id,
        beneficiary_ref: bref(&f.env, 7),
        provider: provider.clone(),
        service_code: 101,
        amount: 30_000_000,
        settled_at: 1_700_000_000,
    };
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::Receipt(id), &old);
    });

    let r = f.client.get_receipt(&id);
    assert_eq!(r.voucher_id, id);
    assert_eq!(r.provider, provider);
    assert_eq!(r.service_code, 101);
    assert_eq!(r.amount, 30_000_000);
    assert_eq!(r.settled_at, 1_700_000_000);
    assert_eq!(r.fee, 0, "the old layout never recorded a fee");
    assert_eq!(r.net, 30_000_000, "the gross amount is all it knew");
    assert_eq!(r.external_ref, None);
    assert_eq!(r.net + r.fee, r.amount);

    // And the batch view reads it the same way.
    let receipts = f
        .client
        .get_receipts(&soroban_sdk::Vec::from_array(&f.env, [id]));
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts.get(0).unwrap().net, 30_000_000);
}

#[test]
fn eight_field_receipt_migrates_to_current_layout() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let id = 42u64;
    let old = crate::storage::StoredReceiptV2(
        id,
        bref(&f.env, 7),
        provider.clone(),
        101,
        30_000_000,
        300_000,
        29_700_000,
        1_700_000_000,
    );
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::Receipt(id), &old);
    });

    let receipt = f.client.get_receipt(&id);
    assert_eq!(receipt.voucher_id, id);
    assert_eq!(receipt.provider, provider);
    assert_eq!(receipt.amount, 30_000_000);
    assert_eq!(receipt.fee, 300_000);
    assert_eq!(receipt.net, 29_700_000);
    assert_eq!(receipt.settled_at, 1_700_000_000);
    assert_eq!(receipt.created_at, 0, "the old layout had no funding time");

    f.env.as_contract(&contract, || {
        let current: crate::storage::StoredReceipt = f
            .env
            .storage()
            .persistent()
            .get(&DataKey::Receipt(id))
            .expect("reading the old entry rewrites it in the current layout");
        assert_eq!(current.into_receipt(), receipt);
    });
    assert_eq!(f.client.get_receipt(&id), receipt);
}

#[test]
fn upgrade_and_migrate_receipt() {
    let f = setup();
    f.env.mock_all_auths();

    assert_eq!(f.client.get_storage_version(), 0);

    let stranger = Address::generate(&f.env);
    let dummy_hash = BytesN::from_array(&f.env, &[1u8; 32]);

    // Stranger cannot upgrade or migrate
    let err = f
        .client
        .try_upgrade(&stranger, &dummy_hash)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);
    let err = f.client.try_migrate(&stranger).err().unwrap().unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);

    // Admin can migrate
    f.client.migrate(&f.admin);
    assert_eq!(f.client.get_storage_version(), 1);
}

// ----- batch receipt issuance (#479) -----

fn batch_item(env: &Env, voucher_id: u64, seed: u8, amount: i128, fee: i128) -> BatchReceiptItem {
    BatchReceiptItem {
        voucher_id,
        beneficiary_ref: bref(env, seed),
        amount,
        fee,
        net: amount - fee,
    }
}

#[test]
fn batch_receipts_issued_event_snapshot() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let items = Vec::from_array(
        &f.env,
        [
            batch_item(&f.env, 1, 1, 10_000_000, 100_000),
            batch_item(&f.env, 2, 2, 20_000_000, 200_000),
        ],
    );

    f.client
        .issue_receipts_batch(&f.minter, &provider, &101u32, &items);

    let events = f.env.events().all().filter_by_contract(&f.client.address);
    let list = events.events();
    assert_eq!(list.len(), 3);
    let summary = list[2].clone();
    assert_layout(
        &summary,
        "batch_receipts_issued",
        &[ScVal::from(&provider)],
        &["count", "service_code", "total_amount"],
    );
    assert_eq!(field_u32(&summary, "service_code"), 101);
    assert_eq!(field_u32(&summary, "count"), 2);
    assert_eq!(field_i128(&summary, "total_amount"), 30_000_000);
}

#[test]
fn batch_of_one_and_typical_batch_issue_sequential_receipts_in_order() {
    let f = setup();
    let provider = Address::generate(&f.env);

    // Batch of 1.
    let single = Vec::from_array(&f.env, [batch_item(&f.env, 10, 1, 30_000_000, 300_000)]);
    let ids = f
        .client
        .issue_receipts_batch(&f.minter, &provider, &101u32, &single);
    assert_eq!(ids, Vec::from_array(&f.env, [10u64]));

    // Typical group session batch of 3.
    let group = Vec::from_array(
        &f.env,
        [
            batch_item(&f.env, 11, 2, 10_000_000, 100_000),
            batch_item(&f.env, 12, 3, 15_000_000, 150_000),
            batch_item(&f.env, 13, 2, 25_000_000, 250_000),
        ],
    );
    let group_ids = f
        .client
        .issue_receipts_batch(&f.minter, &provider, &202u32, &group);
    assert_eq!(group_ids, Vec::from_array(&f.env, [11u64, 12u64, 13u64]));

    assert_eq!(f.client.totals(), (4, 80_000_000));
    assert_eq!(f.client.provider_stats(&provider), (4, 80_000_000));
    assert_eq!(f.client.count_for(&bref(&f.env, 1)), 1);
    assert_eq!(f.client.count_for(&bref(&f.env, 2)), 2);
    assert_eq!(f.client.count_for(&bref(&f.env, 3)), 1);

    let listed = f.client.receipts_of_provider(&provider, &0u32, &10u32);
    assert_eq!(listed.len(), 4);
    assert_eq!(listed.get_unchecked(0).voucher_id, 10);
    assert_eq!(listed.get_unchecked(1).voucher_id, 11);
    assert_eq!(listed.get_unchecked(2).voucher_id, 12);
    assert_eq!(listed.get_unchecked(3).voucher_id, 13);
}

#[test]
fn batch_accepts_max_size_and_rejects_empty_and_over_max() {
    let f = setup();
    let provider = Address::generate(&f.env);

    let empty: Vec<BatchReceiptItem> = Vec::new(&f.env);
    let err = f
        .client
        .try_issue_receipts_batch(&f.minter, &provider, &101u32, &empty)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::EmptyBatch);

    let mut max_items = Vec::new(&f.env);
    for idx in 1..=u64::from(MAX_RECEIPTS_PER_BATCH) {
        max_items.push_back(batch_item(&f.env, idx, idx as u8, 1_000_000, 10_000));
    }
    let ids = f
        .client
        .issue_receipts_batch(&f.minter, &provider, &101u32, &max_items);
    assert_eq!(ids.len(), MAX_RECEIPTS_PER_BATCH);
    assert_eq!(ids.get_unchecked(0), 1);
    assert_eq!(
        ids.get_unchecked(MAX_RECEIPTS_PER_BATCH - 1),
        u64::from(MAX_RECEIPTS_PER_BATCH)
    );

    let mut too_many = Vec::new(&f.env);
    for idx in 100..=100 + u64::from(MAX_RECEIPTS_PER_BATCH) {
        too_many.push_back(batch_item(&f.env, idx, idx as u8, 1_000_000, 10_000));
    }
    let err = f
        .client
        .try_issue_receipts_batch(&f.minter, &provider, &101u32, &too_many)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::BatchTooLarge);
}

#[test]
fn batch_is_atomic_on_invalid_item_or_duplicate() {
    let f = setup();
    let provider = Address::generate(&f.env);

    // Pre-existing receipt 99.
    f.client.mint(
        &f.minter,
        &99u64,
        &bref(&f.env, 9),
        &provider,
        &101u32,
        &5_000_000,
        &0,
        &5_000_000,
        &None,
    );

    // Item 2 has a split mismatch: items 0 and 1 must roll back completely.
    let bad_split = Vec::from_array(
        &f.env,
        [
            batch_item(&f.env, 1, 1, 10_000_000, 100_000),
            batch_item(&f.env, 2, 2, 10_000_000, 100_000),
            BatchReceiptItem {
                voucher_id: 3,
                beneficiary_ref: bref(&f.env, 3),
                amount: 10_000_000,
                fee: 100_000,
                net: 1_000_000,
            },
        ],
    );
    let err = f
        .client
        .try_issue_receipts_batch(&f.minter, &provider, &101u32, &bad_split)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::AmountSplitMismatch);
    assert!(f.client.try_get_receipt(&1u64).is_err());
    assert!(f.client.try_get_receipt(&2u64).is_err());
    assert_eq!(f.client.totals(), (1, 5_000_000));
    assert_eq!(f.client.provider_stats(&provider), (1, 5_000_000));
    assert_eq!(f.client.count_for(&bref(&f.env, 1)), 0);
    assert_eq!(
        f.env
            .events()
            .all()
            .filter_by_contract(&f.client.address)
            .events()
            .len(),
        0
    );

    // Duplicate voucher_id within the same batch rolls back.
    let dup_in_batch = Vec::from_array(
        &f.env,
        [
            batch_item(&f.env, 20, 1, 10_000_000, 100_000),
            batch_item(&f.env, 20, 2, 10_000_000, 100_000),
        ],
    );
    let err = f
        .client
        .try_issue_receipts_batch(&f.minter, &provider, &101u32, &dup_in_batch)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::ReceiptExists);
    assert!(f.client.try_get_receipt(&20u64).is_err());

    // Collision with pre-existing receipt 99 rolls back earlier item 21.
    let dup_existing = Vec::from_array(
        &f.env,
        [
            batch_item(&f.env, 21, 1, 10_000_000, 100_000),
            batch_item(&f.env, 99, 2, 10_000_000, 100_000),
        ],
    );
    let err = f
        .client
        .try_issue_receipts_batch(&f.minter, &provider, &101u32, &dup_existing)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::ReceiptExists);
    assert!(f.client.try_get_receipt(&21u64).is_err());
    assert_eq!(f.client.totals(), (1, 5_000_000));
}

#[test]
fn batch_matches_n_single_mints_in_state_and_events() {
    let f_single = setup();
    let f_batch = setup();
    let provider = Address::generate(&f_single.env);
    let provider_b = Address::from_str(&f_batch.env, &provider.to_string().to_string());

    let entries = [
        (1u64, 1u8, 10_000_000i128, 100_000i128),
        (2u64, 2u8, 25_000_000i128, 250_000i128),
        (3u64, 1u8, 15_000_000i128, 150_000i128),
    ];

    let mut single_events = std::vec::Vec::new();
    for (id, seed, amount, fee) in entries {
        f_single.client.mint(
            &f_single.minter,
            &id,
            &bref(&f_single.env, seed),
            &provider,
            &101u32,
            &amount,
            &fee,
            &(amount - fee),
            &None,
        );
        let evs = f_single
            .env
            .events()
            .all()
            .filter_by_contract(&f_single.client.address);
        single_events.push(evs.events()[0].clone());
    }

    let mut batch_items = Vec::new(&f_batch.env);
    for (id, seed, amount, fee) in entries {
        batch_items.push_back(batch_item(&f_batch.env, id, seed, amount, fee));
    }
    f_batch
        .client
        .issue_receipts_batch(&f_batch.minter, &provider_b, &101u32, &batch_items);

    let batch_events = f_batch
        .env
        .events()
        .all()
        .filter_by_contract(&f_batch.client.address);
    let batch_list = batch_events.events();
    // N ReceiptMinted events + 1 BatchReceiptsIssued summary event.
    assert_eq!(batch_list.len(), entries.len() + 1);

    for (idx, single_ev) in single_events.iter().enumerate() {
        let batch_ev = &batch_list[idx];
        assert_eq!(topics(batch_ev).len(), topics(single_ev).len());
        assert_eq!(symbol(&topics(batch_ev)[0]), Some("receipt_minted"));
        assert_eq!(field_names(batch_ev), field_names(single_ev));
        assert_eq!(
            field_u64(batch_ev, "voucher_id"),
            field_u64(single_ev, "voucher_id")
        );
        assert_eq!(
            field_u32(batch_ev, "service_code"),
            field_u32(single_ev, "service_code")
        );
        assert_eq!(
            field_i128(batch_ev, "amount"),
            field_i128(single_ev, "amount")
        );
        assert_eq!(
            field_u64(batch_ev, "settled_at"),
            field_u64(single_ev, "settled_at")
        );
    }

    assert_eq!(f_batch.client.totals(), f_single.client.totals());
    assert_eq!(
        f_batch.client.provider_stats(&provider_b),
        f_single.client.provider_stats(&provider)
    );
    assert_eq!(
        f_batch.client.count_for(&bref(&f_batch.env, 1)),
        f_single.client.count_for(&bref(&f_single.env, 1))
    );
    for (id, _, _, _) in entries {
        let r_s = f_single.client.get_receipt(&id);
        let r_b = f_batch.client.get_receipt(&id);
        assert_eq!(r_b.voucher_id, r_s.voucher_id);
        assert_eq!(r_b.service_code, r_s.service_code);
        assert_eq!(r_b.amount, r_s.amount);
        assert_eq!(r_b.fee, r_s.fee);
        assert_eq!(r_b.net, r_s.net);
        assert_eq!(r_b.settled_at, r_s.settled_at);
    }
}

#[test]
fn batch_rejects_unauthorized_or_unsigned_minter() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let stranger = Address::generate(&f.env);
    let items = Vec::from_array(&f.env, [batch_item(&f.env, 1, 1, 10_000_000, 100_000)]);

    let err = f
        .client
        .try_issue_receipts_batch(&stranger, &provider, &101u32, &items)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, ReceiptError::NotAuthorized);

    f.env.mock_auths(&[]);
    assert!(f
        .client
        .try_issue_receipts_batch(&f.minter, &provider, &101u32, &items)
        .is_err());
    f.env.mock_all_auths();
    assert_eq!(f.client.totals(), (0, 0));
}

#[test]
fn batch_uses_fewer_storage_reads_and_writes_than_single_mints() {
    let f_single = setup();
    let f_batch = setup();
    let provider_s = Address::generate(&f_single.env);
    let provider_b = Address::generate(&f_batch.env);

    let mut single_reads = 0u32;
    let mut single_writes = 0u32;
    let mut items = Vec::new(&f_batch.env);
    for id in 1..=5u64 {
        f_single.client.mint(
            &f_single.minter,
            &id,
            &bref(&f_single.env, id as u8),
            &provider_s,
            &101u32,
            &10_000_000,
            &100_000,
            &9_900_000,
            &None,
        );
        let res = f_single.env.cost_estimate().resources();
        single_reads += res.memory_read_entries;
        single_writes += res.write_entries;

        items.push_back(batch_item(&f_batch.env, id, id as u8, 10_000_000, 100_000));
    }

    f_batch
        .client
        .issue_receipts_batch(&f_batch.minter, &provider_b, &101u32, &items);
    let batch_res = f_batch.env.cost_estimate().resources();

    assert!(
        batch_res.memory_read_entries < single_reads,
        "batch reads ({}) should be fewer than {} single mint reads ({})",
        batch_res.memory_read_entries,
        5,
        single_reads
    );
    assert!(
        batch_res.write_entries < single_writes,
        "batch writes ({}) should be fewer than {} single mint writes ({})",
        batch_res.write_entries,
        5,
        single_writes
    );
}

#[test]
fn migrate_then_read_transforms_a_legacy_receipt_in_place() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let id = 42u64;
    let old = crate::storage::StoredReceiptV1 {
        voucher_id: id,
        beneficiary_ref: bref(&f.env, 7),
        provider: provider.clone(),
        service_code: 101,
        amount: 30_000_000,
        settled_at: 1_700_000_000,
    };
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::Receipt(id), &old);
    });

    f.client.migrate(&f.admin);
    assert_eq!(f.client.get_storage_version(), 1);

    // The first read after the migration rewrites the legacy entry in the
    // current positional layout, defaulting fee and net from the gross amount.
    let r = f.client.get_receipt(&id);
    assert_eq!(r.voucher_id, id);
    assert_eq!(r.provider, provider);
    assert_eq!(r.service_code, 101);
    assert_eq!(r.amount, 30_000_000);
    assert_eq!(r.fee, 0);
    assert_eq!(r.net, 30_000_000);
    assert_eq!(r.settled_at, 1_700_000_000);

    f.env.as_contract(&contract, || {
        let stored: crate::storage::StoredReceipt = f
            .env
            .storage()
            .persistent()
            .get(&DataKey::Receipt(id))
            .expect("the legacy entry was rewritten");
        assert_eq!(stored.into_receipt(), r);
    });

    // A second read is unchanged and the version does not move on its own.
    assert_eq!(f.client.get_receipt(&id), r);
    assert_eq!(f.client.get_storage_version(), 1);
}

// ----- provider settlement statistics (#437) -----
//
// The average is the mean real elapsed time from voucher funding to
// settlement, built only from receipts whose creation time is known.

const FUNDED_AT: u64 = 1_700_000_000;
const DAY: u64 = 24 * 60 * 60;

/// Mints a receipt for `provider` as if the voucher was funded at
/// `created_at` and settled `elapsed` seconds later.
fn mint_after(f: &Fixture, id: u64, provider: &Address, elapsed: u64) {
    let settled_at = FUNDED_AT + elapsed;
    f.env.ledger().with_mut(|li| li.timestamp = settled_at);
    f.client.mint_with_created_at(
        &f.minter,
        &id,
        &bref(&f.env, 9),
        provider,
        &101u32,
        &1_000i128,
        &10i128,
        &990i128,
        &FUNDED_AT,
    );
}

#[test]
fn a_provider_with_no_receipts_has_zero_statistics() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let stats = f.client.provider_settlement_stats(&provider);
    assert_eq!(stats.total_receipts, 0);
    assert_eq!(stats.total_settled_amount, 0);
    assert_eq!(stats.average_settlement_secs, 0);
    assert_eq!(stats.timed_receipts, 0);
    assert_eq!(stats.untimed_receipts, 0);
}

#[test]
fn one_receipt_reports_its_own_settlement_time() {
    let f = setup();
    let provider = Address::generate(&f.env);
    mint_after(&f, 1, &provider, 3 * DAY);

    let stats = f.client.provider_settlement_stats(&provider);
    assert_eq!(stats.total_receipts, 1);
    assert_eq!(stats.total_settled_amount, 1_000);
    assert_eq!(stats.average_settlement_secs, 3 * DAY);
    assert_eq!(stats.timed_receipts, 1);
    assert_eq!(stats.untimed_receipts, 0);
    // The receipt carries the funding time it was built from.
    let receipt = f.client.get_receipt(&1);
    assert_eq!(receipt.created_at, FUNDED_AT);
    assert_eq!(receipt.settled_at, FUNDED_AT + 3 * DAY);
}

#[test]
fn the_average_is_the_mean_of_the_real_elapsed_times() {
    let f = setup();
    let provider = Address::generate(&f.env);
    mint_after(&f, 1, &provider, DAY);
    mint_after(&f, 2, &provider, 2 * DAY);
    mint_after(&f, 3, &provider, 6 * DAY);

    let stats = f.client.provider_settlement_stats(&provider);
    assert_eq!(stats.total_receipts, 3);
    assert_eq!(stats.timed_receipts, 3);
    // (1 + 2 + 6) / 3 = 3 days.
    assert_eq!(stats.average_settlement_secs, 3 * DAY);
}

#[test]
fn a_receipt_without_a_funding_time_is_left_out_of_the_average() {
    let f = setup();
    let provider = Address::generate(&f.env);

    // A legacy mint: no creation time, so the duration is unknown.
    f.env.ledger().with_mut(|li| li.timestamp = FUNDED_AT);
    f.client.mint(
        &f.minter,
        &1u64,
        &bref(&f.env, 9),
        &provider,
        &101u32,
        &1_000i128,
        &10i128,
        &990i128,
        &None::<String>,
    );
    mint_after(&f, 2, &provider, 4 * DAY);

    let stats = f.client.provider_settlement_stats(&provider);
    assert_eq!(stats.total_receipts, 2);
    assert_eq!(stats.timed_receipts, 1);
    assert_eq!(stats.untimed_receipts, 1);
    // The unknown duration is not counted as zero: the average is the one
    // duration that was actually measured.
    assert_eq!(stats.average_settlement_secs, 4 * DAY);
    assert_eq!(f.client.get_receipt(&1).created_at, 0);
}

#[test]
fn only_untimed_receipts_report_no_average_rather_than_zero_seconds() {
    let f = setup();
    let provider = Address::generate(&f.env);
    f.env.ledger().with_mut(|li| li.timestamp = FUNDED_AT);
    f.client.mint(
        &f.minter,
        &1u64,
        &bref(&f.env, 9),
        &provider,
        &101u32,
        &1_000i128,
        &10i128,
        &990i128,
        &None::<String>,
    );

    let stats = f.client.provider_settlement_stats(&provider);
    assert_eq!(stats.total_receipts, 1);
    assert_eq!(stats.timed_receipts, 0);
    assert_eq!(stats.untimed_receipts, 1);
    assert_eq!(
        stats.average_settlement_secs, 0,
        "there is nothing to average; `timed_receipts` says so"
    );
}

#[test]
fn a_funding_time_after_settlement_is_treated_as_unknown() {
    let f = setup();
    let provider = Address::generate(&f.env);
    f.env.ledger().with_mut(|li| li.timestamp = FUNDED_AT);
    f.client.mint_with_created_at(
        &f.minter,
        &1u64,
        &bref(&f.env, 9),
        &provider,
        &101u32,
        &1_000i128,
        &10i128,
        &990i128,
        // A time in the future cannot be a real funding time.
        &(FUNDED_AT + 1),
    );

    let receipt = f.client.get_receipt(&1);
    assert_eq!(receipt.created_at, 0);
    let stats = f.client.provider_settlement_stats(&provider);
    assert_eq!(stats.timed_receipts, 0);
    assert_eq!(stats.untimed_receipts, 1);
}

#[test]
fn settlement_statistics_are_per_provider() {
    let f = setup();
    let first = Address::generate(&f.env);
    let second = Address::generate(&f.env);
    mint_after(&f, 1, &first, 2 * DAY);
    mint_after(&f, 2, &second, 9 * DAY);

    assert_eq!(
        f.client
            .provider_settlement_stats(&first)
            .average_settlement_secs,
        2 * DAY
    );
    assert_eq!(
        f.client
            .provider_settlement_stats(&second)
            .average_settlement_secs,
        9 * DAY
    );
    assert_eq!(f.client.provider_settlement_stats(&first).total_receipts, 1);
    assert_eq!(
        f.client.provider_settlement_stats(&second).total_receipts,
        1
    );
}

#[test]
fn the_original_provider_stats_view_still_works() {
    let f = setup();
    let provider = Address::generate(&f.env);
    mint_after(&f, 1, &provider, DAY);
    // The older `(count, total)` view keeps its shape and its numbers.
    assert_eq!(f.client.provider_stats(&provider), (1, 1_000));
}

#[test]
fn an_eight_value_receipt_still_decodes_and_is_rewritten() {
    let f = setup();
    let provider = Address::generate(&f.env);
    let id = 42u64;
    let old = crate::storage::StoredReceiptV2(
        id,
        bref(&f.env, 7),
        provider.clone(),
        101,
        30_000_000,
        0,
        30_000_000,
        FUNDED_AT,
    );
    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::Receipt(id), &old);
    });

    let receipt = f.client.get_receipt(&id);
    assert_eq!(receipt.created_at, 0, "the layout had no funding time");
    assert_eq!(receipt.net, 30_000_000);

    // It is rewritten in the current nine-value layout, so a second read still
    // works and the entry has grown by one value.
    let again = f.client.get_receipt(&id);
    assert_eq!(again, receipt);
    let stored: crate::storage::StoredReceipt = f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .get(&DataKey::Receipt(id))
            .unwrap()
    });
    assert_eq!(stored.0, id);
}
