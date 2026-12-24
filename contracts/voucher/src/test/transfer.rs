//! Vouchers across a two-step clinic ownership transfer (#21).

use super::*;

fn transfer_clinic(f: &Fixture) -> Address {
    let new_owner = Address::generate(&f.env);
    f.registry.propose_owner(&f.provider, &new_owner);
    f.registry.accept_owner(&new_owner);
    assert_eq!(f.registry.resolve_provider(&f.provider), new_owner);
    new_owner
}

#[test]
fn a_voucher_claimed_before_a_transfer_settles_to_the_new_owner() {
    let f = setup();
    let id = fund(&f);
    f.voucher.claim(&f.provider, &id);
    f.voucher.attest(&f.attester, &id);

    let new_owner = transfer_clinic(&f);
    advance(&f.env, DISPUTE_WINDOW + 1);

    let old_owner_before = f.token.balance(&f.provider);
    let new_owner_before = f.token.balance(&new_owner);
    f.voucher.settle(&id);

    let fee = CONSULT_PRICE * FEE_BPS as i128 / 10_000;
    assert_eq!(
        f.token.balance(&new_owner),
        new_owner_before + CONSULT_PRICE - fee
    );
    assert_eq!(f.token.balance(&f.provider), old_owner_before);
    // The receipt names the clinic that was paid, not the retired address.
    assert_eq!(f.receipts.get_receipt(&id).provider, new_owner);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Settled);
    assert_escrow(&f, 0);
}

#[test]
fn the_new_owner_claims_a_voucher_funded_to_the_old_address() {
    let f = setup();
    let id = fund(&f);
    let new_owner = transfer_clinic(&f);

    // The old address can no longer act for the clinic.
    let err = f
        .voucher
        .try_claim(&f.provider, &id)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);

    f.voucher.claim(&new_owner, &id);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Claimed);
    f.voucher.attest(&f.attester, &id);
    advance(&f.env, DISPUTE_WINDOW + 1);
    f.voucher.settle(&id);
    assert_eq!(f.receipts.get_receipt(&id).provider, new_owner);
}

#[test]
fn funding_to_the_old_address_after_a_transfer_names_the_new_owner() {
    let f = setup();
    let new_owner = transfer_clinic(&f);

    // `fund` still passes the retired address; the voucher records the
    // resolved owner so capacity, exposure and settlement follow the clinic.
    let id = fund(&f);
    assert_eq!(f.voucher.get_voucher(&id).provider, new_owner);
    assert_eq!(f.voucher.get_exposure(&new_owner).vouchers, 1);
    assert_eq!(f.voucher.get_exposure(&f.provider).vouchers, 0);

    f.voucher.claim(&new_owner, &id);
    f.voucher.attest(&f.attester, &id);
    advance(&f.env, DISPUTE_WINDOW + 1);
    f.voucher.settle(&id);
    assert_eq!(f.receipts.get_receipt(&id).provider, new_owner);
}

#[test]
fn the_old_owner_cannot_decline_but_the_new_owner_can() {
    let f = setup();
    let id = fund(&f);
    let new_owner = transfer_clinic(&f);

    let err = f
        .voucher
        .try_decline(&f.provider, &id, &7u32)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Funded);

    let funder_before = f.token.balance(&f.funder);
    f.voucher.decline(&new_owner, &id, &7u32);
    assert_eq!(f.token.balance(&f.funder), funder_before + CONSULT_PRICE);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Refunded);
}

#[test]
fn the_old_owner_cannot_release_a_claim_it_left_behind() {
    let f = setup();
    let id = fund(&f);
    f.voucher.claim(&f.provider, &id);
    let new_owner = transfer_clinic(&f);

    let err = f
        .voucher
        .try_release_claim(&f.provider, &id)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, VoucherError::NotAuthorized);

    f.voucher.release_claim(&new_owner, &id);
    assert_eq!(f.voucher.get_voucher(&id).status, VoucherStatus::Funded);
}
