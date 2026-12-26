#![no_std]

pub mod types;

use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, String, Symbol};
use types::{Provider, RegistryError};

#[cfg(test)]
mod test;

use sci_common as common;
use soroban_sdk::{contract, contractimpl, token, Address, BytesN, Env, String, Vec};

pub use events::{
    AdminChanged, AdminProposed, AttestationRecorded, AttesterAdded, AttesterRemoved,
    CapacityChanged, DisputeUpheldRecorded, Initialized, ProviderCategoryChanged,
    ProviderRegistered, ProviderStatusChanged, ProviderUpdated, ServiceAvailabilityChanged,
    ServicePriceScheduled, ServiceRemoved, ServiceUpserted, Upgraded, VerificationEvidenceSet,
    VerificationExpiringSoon, VerificationExpirySet, VerifierAdded, VerifierRemoved,
    VoucherContractSet,
};
pub use types::{
    AttesterStats, Category, CategoryKey, DataKey, Provider, ProviderCategory, ProviderStatus,
    RegistrationDepositConfig, RegistryError, ServiceItem,
};

use storage::{
    extend_instance, has_admin, has_provider, list_providers_by_country, read_admin, read_attester,
    read_capacity, read_expiry_warning_window, read_pending_admin, read_provider, read_service,
    read_verifier, remove_service as storage_remove_service, write_admin, write_attester,
    write_capacity, write_expiry_warning_window, write_provider, write_service, write_verifier,
};

/// Least notice a clinic must give before a scheduled price takes effect.
/// 24 hours, so a funder who has just seen a price can still pay it.
pub const MIN_PRICE_NOTICE_SECS: u64 = 24 * 60 * 60;

/// Maximum length of a clinic/provider name in characters.
pub const MAX_NAME_LEN: u32 = 64;

/// Maximum length of a service label in characters.
pub const MAX_LABEL_LEN: u32 = 48;

/// Most providers one `list_providers` call may return.
pub use storage::MAX_PROVIDERS_PAGE;

/// A scheduled price at least this many times the current one is treated as
/// a probable typo and rejected unless the caller passes
/// `confirm_large_change = true`.
///
/// The comparison is against the price funders see today, not against a price
/// that is already scheduled. Lowering a price, or scheduling the current
/// price to call a change off, never needs the flag.
pub const MAX_PRICE_JUMP: u32 = 5;

/// Default window before `verification_expires_at` in which
/// `check_verification_expiry` warns, until the admin sets another with
/// `set_expiry_warning_window`. Seven days.
pub const DEFAULT_EXPIRY_WARNING_WINDOW_SECS: u64 = 7 * 24 * 60 * 60;

#[contract]
pub struct Registry;

#[contractimpl]
impl RegistryContract {
    pub fn register(
        env: Env,
        id: Address,
        name: String,
        metadata: String,
    ) -> Result<(), RegistryError> {
        id.require_auth();
        let key = (PROVIDER_KEY, id.clone());
        if env.storage().instance().has(&key) {
            return Err(RegistryError::AlreadyExists);
        }
        let provider = Provider {
            id,
            name,
            metadata,
            total_rating: 0,
            rating_count: 0,
        };
        write_service(&env, &provider_addr, code, &item);
        extend_instance(&env);

        ServiceUpserted {
            provider: provider_addr,
            code,
            label,
            price,
        }
        .publish(&env);
        Ok(())
    }

