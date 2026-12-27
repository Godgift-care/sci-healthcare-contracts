use sci_common as common;
use soroban_sdk::{Address, Env, String, Vec};

use crate::types::{AttesterStats, DataKey, Provider, ProviderStatus, RegistryError, ServiceItem};

/// Most providers one `list_providers` call may return.
///
/// Caps the response so a registry with a long list cannot make a single
/// read exceed the host's resource limits; callers page with `start`.
pub const MAX_PROVIDERS_PAGE: u32 = 50;

/// Maximum number of providers indexed under any single specialisation tag.
///
/// Bounds per-tag index growth while keeping lookups paginated by
/// `MAX_PROVIDERS_PAGE` and tag updates O(1) via `TagProviderIndex`.
pub const MAX_PROVIDERS_PER_TAG: u32 = 200;

pub(crate) fn extend_instance(env: &Env) {
    common::extend_instance(env);
}

pub(crate) fn read_admin(env: &Env) -> Result<Address, RegistryError> {
    common::read_admin(env, &DataKey::Admin).ok_or(RegistryError::NotInitialized)
}

pub(crate) fn write_admin(env: &Env, admin: &Address) {
    common::write_admin(env, &DataKey::Admin, admin);
}

pub(crate) fn has_admin(env: &Env) -> bool {
    env.storage().instance().has(&DataKey::Admin)
}

pub(crate) fn read_pending_admin(env: &Env) -> Option<Address> {
    common::read_pending_admin(env, &DataKey::PendingAdmin)
}

pub(crate) fn read_expiry_warning_window(env: &Env, default: u64) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::ExpiryWarningWindow)
        .unwrap_or(default)
}

pub(crate) fn write_expiry_warning_window(env: &Env, window: u64) {
    env.storage()
        .instance()
        .set(&DataKey::ExpiryWarningWindow, &window);
}

pub(crate) fn read_provider(env: &Env, addr: &Address) -> Result<Provider, RegistryError> {
    let key = DataKey::Provider(addr.clone());
    let provider: Provider = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(RegistryError::ProviderNotFound)?;
    common::extend_persistent(env, &key);
    Ok(provider)
}

pub(crate) fn write_provider(env: &Env, addr: &Address, provider: &Provider) {
    let key = DataKey::Provider(addr.clone());
    env.storage().persistent().set(&key, provider);
    common::extend_persistent(env, &key);
}

pub(crate) fn has_provider(env: &Env, addr: &Address) -> bool {
    env.storage()
        .persistent()
        .has(&DataKey::Provider(addr.clone()))
}

pub(crate) fn read_service(
    env: &Env,
    provider: &Address,
    code: u32,
) -> Result<ServiceItem, RegistryError> {
    let key = DataKey::Service(provider.clone(), code);
    let item: ServiceItem = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(RegistryError::ServiceNotFound)?;
    common::extend_persistent(env, &key);
    let mut item = item;
    item.apply_due_price(env.ledger().timestamp());
    Ok(item)
}

