//! Searchable provider specialisation tags: validation, index updates, pagination and auth.

use super::*;
use crate::{DataKey, MAX_PROVIDERS_PER_TAG, MAX_TAGS_PER_PROVIDER, MAX_TAG_LEN};
use soroban_sdk::testutils::storage::Persistent as _;

fn tag_vec(env: &Env, items: &[&str]) -> Vec<String> {
    let mut out = Vec::new(env);
    for item in items {
        out.push_back(String::from_str(env, item));
    }
    out
}

#[test]
fn provider_sets_and_reads_normalized_tags() {
    let f = setup();
    let provider = register_active_provider(&f);

    assert_eq!(f.client.get_provider_tags(&provider).len(), 0);

    let tags = tag_vec(&f.env, &["Paediatrics", "Lab-Services", "maternal_care"]);
    f.client.set_provider_tags(&provider, &tags);

    let stored = f.client.get_provider_tags(&provider);
    assert_eq!(
        stored,
        tag_vec(&f.env, &["paediatrics", "lab-services", "maternal_care"])
    );

    // Search is case-insensitive because queries use the same normalizer.
    let by_upper =
        f.client
            .providers_by_tag(&String::from_str(&f.env, "PAEDIATRICS"), &0u32, &10u32);
    assert_eq!(by_upper.len(), 1);
    assert_eq!(by_upper.get_unchecked(0).owner, provider);

    let by_mixed =
        f.client
            .providers_by_tag(&String::from_str(&f.env, "Lab-Services"), &0u32, &10u32);
    assert_eq!(by_mixed.len(), 1);
    assert_eq!(by_mixed.get_unchecked(0).owner, provider);
}

#[test]
fn provider_tag_limit_allows_five_and_rejects_six() {
    let f = setup();
    let provider = register_active_provider(&f);

    let five = tag_vec(&f.env, &["t1", "t2", "t3", "t4", "t5"]);
    assert_eq!(five.len(), MAX_TAGS_PER_PROVIDER);
    f.client.set_provider_tags(&provider, &five);
    assert_eq!(f.client.get_provider_tags(&provider).len(), 5);

    let six = tag_vec(&f.env, &["t1", "t2", "t3", "t4", "t5", "t6"]);
    let err = f
        .client
        .try_set_provider_tags(&provider, &six)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::TooManyTags);
    // Existing tags remain unchanged on error.
    assert_eq!(f.client.get_provider_tags(&provider), five);
}

#[test]
fn invalid_and_duplicate_tags_are_rejected() {
    let f = setup();
    let provider = register_active_provider(&f);

    // Exactly MAX_TAG_LEN (32) bytes succeeds.
    let exact = "a".repeat(MAX_TAG_LEN as usize);
    f.client
        .set_provider_tags(&provider, &tag_vec(&f.env, &[&exact]));
    assert_eq!(f.client.get_provider_tags(&provider).len(), 1);

    // Empty, too long (33 bytes), whitespace, punctuation, and non-ASCII fail.
    let too_long = "a".repeat((MAX_TAG_LEN + 1) as usize);
    for bad in ["", &too_long, "lab services", "ob/gyn", "café", "x!"] {
        let err = f
            .client
            .try_set_provider_tags(&provider, &tag_vec(&f.env, &[bad]))
            .err()
            .unwrap()
            .unwrap();
        assert_eq!(err, RegistryError::InvalidTag, "`{bad}` must be rejected");
    }

    // Duplicates after case-folding are rejected.
    let dup = tag_vec(&f.env, &["Paediatrics", "paediatrics"]);
    let err = f
        .client
        .try_set_provider_tags(&provider, &dup)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::DuplicateTag);

    // Invalid query tag returns an empty list cleanly.
    assert_eq!(
        f.client
            .providers_by_tag(&String::from_str(&f.env, "bad tag!"), &0u32, &10u32)
            .len(),
        0
    );
}

