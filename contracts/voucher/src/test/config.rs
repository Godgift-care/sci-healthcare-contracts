//! Funding-time fee snapshot and delayed configuration (#12).

use super::*;

fn proposed_window() -> u64 {
    48 * 60 * 60
}

#[test]
fn a_voucher_snapshots_the_fee_at_funding() {
    let f = setup_with(500, ATTESTER_SHARE_BPS);
    let id = fund(&f);
    assert_eq!(f.voucher.get_voucher(&id).fee_bps, 500);

    let (fee, net) = f.voucher.quote(&CONSULT_PRICE);
    assert_eq!(fee, CONSULT_PRICE * 500 / 10_000);
    assert_eq!(net, CONSULT_PRICE - fee);
}

#[test]
fn config_cannot_be_applied_before_the_delay() {
    let f = setup();
    f.voucher
        .propose_config(&f.admin, &500u32, &proposed_window(), &f.fee_account);

    let pending = f.voucher.get_pending_config().unwrap();
    assert_eq!(pending.fee_bps, 500);
    assert_eq!(pending.dispute_window, proposed_window());
    assert_eq!(pending.effective_at, START_TIME + CONFIG_CHANGE_DELAY_SECS);

    advance(&f.env, CONFIG_CHANGE_DELAY_SECS - 1);
    let err = f.voucher.try_apply_config(&f.admin).err().unwrap().unwrap();
    assert_eq!(err, VoucherError::ConfigChangeNotReady);
    assert_eq!(f.voucher.get_config().fee_bps, FEE_BPS);

    advance(&f.env, 1);
    f.voucher.apply_config(&f.admin);
    assert_eq!(f.voucher.get_config().fee_bps, 500);
    assert!(f.voucher.get_pending_config().is_none());
}

#[test]
fn config_proposal_and_change_events() {
    let f = setup();
    f.voucher
        .propose_config(&f.admin, &500u32, &proposed_window(), &f.fee_account);

    let e = one_event(&f);
    assert_name_and_topic(&e, "config_proposed");
    assert_eq!(field_u32(&e, "fee_bps"), 500);
    assert_eq!(field_u64(&e, "dispute_window"), proposed_window());
    assert_eq!(
        field_u64(&e, "effective_at"),
        START_TIME + CONFIG_CHANGE_DELAY_SECS
    );
    assert_eq!(
        field_names(&e),
        ["dispute_window", "effective_at", "fee_account", "fee_bps"]
    );

    advance(&f.env, CONFIG_CHANGE_DELAY_SECS);
    f.voucher.apply_config(&f.admin);
    let e = one_event(&f);
    assert_name_and_topic(&e, "config_changed");
    assert_eq!(field_u32(&e, "fee_bps"), 500);
    assert_eq!(field_u64(&e, "dispute_window"), proposed_window());
    assert_eq!(
        field_names(&e),
        ["dispute_window", "fee_account", "fee_bps"]
    );
}

#[test]
fn only_the_admin_can_propose_or_apply() {
    let f = setup();
    let err = f
        .voucher
        .try_propose_config(&f.funder, &500u32, &proposed_window(), &f.fee_account)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);

    f.voucher
        .propose_config(&f.admin, &500u32, &proposed_window(), &f.fee_account);
    advance(&f.env, CONFIG_CHANGE_DELAY_SECS);
    let err = f
        .voucher
        .try_apply_config(&f.funder)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);
    assert_eq!(f.voucher.get_config().fee_bps, FEE_BPS);
}

#[test]
fn propose_config_validates_its_values() {
    let f = setup();

    let err = f
        .voucher
        .try_propose_config(&f.admin, &1_001u32, &proposed_window(), &f.fee_account)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::InvalidFee);

    // The attester share is carved out of the fee, so the fee cannot fall
    // below it.
    let err = f
        .voucher
        .try_propose_config(&f.admin, &10u32, &proposed_window(), &f.fee_account)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::InvalidAttesterShare);

    let err = f
        .voucher
        .try_propose_config(&f.admin, &500u32, &0u64, &f.fee_account)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::InvalidDisputeWindow);

    let (_, max) = f.voucher.get_dispute_window_bounds();
    let err = f
        .voucher
        .try_propose_config(&f.admin, &500u32, &(max + 1), &f.fee_account)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::InvalidDisputeWindow);
    assert!(f.voucher.get_pending_config().is_none());
}