pub(crate) fn write_service(env: &Env, provider: &Address, code: u32, item: &ServiceItem) {
    let key = DataKey::Service(provider.clone(), code);
    env.storage().persistent().set(&key, item);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_service(env: &Env, provider: &Address, code: u32) {
    env.storage()
        .persistent()
        .remove(&DataKey::Service(provider.clone(), code));
}

/// Whether `addr` currently holds attester rights.
///
/// Extends the entry on every read, like providers and services, so an
/// attester who keeps confirming care never has their role archived out
/// from under them.
pub(crate) fn read_attester(env: &Env, addr: &Address) -> bool {
    let key = DataKey::Attester(addr.clone());
    match env.storage().persistent().get::<_, bool>(&key) {
        Some(enabled) => {
            common::extend_persistent(env, &key);
            enabled
        }
        None => false,
    }
}

/// A clinic's declared voucher capacity; 0 (unlimited) when never set.
pub(crate) fn read_capacity(env: &Env, addr: &Address) -> u32 {
    let key = DataKey::Capacity(addr.clone());
    match env.storage().persistent().get(&key) {
        Some(capacity) => {
            common::extend_persistent(env, &key);
            capacity
        }
        None => 0,
    }
}

pub(crate) fn write_capacity(env: &Env, addr: &Address, capacity: u32) {
    let key = DataKey::Capacity(addr.clone());
    env.storage().persistent().set(&key, &capacity);
    common::extend_persistent(env, &key);
}

pub(crate) fn write_attester(env: &Env, addr: &Address, enabled: bool) {
    let key = DataKey::Attester(addr.clone());
    env.storage().persistent().set(&key, &enabled);
    common::extend_persistent(env, &key);
}

pub(crate) fn read_voucher_contract(env: &Env) -> Option<Address> {
    env.storage().instance().get(&DataKey::VoucherContract)
}

pub(crate) fn write_voucher_contract(env: &Env, voucher: &Address) {
    env.storage()
        .instance()
        .set(&DataKey::VoucherContract, voucher);
}

/// An attester's track record; all zero when nothing has been recorded.
pub(crate) fn read_attester_stats(env: &Env, attester: &Address) -> AttesterStats {
    let key = DataKey::AttesterStats(attester.clone());
    match env.storage().persistent().get(&key) {
        Some(stats) => {
            common::extend_persistent(env, &key);
            stats
        }
        None => AttesterStats::default(),
    }
}

pub(crate) fn write_attester_stats(env: &Env, attester: &Address, stats: &AttesterStats) {
    let key = DataKey::AttesterStats(attester.clone());
    env.storage().persistent().set(&key, stats);
    common::extend_persistent(env, &key);
}

/// Whether `addr` currently holds verifier rights.
///
/// Extends the entry on every read, like providers, services and attesters, so
/// a verifier who keeps checking clinic credentials never has their role
/// archived out from under them.
pub(crate) fn read_verifier(env: &Env, addr: &Address) -> bool {
    let key = DataKey::Verifier(addr.clone());
    match env.storage().persistent().get::<_, bool>(&key) {
        Some(enabled) => {
            common::extend_persistent(env, &key);
            enabled
        }
        None => false,
    }
}

pub(crate) fn write_verifier(env: &Env, addr: &Address, enabled: bool) {
    let key = DataKey::Verifier(addr.clone());
    env.storage().persistent().set(&key, &enabled);
    common::extend_persistent(env, &key);
}

/// Total number of active attesters in the index.
pub(crate) fn read_attester_count(env: &Env) -> u32 {
    match env
        .storage()
        .persistent()
        .get::<_, u32>(&DataKey::AttesterCount)
    {
        Some(count) => {
            common::extend_persistent(env, &DataKey::AttesterCount);
            count
        }
        None => 0,
    }
}

pub(crate) fn write_attester_count(env: &Env, count: &u32) {
    env.storage()
        .persistent()
        .set(&DataKey::AttesterCount, count);
    common::extend_persistent(env, &DataKey::AttesterCount);
}

pub(crate) fn read_attester_at(env: &Env, index: u32) -> Option<Address> {
    let key = DataKey::AttesterAt(index);
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(addr) => {
            common::extend_persistent(env, &key);
            Some(addr)
        }
        None => None,
    }
}

pub(crate) fn write_attester_at(env: &Env, index: u32, addr: &Address) {
    let key = DataKey::AttesterAt(index);
    env.storage().persistent().set(&key, addr);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_attester_at(env: &Env, index: u32) {
    env.storage()
        .persistent()
        .remove(&DataKey::AttesterAt(index));
}

/// Attesters in addition order, paged by `start` and `limit`.
pub(crate) fn list_attesters(env: &Env, start: u32, limit: u32) -> Vec<Address> {
    use soroban_sdk::Vec;

    let mut out = Vec::new(env);
    let total = read_attester_count(env);
    let Some((start, end)) = common::page_bounds(start, limit, total, MAX_PROVIDERS_PAGE) else {
        return out;
    };

    for index in start..end {
        if let Some(addr) = read_attester_at(env, index) {
            out.push_back(addr);
        }
    }
    out
}

/// Number of providers in a given lifecycle status.
pub(crate) fn read_status_count(env: &Env, status: ProviderStatus) -> u32 {
    let key = DataKey::StatusCount(status);
    match env.storage().persistent().get::<_, u32>(&key) {
        Some(count) => {
            common::extend_persistent(env, &key);
            count
        }
        None => 0,
    }
}

pub(crate) fn write_status_count(env: &Env, status: ProviderStatus, count: &u32) {
    let key = DataKey::StatusCount(status);
    env.storage().persistent().set(&key, count);
    common::extend_persistent(env, &key);
}

pub(crate) fn increment_status_count(env: &Env, status: ProviderStatus) {
    let count = read_status_count(env, status);
    write_status_count(env, status, &(count.saturating_add(1)));
}

pub(crate) fn decrement_status_count(env: &Env, status: ProviderStatus) {
    let count = read_status_count(env, status);
    write_status_count(env, status, &(count.saturating_sub(1)));
}

/// The address `provider` delegated to act on its behalf, if any.
pub(crate) fn read_operator(env: &Env, provider: &Address) -> Option<Address> {
    let key = DataKey::Operator(provider.clone());
    let operator: Option<Address> = env.storage().persistent().get(&key);
    if operator.is_some() {
        common::extend_persistent(env, &key);
    }
    operator
}

pub(crate) fn write_operator(env: &Env, provider: &Address, operator: &Address) {
    let key = DataKey::Operator(provider.clone());
    env.storage().persistent().set(&key, operator);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_operator(env: &Env, provider: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::Operator(provider.clone()));
}

/// Total number of registered providers.
pub(crate) fn read_provider_count(env: &Env) -> u32 {
    match env
        .storage()
        .persistent()
        .get::<_, u32>(&DataKey::ProviderCount)
    {
        Some(count) => {
            common::extend_persistent(env, &DataKey::ProviderCount);
            count
        }
        None => 0,
    }
}

/// Writes the total number of registered providers, extending its TTL.
pub(crate) fn write_provider_count(env: &Env, count: &u32) {
    env.storage()
        .persistent()
        .set(&DataKey::ProviderCount, count);
    common::extend_persistent(env, &DataKey::ProviderCount);
}

/// Number of active providers in a country.
pub(crate) fn read_country_count(env: &Env, country: &String) -> u32 {
    match env
        .storage()
        .persistent()
        .get::<_, u32>(&DataKey::CountryCount(country.clone()))
    {
        Some(count) => {
            common::extend_persistent(env, &DataKey::CountryCount(country.clone()));
            count
        }
        None => 0,
    }
}

/// Writes the number of active providers in a country, extending its TTL.
pub(crate) fn write_country_count(env: &Env, country: &String, count: &u32) {
    env.storage()
        .persistent()
        .set(&DataKey::CountryCount(country.clone()), count);
    common::extend_persistent(env, &DataKey::CountryCount(country.clone()));
}

/// Writes the provider address at `index` in registration order.
pub(crate) fn write_provider_at(env: &Env, index: u32, addr: &Address) {
    let key = DataKey::ProviderAt(index);
    env.storage().persistent().set(&key, addr);
    common::extend_persistent(env, &key);
}

/// Reads the provider address at `index`, if any.
pub(crate) fn read_provider_at(env: &Env, index: u32) -> Option<Address> {
    let key = DataKey::ProviderAt(index);
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(addr) => {
            common::extend_persistent(env, &key);
            Some(addr)
        }
        None => None,
    }
}

