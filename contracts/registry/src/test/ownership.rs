//! Two-step provider ownership transfer and the old-address alias.

use super::*;

fn register_with_services(f: &Fixture, provider: &Address) -> (u32, u32) {
    let first = 101u32;
    let second = 202u32;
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
    f.client.upsert_service(
        provider,
        &first,
        &String::from_str(&f.env, "Consult"),
        &PRICE,
        &None,
    );
    f.client.upsert_service(
        provider,
        &second,
        &String::from_str(&f.env, "Lab test"),
        &(PRICE / 2),
        &None,
    );
    (first, second)
}

/// Whether a raw service entry exists at an address, bypassing alias
/// resolution so a test can prove the old entry was removed.
fn service_entry_exists(f: &Fixture, provider: &Address, code: u32) -> bool {
    f.env.as_contract(&f.client.address, || {
        f.env
            .storage()
            .persistent()
            .has(&DataKey::Service(provider.clone(), code))
    })
}

fn provider_entry_exists(f: &Fixture, provider: &Address) -> bool {
    f.env.as_contract(&f.client.address, || {
        f.env
            .storage()
            .persistent()
            .has(&DataKey::Provider(provider.clone()))
    })
}

#[test]
fn ownership_transfer_moves_the_provider_services_and_status() {
    let f = setup();
    let old_owner = Address::generate(&f.env);
    let new_owner = Address::generate(&f.env);
    let (first, second) = register_with_services(&f, &old_owner);
    f.client.set_capacity(&old_owner, &7);
    let evidence = BytesN::from_array(&f.env, &[0x5au8; 32]);
    f.client
        .set_verification_evidence(&f.admin, &old_owner, &evidence);
    f.client
        .set_verification_expiry(&f.admin, &old_owner, &(START + 90 * 24 * 60 * 60));

    f.client.propose_owner(&old_owner, &new_owner);
    f.client.accept_owner(&new_owner);

    let moved = f.client.get_provider(&new_owner);
    assert_eq!(moved.owner, new_owner);
    assert_eq!(moved.status, ProviderStatus::Active);
    assert_eq!(moved.name, String::from_str(&f.env, "Ikeja General Clinic"));
    assert_eq!(moved.verification_evidence, Some(evidence));
    assert_eq!(moved.verification_expires_at, START + 90 * 24 * 60 * 60);

    // Services moved, with their prices, and the old raw entries are gone.
    assert_eq!(f.client.get_service_price(&new_owner, &first), PRICE);
    assert_eq!(f.client.get_service_price(&new_owner, &second), PRICE / 2);
    assert!(!service_entry_exists(&f, &old_owner, first));
    assert!(!service_entry_exists(&f, &old_owner, second));
    assert!(!provider_entry_exists(&f, &old_owner));

    // Capacity moved and the alias resolves the old address.
    assert_eq!(f.client.get_capacity(&new_owner), 7);
    assert_eq!(f.client.resolve_provider(&old_owner), new_owner);
    assert_eq!(f.client.get_provider(&old_owner).owner, new_owner);
    assert!(f.client.is_active_provider(&old_owner));

    // Discovery lists the current owner, not the old one.
    let providers = f.client.list_providers(&0u32, &10u32);
    let listed: std::vec::Vec<Address> = providers.iter().map(|p| p.owner).collect();
    assert!(listed.contains(&new_owner));
    assert!(!listed.contains(&old_owner));
    let in_country = f
        .client
        .providers_in(&String::from_str(&f.env, "NG"), &0u32, &10u32);
    let in_country: std::vec::Vec<Address> = in_country.iter().map(|p| p.owner).collect();
    assert_eq!(in_country, std::vec![new_owner.clone()]);

    // The old address cannot act for the clinic any more, and cannot be
    // registered again while it carries an alias.
    let err = f
        .client
        .try_set_capacity(&old_owner, &10)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotFound);
    let err = f
        .client
        .try_upsert_service(
            &old_owner,
            &first,
            &String::from_str(&f.env, "X"),
            &PRICE,
            &None,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotFound);
    let err = f
        .client
        .try_register_provider(
            &old_owner,
            &String::from_str(&f.env, "New name"),
            &String::from_str(&f.env, "NG"),
            &ProviderCategory::Clinic,
        )
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderExists);
}

#[test]
fn proposing_another_nominee_cancels_the_first() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let first = Address::generate(&f.env);
    let second = Address::generate(&f.env);
    activate(&f, &owner);

    f.client.propose_owner(&owner, &first);
    f.client.propose_owner(&owner, &second);

    let err = f.client.try_accept_owner(&first).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NoPendingOwner);

    f.client.accept_owner(&second);
    assert_eq!(f.client.get_provider(&second).owner, second);
    assert_eq!(f.client.resolve_provider(&owner), second);
}