    /// Schedules a new price for a listed service, effective at `effective_at`.
    ///
    /// The time must be at least `MIN_PRICE_NOTICE_SECS` away, so apps can
    /// warn funders before it lands. Until then `get_service_price` keeps
    /// returning the current price; from then on it returns this one.
    /// Scheduling again replaces the earlier schedule, and scheduling the
    /// current price is how a clinic calls one off.
    ///
    /// A price of `MAX_PRICE_JUMP` times the current price or more is rejected
    /// with `LargePriceJumpNeedsConfirmation` unless `confirm_large_change`
    /// is `true`. A 5x increase is almost always a mistyped zero, and every
    /// funder that day would pay it, so the clinic has to say so explicitly.
    pub fn schedule_service_price(
        env: Env,
        provider_addr: Address,
        code: u32,
        price: i128,
        effective_at: u64,
        confirm_large_change: bool,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        if price <= 0 {
            return Err(RegistryError::InvalidPrice);
        }
        let provider = read_provider(&env, &provider_addr)?;
        if provider.status != ProviderStatus::Active {
            return Err(RegistryError::ProviderNotActive);
        }
        let mut item = read_service(&env, &provider_addr, code)?;

        // A jump of MAX_PRICE_JUMP times or more is treated as a typo until
        // the clinic acknowledges it. `checked_mul` means an overflow is also
        // a large jump rather than a panic.
        let threshold = item.price.checked_mul(MAX_PRICE_JUMP as i128);
        match threshold {
            Some(limit) if price < limit => {}
            _ if confirm_large_change => {}
            _ => return Err(RegistryError::LargePriceJumpNeedsConfirmation),
        }

        let earliest = env
            .ledger()
            .timestamp()
            .saturating_add(MIN_PRICE_NOTICE_SECS);
        if effective_at < earliest {
            return Err(RegistryError::PriceNoticeTooShort);
        }

        item.pending_price = price;
        item.effective_at = effective_at;
        write_service(&env, &provider_addr, code, &item);
        extend_instance(&env);

        ServicePriceScheduled {
            provider: provider_addr,
            code,
            price,
            effective_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Removes a service from a provider's catalog.
    ///
    /// Vouchers already funded against this code are unaffected — they
    /// carry their own agreed amount and settle normally.
    pub fn remove_service(
        env: Env,
        provider_addr: Address,
        code: u32,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        // Confirms the service exists before removing it.
        read_service(&env, &provider_addr, code)?;
        storage_remove_service(&env, &provider_addr, code);
        extend_instance(&env);

        ServiceRemoved {
            provider: provider_addr,
            code,
        }
        .publish(&env);
        Ok(())
    }

    /// Pauses or resumes a service without delisting it.
    ///
    /// While paused, `voucher` refuses to fund the service. Vouchers already
    /// funded against it are unaffected and settle normally.
    pub fn set_service_available(
        env: Env,
        provider_addr: Address,
        code: u32,
        available: bool,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        let mut item = read_service(&env, &provider_addr, code)?;
        item.available = available;
        write_service(&env, &provider_addr, code, &item);
        extend_instance(&env);

        ServiceAvailabilityChanged {
            provider: provider_addr,
            code,
            available,
        }
        .publish(&env);
        Ok(())
    }

    /// Declares how many vouchers this clinic can have outstanding (funded but
    /// not yet settled or refunded) at once. `0` means unlimited, which is
    /// also the default for a clinic that never sets it.
    ///
    /// `voucher` refuses to fund a new voucher at a clinic already at its
    /// capacity (`ProviderAtCapacity`), so funders' money is not stuck at a
    /// clinic that cannot see the patients before the vouchers expire.
    /// Lowering the capacity below the current count affects only new
    /// vouchers; outstanding ones settle or refund as normal.
    pub fn set_capacity(
        env: Env,
        provider_addr: Address,
        max_outstanding: u32,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        read_provider(&env, &provider_addr)?;
        write_capacity(&env, &provider_addr, max_outstanding);
        extend_instance(&env);

        CapacityChanged {
            provider: provider_addr,
            max_outstanding,
        }
        .publish(&env);
        Ok(())
    }

    /// Grants attester rights. Admin only.
    pub fn add_attester(env: Env, admin: Address, attester: Address) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        if !read_attester(&env, &attester) {
            write_attester(&env, &attester, true);
            let count = storage::read_attester_count(&env);
            storage::write_attester_at(&env, count, &attester);
            storage::write_attester_count(&env, &(count + 1));
        }
        extend_instance(&env);
        AttesterAdded { attester }.publish(&env);
        Ok(())
    }

    /// Revokes attester rights. Admin only.
    pub fn remove_attester(
        env: Env,
        admin: Address,
        attester: Address,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        if read_attester(&env, &attester) {
            write_attester(&env, &attester, false);
            let total = storage::read_attester_count(&env);
            let mut idx = None;
            for i in 0..total {
                if let Some(addr) = storage::read_attester_at(&env, i) {
                    if addr == attester {
                        idx = Some(i);
                        break;
                    }
                }
            }
            if let Some(i) = idx {
                let last_idx = total.saturating_sub(1);
                if i != last_idx {
                    if let Some(last_addr) = storage::read_attester_at(&env, last_idx) {
                        storage::write_attester_at(&env, i, &last_addr);
                    }
                }
                storage::remove_attester_at(&env, last_idx);
                storage::write_attester_count(&env, &(total - 1));
            }
        }
        extend_instance(&env);
        AttesterRemoved { attester }.publish(&env);
        Ok(())
    }

    /// Adds an active service category. Admin only.
    pub fn add_category(
        env: Env,
        admin: Address,
        code: u32,
        label: String,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        if label.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        let key = CategoryKey::Item(code);
        if env.storage().instance().has(&key) {
            return Err(RegistryError::CategoryExists);
        }
        env.storage().instance().set(
            &key,
            &Category {
                code,
                label,
                active: true,
            },
        );
        extend_instance(&env);
        Ok(())
    }

    /// Marks a category inactive, so new services can no longer use it. Admin only.
    pub fn deprecate_category(env: Env, admin: Address, code: u32) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        let key = CategoryKey::Item(code);
        let mut cat: Category = env
            .storage()
            .instance()
            .get(&key)
            .ok_or(RegistryError::UnknownCategory)?;
        cat.active = false;
        env.storage().instance().set(&key, &cat);
        extend_instance(&env);
        Ok(())
    }