/// Address of the active provider at `index` in a country's list.
pub(crate) fn read_country_at(env: &Env, country: &String, index: u32) -> Option<Address> {
    let key = DataKey::CountryAt(country.clone(), index);
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(addr) => {
            common::extend_persistent(env, &key);
            Some(addr)
        }
        None => None,
    }
}

/// Writes the provider address at `index` in a country's list, extending its TTL.
pub(crate) fn write_country_at(env: &Env, country: &String, index: u32, addr: &Address) {
    let key = DataKey::CountryAt(country.clone(), index);
    env.storage().persistent().set(&key, addr);
    common::extend_persistent(env, &key);
}

/// Providers in registration order, paged by `start` and `limit`.
///
/// `limit` is capped at `MAX_PROVIDERS_PAGE` so a single read cannot exceed
/// host limits. Page by calling again with `start += returned.len()`. An
/// empty registry or a `start` beyond the end returns an empty list.
pub(crate) fn list_providers(env: &Env, start: u32, limit: u32) -> Vec<Provider> {
    use soroban_sdk::Vec;

    let mut out = Vec::new(env);
    let total = read_provider_count(env);
    let Some((start, end)) = common::page_bounds(start, limit, total, MAX_PROVIDERS_PAGE) else {
        return out;
    };

    for index in start..end {
        if let Some(addr) = read_provider_at(env, index) {
            if let Ok(provider) = read_provider(env, &addr) {
                out.push_back(provider);
            }
        }
    }
    out
}

/// Providers in a given country, paged by `start` and `limit`.
///
/// `limit` is capped at `MAX_PROVIDERS_PAGE` so a single read cannot exceed
/// host limits. Page by calling again with `start += returned.len()`. An
/// empty registry or a `start` beyond the end returns an empty list. No
/// signature is required; this is the on-chain discovery any app or auditor
/// can use instead of trusting an indexer.
pub(crate) fn list_providers_by_country(
    env: &Env,
    country: &String,
    start: u32,
    limit: u32,
) -> Vec<Provider> {
    use soroban_sdk::Vec;

    let mut out = Vec::new(env);
    let total = read_country_count(env, country);
    let Some((start, end)) = common::page_bounds(start, limit, total, MAX_PROVIDERS_PAGE) else {
        return out;
    };

    for index in start..end {
        if let Some(addr) = read_country_at(env, country, index) {
            if let Ok(provider) = read_provider(env, &addr) {
                // Only return active providers
                if provider.status == ProviderStatus::Active {
                    out.push_back(provider);
                }
            }
        }
    }
    out
}

