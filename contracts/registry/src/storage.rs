use sci_common as common;
use soroban_sdk::{Address, Env, String, Vec};

use crate::types::{
    AttesterStats, DataKey, Provider, ProviderRating, ProviderStatus, ProviderVerificationStats,
    RegistrationDepositConfig, RegistryError, ServiceItem,
};

/// Most alias hops `resolve_provider_alias` follows before giving up.
///
/// Every transfer appends one hop to a chain, so a long chain means a clinic
/// moved repeatedly. The bound keeps a corrupted or hostile alias chain from
/// making a read unbounded; eight transfers is far more than a clinic needs.
pub const MAX_ALIAS_HOPS: u32 = 8;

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
/// When `addr` left `Active`, if it has not been reactivated since.
pub(crate) fn read_deactivated_at(env: &Env, addr: &Address) -> Option<u64> {
    let key = DataKey::DeactivatedAt(addr.clone());
    let value: Option<u64> = env.storage().persistent().get(&key);
    if value.is_some() {
        common::extend_persistent(env, &key);
    }
    value
}

pub(crate) fn write_deactivated_at(env: &Env, addr: &Address, at: u64) {
    let key = DataKey::DeactivatedAt(addr.clone());
    env.storage().persistent().set(&key, &at);
    common::extend_persistent(env, &key);
}

pub(crate) fn clear_deactivated_at(env: &Env, addr: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::DeactivatedAt(addr.clone()));
}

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

/// A clinic's declared capacity for one service; 0 (unlimited) when never set.
pub(crate) fn read_service_capacity(env: &Env, addr: &Address, code: u32) -> u32 {
    let key = DataKey::ServiceCapacity(addr.clone(), code);
    match env.storage().persistent().get(&key) {
        Some(capacity) => {
            common::extend_persistent(env, &key);
            capacity
        }
        None => 0,
    }
}

pub(crate) fn write_service_capacity(env: &Env, addr: &Address, code: u32, capacity: u32) {
    let key = DataKey::ServiceCapacity(addr.clone(), code);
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

/// A provider's aggregated rating; zero total and count when unrated.
pub(crate) fn read_provider_rating(env: &Env, provider: &Address) -> ProviderRating {
    let key = DataKey::ProviderRating(provider.clone());
    match env.storage().persistent().get(&key) {
        Some(rating) => {
            common::extend_persistent(env, &key);
            rating
        }
        None => ProviderRating::default(),
    }
}

pub(crate) fn write_provider_rating(env: &Env, provider: &Address, rating: &ProviderRating) {
    let key = DataKey::ProviderRating(provider.clone());
    env.storage().persistent().set(&key, rating);
    common::extend_persistent(env, &key);
}

pub(crate) fn write_attester_stats(env: &Env, attester: &Address, stats: &AttesterStats) {
    let key = DataKey::AttesterStats(attester.clone());
    env.storage().persistent().set(&key, stats);
    common::extend_persistent(env, &key);
}

/// A provider's ISO 3166-2 subdivision code, e.g. `"LA"` for Lagos in
/// `"NG-LA"`. `None` when the provider has not declared one.
///
/// Kept under its own key rather than in `Provider`, so providers registered
/// before regions existed keep decoding: this entry is simply absent.
pub(crate) fn read_provider_region(env: &Env, addr: &Address) -> Option<String> {
    let key = DataKey::ProviderRegion(addr.clone());
    match env.storage().persistent().get::<_, String>(&key) {
        Some(region) => {
            common::extend_persistent(env, &key);
            Some(region)
        }
        None => None,
    }
}

pub(crate) fn write_provider_region(env: &Env, addr: &Address, region: &String) {
    let key = DataKey::ProviderRegion(addr.clone());
    env.storage().persistent().set(&key, region);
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

// ----- provider ownership transfer -----

/// Removes a provider record. Used only after its entries have moved to the
/// new owner; reads of the old address still resolve through the alias.
pub(crate) fn remove_provider(env: &Env, addr: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::Provider(addr.clone()));
}

/// Whether `addr` is an old owner address that already resolved to another.
pub(crate) fn has_provider_alias(env: &Env, addr: &Address) -> bool {
    env.storage()
        .persistent()
        .has(&DataKey::ProviderAlias(addr.clone()))
}

/// Alias written when `addr` transferred its provider record away.
pub(crate) fn read_provider_alias(env: &Env, addr: &Address) -> Option<Address> {
    let key = DataKey::ProviderAlias(addr.clone());
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(next) => {
            common::extend_persistent(env, &key);
            Some(next)
        }
        None => None,
    }
}