    /// Turns category enforcement on or off. Off by default. Admin only.
    pub fn set_category_gate(env: Env, admin: Address, enabled: bool) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        env.storage().instance().set(&CategoryKey::Gate, &enabled);
        extend_instance(&env);
        Ok(())
    }

    pub fn get_category(env: Env, code: u32) -> Option<Category> {
        env.storage().instance().get(&CategoryKey::Item(code))
    }

    pub fn is_category_active(env: Env, code: u32) -> bool {
        Self::get_category(env, code).is_some_and(|c| c.active)
    }

    /// Names the voucher contract that may record attester outcomes. Admin only.
    ///
    /// Until this is set nothing is counted: `record_attestation` and
    /// `record_dispute_upheld` refuse every caller.
    pub fn set_voucher_contract(
        env: Env,
        admin: Address,
        voucher: Address,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        storage::write_voucher_contract(&env, &voucher);
        extend_instance(&env);
        VoucherContractSet { admin, voucher }.publish(&env);
        Ok(())
    }

    /// Counts an attestation. Only the voucher contract, from `attest`.
    pub fn record_attestation(
        env: Env,
        voucher: Address,
        attester: Address,
        voucher_id: u64,
    ) -> Result<(), RegistryError> {
        Self::require_voucher_contract(&env, &voucher)?;
        let mut stats = storage::read_attester_stats(&env, &attester);
        stats.attestations = stats.attestations.saturating_add(1);
        storage::write_attester_stats(&env, &attester, &stats);
        extend_instance(&env);
        AttestationRecorded {
            attester,
            voucher_id,
            attestations: stats.attestations,
        }
        .publish(&env);
        Ok(())
    }

    /// Counts a dispute upheld against an attester. Only the voucher contract,
    /// when the admin refunds the funder of an attested voucher in full.
    pub fn record_dispute_upheld(
        env: Env,
        voucher: Address,
        attester: Address,
        voucher_id: u64,
    ) -> Result<(), RegistryError> {
        Self::require_voucher_contract(&env, &voucher)?;
        let mut stats = storage::read_attester_stats(&env, &attester);
        stats.disputes_upheld = stats.disputes_upheld.saturating_add(1);
        storage::write_attester_stats(&env, &attester, &stats);
        extend_instance(&env);
        DisputeUpheldRecorded {
            attester,
            voucher_id,
            disputes_upheld: stats.disputes_upheld,
        }
        .publish(&env);
        Ok(())
    }

    /// Grants verifier rights. Admin only.
    pub fn add_verifier(env: Env, admin: Address, verifier: Address) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        write_verifier(&env, &verifier, true);
        extend_instance(&env);
        VerifierAdded { verifier }.publish(&env);
        Ok(())
    }

    /// Revokes verifier rights. Admin only.
    pub fn remove_verifier(
        env: Env,
        admin: Address,
        verifier: Address,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        write_verifier(&env, &verifier, false);
        extend_instance(&env);
        VerifierRemoved { verifier }.publish(&env);
        Ok(())
    }

    /// Nominates a new admin. Takes effect only once they accept.
    ///
    /// Two steps so a typo in the new address cannot permanently strand
    /// provider verification. Proposing again replaces the earlier nominee.
    pub fn propose_admin(
        env: Env,
        admin: Address,
        new_admin: Address,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        common::propose_admin(&env, &DataKey::PendingAdmin, &new_admin);
        AdminProposed {
            admin,
            pending_admin: new_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// The nominated address accepts and becomes admin.
    pub fn accept_admin(env: Env, new_admin: Address) -> Result<(), RegistryError> {
        let new_admin = common::take_pending_admin(&env, &DataKey::PendingAdmin, &new_admin)?;
        write_admin(&env, &new_admin);
        AdminChanged { new_admin }.publish(&env);
        Ok(())
    }

    // ----- views -----

    pub fn get_admin(env: Env) -> Result<Address, RegistryError> {
        read_admin(&env)
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        read_pending_admin(&env)
    }

    pub fn get_provider(env: Env, provider_addr: Address) -> Result<Provider, RegistryError> {
        read_provider(&env, &provider_addr)
    }

    /// Providers in registration order, paged by `start` and `limit`.
    ///
    /// `start` is the index of the first provider to return; `limit` is capped
    /// at `MAX_PROVIDERS_PAGE` so one read cannot exceed host limits. Page by
    /// calling again with `start += returned.len()`. An empty registry or a
    /// `start` beyond the end returns an empty list. No signature is required;
    /// this is the on-chain discovery any app or auditor can use instead of
    /// trusting an indexer.
    pub fn list_providers(env: Env, start: u32, limit: u32) -> Vec<Provider> {
        storage::list_providers(&env, start, limit)
    }

    /// Returns provider counts by lifecycle status: `(pending, active, suspended)`.
    pub fn provider_counts(env: Env) -> (u32, u32, u32) {
        (
            storage::read_status_count(&env, ProviderStatus::Pending),
            storage::read_status_count(&env, ProviderStatus::Active),
            storage::read_status_count(&env, ProviderStatus::Suspended),
        )
    }

    /// The check `voucher` relies on before escrowing any funds.
    pub fn is_active_provider(env: Env, provider_addr: Address) -> bool {
        match read_provider(&env, &provider_addr) {
            Ok(p) => p.status == ProviderStatus::Active,
            Err(_) => false,
        }
    }

    /// The country a provider is registered in, as an ISO 3166-1 alpha-2
    /// code. Empty when the provider is not registered.
    ///
    /// The check `sponsor` relies on before matching a voucher for a clinic
    /// in one of its countries. Declared over primitives so the two
    /// contracts share no types.
    pub fn get_provider_country(env: Env, provider_addr: Address) -> String {
        match read_provider(&env, &provider_addr) {
            Ok(p) => p.country,
            Err(_) => String::from_str(&env, ""),
        }
    }

    pub fn get_service(
        env: Env,
        provider_addr: Address,
        code: u32,
    ) -> Result<ServiceItem, RegistryError> {
        read_service(&env, &provider_addr, code)
    }

    /// Returns the subset of `codes` that this provider actively bills for.
    ///
    /// Batched so a client can price a whole catalog in one RPC round trip
    /// instead of one call per service.
    pub fn get_services(env: Env, provider_addr: Address, codes: Vec<u32>) -> Vec<ServiceItem> {
        let mut out = Vec::new(&env);
        for code in codes.iter() {
            if let Ok(item) = read_service(&env, &provider_addr, code) {
                if item.active {
                    out.push_back(item);
                }
            }
        }
        out
    }

    /// Price for a provider's service, or 0 if absent or inactive.
    ///
    /// A scheduled price is returned from its `effective_at` onwards.
    ///
    /// A paused service still reports its price, so `voucher` can tell
    /// "not offered" apart from "temporarily unavailable".
    ///
    /// Returns a primitive rather than a struct so the voucher contract can
    /// validate pricing over a cross-contract interface without having to
    /// redeclare this contract's types.
    pub fn get_service_price(env: Env, provider_addr: Address, code: u32) -> i128 {
        match read_service(&env, &provider_addr, code) {
            Ok(item) if item.active => item.price,
            _ => 0,
        }
    }

    /// The scheduled price and when it takes effect, or `(0, 0)` if no
    /// change is pending. Lets apps warn funders about an upcoming price.
    pub fn get_upcoming_price(
        env: Env,
        provider_addr: Address,
        code: u32,
    ) -> Result<(i128, u64), RegistryError> {
        let item = read_service(&env, &provider_addr, code)?;
        Ok((item.pending_price, item.effective_at))
    }

    /// Whether the service is listed, active and not paused — the second
    /// check `voucher` makes before escrowing, after the price.
    pub fn is_service_available(env: Env, provider_addr: Address, code: u32) -> bool {
        match read_service(&env, &provider_addr, code) {
            Ok(item) => item.active && item.available,
            Err(_) => false,
        }
    }

    pub fn is_attester(env: Env, addr: Address) -> bool {
        read_attester(&env, &addr)
    }

    /// An attester's track record: attestations made and disputes upheld
    /// against them. All zero for an address with no record. Kept after the
    /// attester is removed.
    pub fn attester_stats(env: Env, attester: Address) -> AttesterStats {
        storage::read_attester_stats(&env, &attester)
    }

    /// The voucher contract allowed to record attester outcomes, if set.
    pub fn get_voucher_contract(env: Env) -> Option<Address> {
        storage::read_voucher_contract(&env)
    }

    /// Attesters in addition order, paged by `start` and `limit`.
    pub fn list_attesters(env: Env, start: u32, limit: u32) -> Vec<Address> {
        storage::list_attesters(&env, start, limit)
    }

    /// Most vouchers the clinic accepts outstanding at once; `0` is
    /// unlimited. `voucher` reads this before funding.
    pub fn get_capacity(env: Env, provider_addr: Address) -> u32 {
        read_capacity(&env, &provider_addr)
    }

    /// The subset of providers in a given country, paged by `start` and `limit`.
    ///
    /// Only `Active` providers are returned. `limit` is capped at
    /// `MAX_PROVIDERS_PAGE` so one read cannot exceed host limits. Page by
    /// calling again with `start += returned.len()`. An empty registry or a
    /// `start` beyond the end returns an empty list. No signature is required;
    /// this is the on-chain discovery any app or auditor can use instead of
    /// trusting an indexer.
    pub fn providers_in(env: Env, country: String, start: u32, limit: u32) -> Vec<Provider> {
        list_providers_by_country(&env, &country, start, limit)
    }

    pub fn is_verifier(env: Env, addr: Address) -> bool {
        read_verifier(&env, &addr)
    }

    /// Storage layout version, or 0 if not yet set.
    pub fn get_storage_version(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::StorageVersion)
            .unwrap_or(0)
    }

    /// Upgrades the contract's Wasm byte-code in place. Admin only.
    pub fn upgrade(
        env: Env,
        admin: Address,
        new_wasm_hash: BytesN<32>,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        #[allow(deprecated)]
        env.deployer()
            .update_current_contract_wasm(new_wasm_hash.clone());
        extend_instance(&env);
        Upgraded { new_wasm_hash }.publish(&env);
        Ok(())
    }

    /// Migrates the contract storage layout after an upgrade. Admin only.
    pub fn migrate(env: Env, admin: Address) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        let current_version = Self::get_storage_version(env.clone());
        let new_version = current_version.saturating_add(1);
        env.storage()
            .instance()
            .set(&DataKey::StorageVersion, &new_version);
        extend_instance(&env);
        Ok(())
    }

    /// Crate version this contract was built from, e.g. `"0.2.0"`.
    ///
    /// Lets integrators and the indexer tell deployments apart without
    /// comparing wasm hashes.
    pub fn version(env: Env) -> String {
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    }

    pub fn add_rating(env: Env, id: Address, rating: u32) -> Result<Provider, RegistryError> {
        if rating == 0 || rating > 5 {
            return Err(RegistryError::InvalidRating);
        }
        let key = (PROVIDER_KEY, id);
        let mut provider: Provider = env
            .storage()
            .instance()
            .get::<CategoryKey, Category>(&CategoryKey::Item(code))
        {
            None => Err(RegistryError::UnknownCategory),
            Some(c) if !c.active => Err(RegistryError::CategoryDeprecated),
            Some(_) => Ok(()),
        }
    }

    fn token_balance(client: &token::Client, account: &Address) -> Result<i128, RegistryError> {
        match client.try_balance(account) {
            Ok(Ok(balance)) => Ok(balance),
            _ => Err(RegistryError::TokenTransferFailed),
        }
    }

    fn receive_registration_deposit(
        env: &Env,
        config: &RegistrationDepositConfig,
        owner: &Address,
    ) -> Result<(), RegistryError> {
        let client = token::Client::new(env, &config.token);
        let registry = env.current_contract_address();
        let owner_before = Self::token_balance(&client, owner)?;
        let registry_before = Self::token_balance(&client, &registry)?;
        match client.try_transfer(owner, &registry, &config.amount) {
            Ok(Ok(())) => {}
            _ => return Err(RegistryError::TokenTransferFailed),
        }
        let owner_after = Self::token_balance(&client, owner)?;
        let registry_after = Self::token_balance(&client, &registry)?;
        Self::require_exact_movement(owner_before, owner_after, -config.amount)?;
        Self::require_exact_movement(registry_before, registry_after, config.amount)
    }

    fn release_registration_deposit(
        env: &Env,
        owner: &Address,
        rejected_for_cause: bool,
    ) -> Result<(), RegistryError> {
        let key = DataKey::RegistrationDeposit(owner.clone());
        let Some(deposit) = env
            .storage()
            .persistent()
            .get::<_, RegistrationDepositConfig>(&key)
        else {
            return Ok(());
        };
        common::extend_persistent(env, &key);

        let destination = if rejected_for_cause {
            &deposit.fee_account
        } else {
            owner
        };
        let client = token::Client::new(env, &deposit.token);
        let registry = env.current_contract_address();
        let registry_before = Self::token_balance(&client, &registry)?;
        let recipient_before = Self::token_balance(&client, destination)?;
        match client.try_transfer(&registry, destination, &deposit.amount) {
            Ok(Ok(())) => {}
            _ => return Err(RegistryError::TokenTransferFailed),
        }
        let registry_after = Self::token_balance(&client, &registry)?;
        let recipient_after = Self::token_balance(&client, destination)?;
        Self::require_exact_movement(registry_before, registry_after, -deposit.amount)?;
        Self::require_exact_movement(recipient_before, recipient_after, deposit.amount)?;
        env.storage().persistent().remove(&key);
        Ok(())
    }

    fn require_exact_movement(
        before: i128,
        after: i128,
        expected: i128,
    ) -> Result<(), RegistryError> {
        match after.checked_sub(before) {
            Some(moved) if moved == expected => Ok(()),
            _ => Err(RegistryError::TokenAmountMismatch),
        }
    }

    fn require_voucher_contract(env: &Env, voucher: &Address) -> Result<(), RegistryError> {
        if storage::read_voucher_contract(env).as_ref() != Some(voucher) {
            return Err(RegistryError::NotAuthorized);
        }
        voucher.require_auth();
        Ok(())
    }

    fn require_admin(env: &Env, admin: &Address) -> Result<(), RegistryError> {
        let stored = read_admin(env)?;
        common::require_admin(&stored, admin)?;
        Ok(())
    }

    pub fn get_average_rating(env: Env, id: Address) -> Result<u32, RegistryError> {
        let provider = Self::get_provider(env, id)?;
        if provider.rating_count == 0 {
            return Ok(0);
        }
        Ok(
            ((provider.total_rating + (provider.rating_count as u64 / 2))
                / provider.rating_count as u64) as u32,
        )
    }
}