pub(crate) fn read_provider_tags(env: &Env, addr: &Address) -> Vec<String> {
    let key = DataKey::ProviderTags(addr.clone());
    match env.storage().persistent().get::<_, Vec<String>>(&key) {
        Some(tags) => {
            common::extend_persistent(env, &key);
            tags
        }
        None => Vec::new(env),
    }
}

pub(crate) fn write_provider_tags(env: &Env, addr: &Address, tags: &Vec<String>) {
    let key = DataKey::ProviderTags(addr.clone());
    if tags.is_empty() {
        env.storage().persistent().remove(&key);
    } else {
        env.storage().persistent().set(&key, tags);
        common::extend_persistent(env, &key);
    }
}

pub(crate) fn read_tag_count(env: &Env, tag: &String) -> u32 {
    let key = DataKey::TagCount(tag.clone());
    match env.storage().persistent().get::<_, u32>(&key) {
        Some(count) => {
            common::extend_persistent(env, &key);
            count
        }
        None => 0,
    }
}

fn write_tag_count(env: &Env, tag: &String, count: u32) {
    let key = DataKey::TagCount(tag.clone());
    if count == 0 {
        env.storage().persistent().remove(&key);
    } else {
        env.storage().persistent().set(&key, &count);
        common::extend_persistent(env, &key);
    }
}

fn read_tag_provider_at(env: &Env, tag: &String, index: u32) -> Option<Address> {
    let key = DataKey::TagProviderAt(tag.clone(), index);
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(addr) => {
            common::extend_persistent(env, &key);
            Some(addr)
        }
        None => None,
    }
}

fn write_tag_provider_at(env: &Env, tag: &String, index: u32, addr: &Address) {
    let key = DataKey::TagProviderAt(tag.clone(), index);
    env.storage().persistent().set(&key, addr);
    common::extend_persistent(env, &key);
}

fn remove_tag_provider_at(env: &Env, tag: &String, index: u32) {
    env.storage()
        .persistent()
        .remove(&DataKey::TagProviderAt(tag.clone(), index));
}

fn read_tag_provider_index(env: &Env, tag: &String, addr: &Address) -> Option<u32> {
    let key = DataKey::TagProviderIndex(tag.clone(), addr.clone());
    match env.storage().persistent().get::<_, u32>(&key) {
        Some(idx) => {
            common::extend_persistent(env, &key);
            Some(idx)
        }
        None => None,
    }
}

fn write_tag_provider_index(env: &Env, tag: &String, addr: &Address, index: u32) {
    let key = DataKey::TagProviderIndex(tag.clone(), addr.clone());
    env.storage().persistent().set(&key, &index);
    common::extend_persistent(env, &key);
}

fn remove_tag_provider_index(env: &Env, tag: &String, addr: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::TagProviderIndex(tag.clone(), addr.clone()));
}

pub(crate) fn add_provider_to_tag(
    env: &Env,
    tag: &String,
    addr: &Address,
) -> Result<(), RegistryError> {
    if read_tag_provider_index(env, tag, addr).is_some() {
        return Ok(());
    }
    let count = read_tag_count(env, tag);
    if count >= MAX_PROVIDERS_PER_TAG {
        return Err(RegistryError::TagCapacityReached);
    }
    write_tag_provider_at(env, tag, count, addr);
    write_tag_provider_index(env, tag, addr, count);
    write_tag_count(env, tag, count + 1);
    Ok(())
}

pub(crate) fn remove_provider_from_tag(env: &Env, tag: &String, addr: &Address) {
    let Some(idx) = read_tag_provider_index(env, tag, addr) else {
        return;
    };
    let total = read_tag_count(env, tag);
    let last_idx = total.saturating_sub(1);
    if idx != last_idx {
        if let Some(last_addr) = read_tag_provider_at(env, tag, last_idx) {
            write_tag_provider_at(env, tag, idx, &last_addr);
            write_tag_provider_index(env, tag, &last_addr, idx);
        }
    }
    remove_tag_provider_at(env, tag, last_idx);
    remove_tag_provider_index(env, tag, addr);
    write_tag_count(env, tag, last_idx);
}

/// Active providers indexed under normalized `tag`, paged by `start` and `limit`.
pub(crate) fn list_providers_by_tag(
    env: &Env,
    tag: &String,
    start: u32,
    limit: u32,
) -> Vec<Provider> {
    let mut out = Vec::new(env);
    let total = read_tag_count(env, tag);
    let Some((start, end)) = common::page_bounds(start, limit, total, MAX_PROVIDERS_PAGE) else {
        return out;
    };

    for index in start..end {
        if let Some(addr) = read_tag_provider_at(env, tag, index) {
            if let Ok(provider) = read_provider(env, &addr) {
                if provider.status == ProviderStatus::Active {
                    out.push_back(provider);
                }
            }
        }
    }
    out
}