#[test]
fn replacing_and_clearing_tags_updates_search_index() {
    let f = setup();
    let p1 = register_active_provider(&f);
    let p2 = register_active_provider(&f);

    f.client
        .set_provider_tags(&p1, &tag_vec(&f.env, &["paediatrics", "dental"]));
    f.client
        .set_provider_tags(&p2, &tag_vec(&f.env, &["paediatrics", "lab"]));

    assert_eq!(
        f.client
            .providers_by_tag(&String::from_str(&f.env, "paediatrics"), &0u32, &10u32)
            .len(),
        2
    );

    // p1 replaces "paediatrics" with "vision" (keeping "dental").
    f.client
        .set_provider_tags(&p1, &tag_vec(&f.env, &["dental", "vision"]));

    let paed = f
        .client
        .providers_by_tag(&String::from_str(&f.env, "paediatrics"), &0u32, &10u32);
    assert_eq!(paed.len(), 1);
    assert_eq!(paed.get_unchecked(0).owner, p2);

    let dental = f
        .client
        .providers_by_tag(&String::from_str(&f.env, "dental"), &0u32, &10u32);
    assert_eq!(dental.len(), 1);
    assert_eq!(dental.get_unchecked(0).owner, p1);

    let vision = f
        .client
        .providers_by_tag(&String::from_str(&f.env, "vision"), &0u32, &10u32);
    assert_eq!(vision.len(), 1);
    assert_eq!(vision.get_unchecked(0).owner, p1);

    // Clearing p1's tags removes it from all tag indices.
    f.client.set_provider_tags(&p1, &Vec::new(&f.env));
    assert_eq!(f.client.get_provider_tags(&p1).len(), 0);
    assert_eq!(
        f.client
            .providers_by_tag(&String::from_str(&f.env, "dental"), &0u32, &10u32)
            .len(),
        0
    );
    assert_eq!(
        f.client
            .providers_by_tag(&String::from_str(&f.env, "vision"), &0u32, &10u32)
            .len(),
        0
    );
}

#[test]
fn providers_by_tag_paginates_and_filters_inactive_providers() {
    let f = setup();
    let tag = String::from_str(&f.env, "maternity");

    let mut providers = Vec::new(&f.env);
    for _ in 0..7 {
        let p = register_active_provider(&f);
        f.client
            .set_provider_tags(&p, &tag_vec(&f.env, &["maternity"]));
        providers.push_back(p);
    }

    let page1 = f.client.providers_by_tag(&tag, &0u32, &3u32);
    assert_eq!(page1.len(), 3);
    assert_eq!(page1.get_unchecked(0).owner, providers.get_unchecked(0));
    assert_eq!(page1.get_unchecked(2).owner, providers.get_unchecked(2));

    let page2 = f.client.providers_by_tag(&tag, &3u32, &3u32);
    assert_eq!(page2.len(), 3);
    assert_eq!(page2.get_unchecked(0).owner, providers.get_unchecked(3));

    let page3 = f.client.providers_by_tag(&tag, &6u32, &3u32);
    assert_eq!(page3.len(), 1);
    assert_eq!(page3.get_unchecked(0).owner, providers.get_unchecked(6));

    assert_eq!(f.client.providers_by_tag(&tag, &7u32, &10u32).len(), 0);
    assert_eq!(f.client.providers_by_tag(&tag, &0u32, &0u32).len(), 0);

    // Suspending provider[0] hides it from search results; reinstating restores it.
    let suspended = providers.get_unchecked(0);
    f.client.set_provider_status(
        &f.admin,
        &suspended,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );
    let active_only = f.client.providers_by_tag(&tag, &0u32, &10u32);
    assert_eq!(active_only.len(), 6);

    f.client.set_provider_status(
        &f.admin,
        &suspended,
        &ProviderStatus::Active,
        &REASON_VERIFIED,
    );
    assert_eq!(f.client.providers_by_tag(&tag, &0u32, &10u32).len(), 7);
}