#[test]
fn apply_config_without_a_proposal_errors() {
    let f = setup();
    let err = f.voucher.try_apply_config(&f.admin).err().unwrap().unwrap();
    assert_eq!(err, VoucherError::NoPendingConfig);
}

#[test]
fn a_reproposal_replaces_the_pending_change_and_restarts_the_delay() {
    let f = setup();
    f.voucher
        .propose_config(&f.admin, &500u32, &proposed_window(), &f.fee_account);
    advance(&f.env, CONFIG_CHANGE_DELAY_SECS - 1);
    f.voucher
        .propose_config(&f.admin, &250u32, &proposed_window(), &f.fee_account);

    let pending = f.voucher.get_pending_config().unwrap();
    assert_eq!(pending.fee_bps, 250);
    assert_eq!(
        pending.effective_at,
        START_TIME + CONFIG_CHANGE_DELAY_SECS - 1 + CONFIG_CHANGE_DELAY_SECS
    );

    advance(&f.env, 1);
    let err = f.voucher.try_apply_config(&f.admin).err().unwrap().unwrap();
    assert_eq!(err, VoucherError::ConfigChangeNotReady);
}

#[test]
fn an_existing_voucher_keeps_its_fee_after_a_configuration_change() {
    let f = setup();
    let old_id = fund(&f);
    f.voucher.claim(&f.provider, &old_id);
    f.voucher.attest(&f.attester, &old_id);

    f.voucher
        .propose_config(&f.admin, &500u32, &proposed_window(), &f.fee_account);
    advance(&f.env, CONFIG_CHANGE_DELAY_SECS);
    f.voucher.apply_config(&f.admin);
    assert_eq!(f.voucher.get_config().fee_bps, 500);

    // A voucher funded after the change carries the new fee.
    let new_id = fund(&f);
    f.voucher.claim(&f.provider, &new_id);
    f.voucher.attest(&f.attester, &new_id);
    assert_eq!(f.voucher.get_voucher(&new_id).fee_bps, 500);
    assert_eq!(f.voucher.get_voucher(&old_id).fee_bps, FEE_BPS);

    // Quote prices new vouchers at the new fee.
    let (quoted_fee, _) = f.voucher.quote(&CONSULT_PRICE);
    assert_eq!(quoted_fee, CONSULT_PRICE * 500 / 10_000);

    // Settle both. The old voucher pays the fee it was funded under.
    advance(&f.env, DISPUTE_WINDOW + 1);
    let provider_before = f.token.balance(&f.provider);
    f.voucher.settle(&old_id);
    let old_fee = CONSULT_PRICE * FEE_BPS as i128 / 10_000;
    assert_eq!(
        f.token.balance(&f.provider),
        provider_before + CONSULT_PRICE - old_fee
    );
    assert_eq!(f.receipts.get_receipt(&old_id).fee, old_fee);

    let provider_before = f.token.balance(&f.provider);
    f.voucher.settle(&new_id);
    let new_fee = CONSULT_PRICE * 500 / 10_000;
    assert_eq!(
        f.token.balance(&f.provider),
        provider_before + CONSULT_PRICE - new_fee
    );
    assert_eq!(f.receipts.get_receipt(&new_id).fee, new_fee);
}

#[test]
fn a_voucher_written_before_the_fee_snapshot_still_decodes() {
    let f = setup();
    let id = 78u64;
    let old = crate::storage::StoredVoucherV6(
        f.funder.clone(),
        patient(&f.env),
        f.provider.clone(),
        CONSULT,
        CONSULT_PRICE,
        VoucherStatus::Attested,
        START_TIME,
        START_TIME + 30 * 24 * 60 * 60,
        START_TIME + 10,
        START_TIME + 20,
        START_TIME + 20 + DISPUTE_WINDOW,
        Some(f.attester.clone()),
        42,
        START_TIME + 25,
        7,
        crate::types::OUTCOME_TREATED,
        None,
        0,
    );
    f.env.as_contract(&f.voucher.address, || {
        f.env
            .storage()
            .persistent()
            .set(&crate::DataKey::Voucher(id), &old);
    });

    let v = f.voucher.get_voucher(&id);
    assert_eq!(v.fee_bps, crate::types::UNKNOWN_FEE_BPS);
    assert_eq!(v.updated_ledger, 42);
    assert_eq!(v.co_funder, None);
    assert_eq!(v.co_funder_share, 0);
}
