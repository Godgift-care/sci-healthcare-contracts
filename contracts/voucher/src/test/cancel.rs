//! Funder cancellation of a funded voucher (#11).

use super::*;

fn voucher_events(f: &Fixture) -> std::vec::Vec<ContractEvent> {
    f.env
        .events()
        .all()
        .filter_by_contract(&f.voucher.address)
        .events()
        .to_vec()
}

#[test]
fn funder_cancels_a_funded_voucher_and_is_refunded_exactly() {
    let f = setup();
    let funder_before = f.token.balance(&f.funder);
    let provider_before = f.token.balance(&f.provider);
    let fee_before = f.token.balance(&f.fee_account);

    let id = fund(&f);
    assert_eq!(f.token.balance(&f.funder), funder_before - CONSULT_PRICE);

    f.voucher.cancel(&f.funder, &id);

    assert_eq!(f.token.balance(&f.funder), funder_before);
    assert_eq!(f.token.balance(&f.provider), provider_before);
    assert_eq!(f.token.balance(&f.fee_account), fee_before);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Refunded);
    assert_escrow(&f, 0);
    let exposure = f.voucher.get_exposure(&f.provider);
    assert_eq!(exposure.vouchers, 0);
    assert_eq!(exposure.value, 0);
}

#[test]
fn cancellation_emits_refund_then_cancelled() {
    let f = setup();
    let id = fund(&f);
    f.voucher.cancel(&f.funder, &id);

    let events = voucher_events(&f);
    assert_eq!(
        events.len(),
        2,
        "want voucher_refunded then voucher_cancelled"
    );
    let refunded = &events[0];
    let cancelled = &events[1];
    assert_name_and_topic(refunded, "voucher_refunded");
    assert_name_and_topic(cancelled, "voucher_cancelled");
    assert_eq!(field_u64(cancelled, "voucher_id"), id);
    assert_eq!(field_i128(cancelled, "amount"), CONSULT_PRICE);
    assert_eq!(field_names(cancelled), ["amount", "voucher_id"]);
    // The funder is the topic; it is not repeated in the data map.
    assert_eq!(
        field_names(refunded),
        ["amount", "service_code", "voucher_id"]
    );
}

#[test]
fn only_the_funder_can_cancel() {
    let f = setup();
    let id = fund(&f);
    let funder_before = f.token.balance(&f.funder);

    let err = f
        .voucher
        .try_cancel(&f.attester, &id)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);
    let err = f
        .voucher
        .try_cancel(&f.provider, &id)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);

    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Funded);
    assert_eq!(f.token.balance(&f.funder), funder_before);
    assert_escrow(&f, CONSULT_PRICE);
}

#[test]
fn cannot_cancel_after_the_clinic_claimed() {
    let f = setup();
    let id = fund(&f);
    f.voucher.claim(&f.provider, &id);

    let err = f.voucher.try_cancel(&f.funder, &id).err().unwrap().unwrap();
    assert_eq!(err, VoucherError::InvalidStatus);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Claimed);
    assert_escrow(&f, CONSULT_PRICE);
}

#[test]
fn cannot_cancel_twice() {
    let f = setup();
    let id = fund(&f);
    f.voucher.cancel(&f.funder, &id);
    let balance = f.token.balance(&f.funder);

    let err = f.voucher.try_cancel(&f.funder, &id).err().unwrap().unwrap();
    assert_eq!(err, VoucherError::InvalidStatus);
    assert_eq!(f.token.balance(&f.funder), balance);
    assert_escrow(&f, 0);
}

#[test]
fn cancel_returns_a_co_funders_share_to_the_co_funder() {
    let f = setup();
    let id = fund(&f);
    let co_funder = Address::generate(&f.env);
    // Within the 20% overpayment ceiling on the listed price.
    let top_up = CONSULT_PRICE / 20;
    f.token.transfer(&f.funder, &co_funder, &top_up);
    f.voucher.add_co_funder(&co_funder, &id, &top_up);

    let funder_before = f.token.balance(&f.funder);
    let co_before = f.token.balance(&co_funder);
    f.voucher.cancel(&f.funder, &id);

    assert_eq!(f.token.balance(&f.funder), funder_before + CONSULT_PRICE);
    assert_eq!(f.token.balance(&co_funder), co_before + top_up);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Refunded);
    assert_escrow(&f, 0);
}

#[test]
fn cancelling_a_voucher_that_does_not_exist_is_not_found() {
    let f = setup();
    let err = f
        .voucher
        .try_cancel(&f.funder, &999u64)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::VoucherNotFound);
}