#[test]
fn only_the_owner_can_propose() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let stranger = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    activate(&f, &owner);

    let err = f
        .client
        .try_propose_owner(&stranger, &nominee)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotFound);
}

#[test]
fn only_the_nominee_can_accept() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    let stranger = Address::generate(&f.env);
    activate(&f, &owner);

    f.client.propose_owner(&owner, &nominee);
    let err = f.client.try_accept_owner(&stranger).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NoPendingOwner);
    // The nomination survives a failed attempt.
    f.client.accept_owner(&nominee);
    assert_eq!(f.client.get_provider(&nominee).owner, nominee);
}

#[test]
fn accepting_without_a_proposal_errors() {
    let f = setup();
    let nobody = Address::generate(&f.env);
    let err = f.client.try_accept_owner(&nobody).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NoPendingOwner);
}

#[test]
fn cannot_propose_the_current_owner() {
    let f = setup();
    let owner = Address::generate(&f.env);
    activate(&f, &owner);
    let err = f
        .client
        .try_propose_owner(&owner, &owner)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::InvalidNewOwner);
}

#[test]
fn cannot_transfer_to_an_existing_provider() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let other = Address::generate(&f.env);
    activate(&f, &owner);
    activate(&f, &other);
    let err = f
        .client
        .try_propose_owner(&owner, &other)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderExists);
}

#[test]
fn retired_provider_cannot_be_transferred() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    activate(&f, &owner);
    f.client.retire(&owner, &REASON_VERIFIED);
    let err = f
        .client
        .try_propose_owner(&owner, &nominee)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::InvalidTransition);
}

#[test]
fn retiring_after_a_proposal_clears_it() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    activate(&f, &owner);
    f.client.propose_owner(&owner, &nominee);
    f.client.retire(&owner, &REASON_VERIFIED);

    let err = f.client.try_accept_owner(&nominee).err().unwrap().unwrap();
    assert_eq!(err, RegistryError::NoPendingOwner);
}

#[test]
fn service_index_follows_removals() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    let (first, second) = register_with_services(&f, &owner);
    f.client.remove_service(&owner, &second);

    f.client.propose_owner(&owner, &nominee);
    f.client.accept_owner(&nominee);

    assert_eq!(f.client.get_service_price(&nominee, &first), PRICE);
    assert_eq!(f.client.get_service_price(&nominee, &second), 0);
    let err = f
        .client
        .try_get_service(&nominee, &second)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ServiceNotFound);
}

#[test]
fn chained_transfers_resolve_to_the_latest_owner() {
    let f = setup();
    let first = Address::generate(&f.env);
    let second = Address::generate(&f.env);
    let third = Address::generate(&f.env);
    activate(&f, &first);
    f.client.upsert_service(
        &first,
        &CONSULT,
        &String::from_str(&f.env, "Consult"),
        &PRICE,
        &None,
    );

    f.client.propose_owner(&first, &second);
    f.client.accept_owner(&second);
    f.client.propose_owner(&second, &third);
    f.client.accept_owner(&third);

    assert_eq!(f.client.resolve_provider(&first), third);
    assert_eq!(f.client.resolve_provider(&second), third);
    assert_eq!(f.client.get_provider(&first).owner, third);
    assert_eq!(f.client.get_service_price(&first, &CONSULT), PRICE);
    assert_eq!(
        f.client.get_provider_country(&first),
        String::from_str(&f.env, "NG")
    );
}

#[test]
fn owner_proposed_event_snapshot() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    activate(&f, &owner);

    f.client.propose_owner(&owner, &nominee);

    let e = one_event(&f);
    assert_eq!(symbol(&topics(&e)[0]), Some("owner_proposed"));
    assert_eq!(topics(&e).len(), 2);
    assert_eq!(field_address(&f.env, &e, "new_owner"), nominee);
    assert_eq!(field_names(&e), std::vec!["new_owner"]);
}

#[test]
fn owner_changed_event_snapshot() {
    let f = setup();
    let owner = Address::generate(&f.env);
    let nominee = Address::generate(&f.env);
    activate(&f, &owner);

    f.client.propose_owner(&owner, &nominee);
    f.client.accept_owner(&nominee);

    let e = one_event(&f);
    assert_eq!(symbol(&topics(&e)[0]), Some("owner_changed"));
    assert_eq!(topics(&e).len(), 2);
    assert_eq!(field_address(&f.env, &e, "new_owner"), nominee);
    assert_eq!(field_names(&e), std::vec!["new_owner"]);
}