#[test]
fn unauthorized_unknown_or_inactive_provider_cannot_set_tags() {
    let f = setup();
    let active = register_active_provider(&f);
    let tags = tag_vec(&f.env, &["lab"]);

    // Unsigned call fails.
    f.env.mock_auths(&[]);
    assert!(f.client.try_set_provider_tags(&active, &tags).is_err());
    f.env.mock_all_auths();

    // Unknown provider fails with ProviderNotFound.
    let unknown = Address::generate(&f.env);
    let err = f
        .client
        .try_set_provider_tags(&unknown, &tags)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotFound);

    // Pending provider fails with ProviderNotActive.
    let pending = Address::generate(&f.env);
    f.client.register_provider(
        &pending,
        &String::from_str(&f.env, "Pending Clinic"),
        &String::from_str(&f.env, "NG"),
        &ProviderCategory::Clinic,
    );
    let err = f
        .client
        .try_set_provider_tags(&pending, &tags)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotActive);

    // Retired provider fails with ProviderNotActive.
    f.client.retire(&active, &REASON_CLOSED);
    let err = f
        .client
        .try_set_provider_tags(&active, &tags)
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::ProviderNotActive);
}

#[test]
fn tags_survive_other_provider_updates_and_leave_provider_layout_unchanged() {
    let f = setup();
    let provider = register_active_provider(&f);
    let tags = tag_vec(&f.env, &["imaging", "dental"]);
    f.client.set_provider_tags(&provider, &tags);

    let before_provider = f.client.get_provider(&provider);
    f.client.update_provider(
        &provider,
        &String::from_str(&f.env, "Updated Clinic"),
        &String::from_str(&f.env, "KE"),
    );
    f.client
        .update_provider_category(&provider, &ProviderCategory::Laboratory);
    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Suspended,
        &REASON_SUSPENDED_WHILE_TESTING,
    );
    f.client.set_provider_status(
        &f.admin,
        &provider,
        &ProviderStatus::Active,
        &REASON_VERIFIED,
    );

    assert_eq!(f.client.get_provider_tags(&provider), tags);
    let after_provider = f.client.get_provider(&provider);
    assert_eq!(after_provider.owner, before_provider.owner);
    assert_eq!(after_provider.category, ProviderCategory::Laboratory);
    assert_eq!(after_provider.country, String::from_str(&f.env, "KE"));
    assert_eq!(
        f.client
            .providers_by_tag(&String::from_str(&f.env, "imaging"), &0u32, &10u32)
            .len(),
        1
    );
}

#[test]
fn tag_capacity_cap_is_enforced() {
    let f = setup();
    let provider = register_active_provider(&f);
    let tag = String::from_str(&f.env, "general");

    let contract = f.client.address.clone();
    f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .set(&DataKey::TagCount(tag.clone()), &MAX_PROVIDERS_PER_TAG);
    });

    let err = f
        .client
        .try_set_provider_tags(&provider, &tag_vec(&f.env, &["general"]))
        .err()
        .unwrap()
        .unwrap();
    assert_eq!(err, RegistryError::TagCapacityReached);
}

#[test]
fn tag_storage_entries_extend_ttl_on_read() {
    let f = setup();
    let provider = register_active_provider(&f);
    let tag = String::from_str(&f.env, "paediatrics");
    f.client
        .set_provider_tags(&provider, &tag_vec(&f.env, &["paediatrics"]));

    advance_days(&f, 61);
    assert_eq!(f.client.get_provider_tags(&provider).len(), 1);
    assert_eq!(f.client.providers_by_tag(&tag, &0u32, &10u32).len(), 1);

    let contract = f.client.address.clone();
    let tags_ttl = f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .get_ttl(&DataKey::ProviderTags(provider.clone()))
    });
    let count_ttl = f.env.as_contract(&contract, || {
        f.env
            .storage()
            .persistent()
            .get_ttl(&DataKey::TagCount(tag.clone()))
    });
    assert_eq!(tags_ttl, NINETY_DAYS);
    assert_eq!(count_ttl, NINETY_DAYS);
}