pub(crate) fn write_provider_alias(env: &Env, addr: &Address, new_owner: &Address) {
    let key = DataKey::ProviderAlias(addr.clone());
    env.storage().persistent().set(&key, new_owner);
    common::extend_persistent(env, &key);
}

/// Follows the alias chain from `addr` to the address that owns the provider
/// today, stopping after `MAX_ALIAS_HOPS`.
///
/// Returns `addr` itself when it has no alias, so callers can use the result
/// unconditionally.
pub(crate) fn resolve_provider_alias(env: &Env, addr: &Address) -> Address {
    let mut current = addr.clone();
    for _ in 0..MAX_ALIAS_HOPS {
        match read_provider_alias(env, &current) {
            Some(next) if next != current => current = next,
            _ => return current,
        }
    }
    current
}

/// Reads a provider record, following the owner alias when `addr` is an old
/// owner address. The alias is only consulted after the direct read misses,
/// so the common path costs one entry read.
pub(crate) fn read_provider_resolved(env: &Env, addr: &Address) -> Result<Provider, RegistryError> {
    match read_provider(env, addr) {
        Ok(provider) => Ok(provider),
        Err(error) => {
            let resolved = resolve_provider_alias(env, addr);
            if resolved == *addr {
                Err(error)
            } else {
                read_provider(env, &resolved)
            }
        }
    }
}

/// Reads a service, following the owner alias when `addr` is an old owner
/// address. The alias is only consulted after the direct read misses.
pub(crate) fn read_service_resolved(
    env: &Env,
    addr: &Address,
    code: u32,
) -> Result<ServiceItem, RegistryError> {
    match read_service(env, addr, code) {
        Ok(item) => Ok(item),
        Err(error) => {
            let resolved = resolve_provider_alias(env, addr);
            if resolved == *addr {
                Err(error)
            } else {
                read_service(env, &resolved, code)
            }
        }
    }
}

/// The current owner that nominated `new_owner`; `None` when nothing is
/// pending.
pub(crate) fn read_pending_owner_of(env: &Env, new_owner: &Address) -> Option<Address> {
    let key = DataKey::PendingOwnerOf(new_owner.clone());
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(owner) => {
            common::extend_persistent(env, &key);
            Some(owner)
        }
        None => None,
    }
}

pub(crate) fn write_pending_owner_of(env: &Env, new_owner: &Address, owner: &Address) {
    let key = DataKey::PendingOwnerOf(new_owner.clone());
    env.storage().persistent().set(&key, owner);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_pending_owner_of(env: &Env, new_owner: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::PendingOwnerOf(new_owner.clone()));
}

/// The nominee the provider at `owner` proposed; `None` when nothing is
/// pending.
pub(crate) fn read_pending_owner(env: &Env, owner: &Address) -> Option<Address> {
    let key = DataKey::PendingOwner(owner.clone());
    match env.storage().persistent().get::<_, Address>(&key) {
        Some(new_owner) => {
            common::extend_persistent(env, &key);
            Some(new_owner)
        }
        None => None,
    }
}

pub(crate) fn write_pending_owner(env: &Env, owner: &Address, new_owner: &Address) {
    let key = DataKey::PendingOwner(owner.clone());
    env.storage().persistent().set(&key, new_owner);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_pending_owner(env: &Env, owner: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::PendingOwner(owner.clone()));
}

/// The service codes a provider lists, or an empty vec when it never listed
/// one. Kept beside the service entries so `accept_owner` can move them all.
pub(crate) fn read_service_codes(env: &Env, addr: &Address) -> Vec<u32> {
    let key = DataKey::ServiceCodes(addr.clone());
    match env.storage().persistent().get::<_, Vec<u32>>(&key) {
        Some(codes) => {
            common::extend_persistent(env, &key);
            codes
        }
        None => Vec::new(env),
    }
}

pub(crate) fn write_service_codes(env: &Env, addr: &Address, codes: &Vec<u32>) {
    let key = DataKey::ServiceCodes(addr.clone());
    env.storage().persistent().set(&key, codes);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_service_codes(env: &Env, addr: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::ServiceCodes(addr.clone()));
}

/// Adds `code` to the provider's service index unless it is already there.
pub(crate) fn add_service_code(env: &Env, addr: &Address, code: u32) {
    let mut codes = read_service_codes(env, addr);
    if codes.contains(code) {
        return;
    }
    codes.push_back(code);
    write_service_codes(env, addr, &codes);
}

/// Removes `code` from the provider's service index, if present.
pub(crate) fn remove_service_code(env: &Env, addr: &Address, code: u32) {
    let codes = read_service_codes(env, addr);
    let mut kept = Vec::new(env);
    let mut removed = false;
    for existing in codes.iter() {
        if existing == code {
            removed = true;
        } else {
            kept.push_back(existing);
        }
    }
    if removed {
        write_service_codes(env, addr, &kept);
    }
}

/// Removes a provider's declared capacity after it moved to a new owner.
pub(crate) fn remove_capacity(env: &Env, addr: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::Capacity(addr.clone()));
}

/// Registration deposit terms held for `addr`, if any.
pub(crate) fn read_registration_deposit(
    env: &Env,
    addr: &Address,
) -> Option<RegistrationDepositConfig> {
    let key = DataKey::RegistrationDeposit(addr.clone());
    match env
        .storage()
        .persistent()
        .get::<_, RegistrationDepositConfig>(&key)
    {
        Some(deposit) => {
            common::extend_persistent(env, &key);
            Some(deposit)
        }
        None => None,
    }
}

pub(crate) fn write_registration_deposit(
    env: &Env,
    addr: &Address,
    deposit: &RegistrationDepositConfig,
) {
    let key = DataKey::RegistrationDeposit(addr.clone());
    env.storage().persistent().set(&key, deposit);
    common::extend_persistent(env, &key);
}

pub(crate) fn remove_registration_deposit(env: &Env, addr: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::RegistrationDeposit(addr.clone()));
}

/// Replaces `old` with `new` in the registration index, so `list_providers`
/// returns the current owner after a transfer.
pub(crate) fn replace_provider_at(env: &Env, old: &Address, new: &Address) {
    let total = read_provider_count(env);
    for index in 0..total {
        if read_provider_at(env, index).as_ref() == Some(old) {
            write_provider_at(env, index, new);
            return;
        }
    }
}

/// Replaces `old` with `new` in a country index, so `providers_in` returns
/// the current owner after a transfer.
pub(crate) fn replace_country_at(env: &Env, country: &String, old: &Address, new: &Address) {
    let total = read_country_count(env, country);
    for index in 0..total {
        if read_country_at(env, country, index).as_ref() == Some(old) {
            write_country_at(env, country, index, new);
            return;
        }
    }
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

pub(crate) fn read_verification_stats(env: &Env, provider: &Address) -> ProviderVerificationStats {
    let key = DataKey::VerificationStats(provider.clone());
    match env
        .storage()
        .persistent()
        .get::<_, ProviderVerificationStats>(&key)
    {
        Some(stats) => {
            common::extend_persistent(env, &key);
            stats
        }
        None => ProviderVerificationStats::default(),
    }
}

pub(crate) fn write_verification_stats(
    env: &Env,
    provider: &Address,
    stats: &ProviderVerificationStats,
) {
    let key = DataKey::VerificationStats(provider.clone());
    env.storage().persistent().set(&key, stats);
    common::extend_persistent(env, &key);
}
