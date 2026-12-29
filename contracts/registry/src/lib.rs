#![no_std]
// A panic aborts the whole invocation with an opaque host error. Contract
// code must return a typed error instead, so both are denied outside tests.
// Tests keep them for brevity: they are fail-fast assertions, not contract
// behaviour.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! # SCI Healthcare — Provider Registry
//!
//! Answers one question for the rest of the protocol: *who is allowed to do
//! what*. It holds verified care providers, the coarse service categories
//! each one is approved to bill for, and the set of attesters permitted to
//! confirm that care was delivered.
//!
//! No patient-identifying data is stored here, or anywhere else in this
//! protocol. Services are coarse categories, never diagnoses.

mod events;
mod storage;
mod types;

#[cfg(test)]
mod test;

use sci_common as common;
use soroban_sdk::{contract, contractimpl, token, Address, BytesN, Env, String, Vec};

pub use events::{
    AdminChanged, AdminProposed, AttestationRecorded, AttesterAdded, AttesterRemoved,
    CapacityChanged, DeactivationGraceStarted, DisputeUpheldRecorded, Initialized,
    OperatorDelegated, OperatorRevoked, OwnerChanged, OwnerProposed, ProviderCategoryChanged,
    ProviderRegionSet, ProviderRegistered, ProviderStatusChanged, ProviderTagsUpdated,
    ProviderTierChanged, ProviderUpdated, RatingRecorded, RegionChanged,
    ServiceAvailabilityChanged, ServiceCapacityChanged, ServicePriceScheduled, ServiceRemoved,
    ServiceUpserted, Upgraded, VerificationEvidenceSet, VerificationExpiringSoon,
    VerificationExpirySet, VerifierAdded, VerifierRemoved, VoucherContractSet,
};
pub use types::{
    AttesterStats, Category, CategoryKey, DataKey, Provider, ProviderCategory, ProviderOutcome,
    ProviderRating, ProviderRegistration, ProviderStatus, ProviderVerificationStats,
    ProviderVerificationTier, RegistrationDepositConfig, RegistryError, ServiceItem,
};

use storage::{
    add_service_code, clear_deactivated_at, extend_instance, has_admin, has_provider,
    has_provider_alias, list_providers_by_country, read_admin, read_attester, read_capacity,
    read_expiry_warning_window, read_pending_admin, read_pending_owner, read_pending_owner_of,
    read_provider, read_provider_resolved, read_registration_deposit, read_service,
    read_service_capacity, read_service_codes, read_service_resolved, read_verifier,
    remove_capacity, remove_pending_owner, remove_pending_owner_of, remove_provider,
    remove_registration_deposit, remove_service as storage_remove_service, remove_service_code,
    remove_service_codes, replace_country_at, replace_provider_at, resolve_provider_alias,
    write_admin, write_attester, write_capacity, write_deactivated_at, write_expiry_warning_window,
    write_pending_owner, write_pending_owner_of, write_provider, write_provider_alias,
    write_registration_deposit, write_service, write_service_capacity, write_service_codes,
    write_verifier,
};

/// Least notice a clinic must give before a scheduled price takes effect.
/// 24 hours, so a funder who has just seen a price can still pay it.
pub const MIN_PRICE_NOTICE_SECS: u64 = 24 * 60 * 60;

/// Maximum length of a clinic/provider name in characters.
pub const MAX_NAME_LEN: u32 = 64;

/// Maximum length of a service label in characters.
pub const MAX_LABEL_LEN: u32 = 48;

/// Longest `metadata_uri` a service may carry, in bytes.
pub const MAX_METADATA_URI_LEN: u32 = 256;

/// Maximum number of specialisation tags a single provider may set.
pub const MAX_TAGS_PER_PROVIDER: u32 = 5;

/// Maximum byte length of a single specialisation tag.
pub const MAX_TAG_LEN: u32 = 32;

/// Longest ISO 3166-2 subdivision code a region may carry.
pub const MAX_REGION_LEN: u32 = 12;

/// Most providers one `list_providers` call may return.
pub use storage::MAX_PROVIDERS_PAGE;

/// Maximum number of providers indexed per specialisation tag.
pub use storage::MAX_PROVIDERS_PER_TAG;

/// A scheduled price at least this many times the current one is treated as
/// a probable typo and rejected unless the caller passes
/// `confirm_large_change = true`.
///
/// The comparison is against the price funders see today, not against a price
/// that is already scheduled. Lowering a price, or scheduling the current
/// price to call a change off, never needs the flag.
pub const MAX_PRICE_JUMP: u32 = 5;

/// Most providers one `register_providers_batch` call may register.
///
/// Caps the work of a single transaction so an oversized batch cannot run
/// out of the host's resource budget halfway through.
pub const MAX_PROVIDERS_PER_BATCH: u32 = 50;

/// Default window before `verification_expires_at` in which
/// `check_verification_expiry` warns, until the admin sets another with
/// `set_expiry_warning_window`. Seven days.
pub const DEFAULT_EXPIRY_WARNING_WINDOW_SECS: u64 = 7 * 24 * 60 * 60;

/// How long a deactivated provider's existing vouchers may still be claimed
/// and settled. Seven days.
pub const DEACTIVATION_GRACE_SECS: u64 = 7 * 24 * 60 * 60;
/// Lowest provider quality score an attester may submit.
pub const MIN_PROVIDER_RATING: u32 = 1;
/// Highest provider quality score an attester may submit.
pub const MAX_PROVIDER_RATING: u32 = 5;

/// Attestations needed for the Silver verification tier.
pub const SILVER_MIN_ATTESTATIONS: u32 = 10;
/// Attestations needed for the Gold verification tier.
pub const GOLD_MIN_ATTESTATIONS: u32 = 50;
/// Largest dispute share, in basis points of all recorded outcomes, that
/// still earns Silver: 10%.
pub const SILVER_MAX_DISPUTE_BPS: u32 = 1_000;
/// Largest dispute share, in basis points of all recorded outcomes, that
/// still earns Gold: 5%.
pub const GOLD_MAX_DISPUTE_BPS: u32 = 500;

/// Feature bit: shared service-category catalogue and gate.
pub const FEATURE_SERVICE_CATEGORIES: u64 = 1 << 1;
/// Feature bit: refundable provider registration deposits.
pub const FEATURE_REGISTRATION_DEPOSIT: u64 = 1 << 2;
/// Feature bit: admin batch registration (`register_providers_batch`).
pub const FEATURE_BATCH_REGISTRATION: u64 = 1 << 3;
/// Feature bit: on-chain attester track record (`attester_stats`).
pub const FEATURE_ATTESTER_STATS: u64 = 1 << 4;
/// Feature bit: clinic voucher capacity (`set_capacity`, `get_capacity`).
pub const FEATURE_PROVIDER_CAPACITY: u64 = 1 << 5;
/// Feature bit: verifier role (`add_verifier`, `is_verifier`).
pub const FEATURE_VERIFIER_ROLE: u64 = 1 << 6;
/// Feature bit: verification expiry and warning window.
pub const FEATURE_VERIFICATION_EXPIRY: u64 = 1 << 7;
/// Feature bit: paged provider discovery (`list_providers`, `providers_in`).
pub const FEATURE_PAGED_DISCOVERY: u64 = 1 << 8;
/// Features enabled in this build, stored in instance storage as a bitfield.
pub const FEATURES: u64 = common::FEATURE_UPGRADE
    | FEATURE_SERVICE_CATEGORIES
    | FEATURE_REGISTRATION_DEPOSIT
    | FEATURE_BATCH_REGISTRATION
    | FEATURE_ATTESTER_STATS
    | FEATURE_PROVIDER_CAPACITY
    | FEATURE_VERIFIER_ROLE
    | FEATURE_VERIFICATION_EXPIRY
    | FEATURE_PAGED_DISCOVERY;

#[contract]
pub struct Registry;

#[contractimpl]
impl Registry {
    /// Sets the administrator. Callable exactly once.
    pub fn initialize(env: Env, admin: Address) -> Result<(), RegistryError> {
        if has_admin(&env) {
            return Err(RegistryError::AlreadyInitialized);
        }
        write_admin(&env, &admin);
        extend_instance(&env);
        common::write_contract_info(&env, FEATURES);
        Initialized { admin }.publish(&env);
        Ok(())
    }

    /// Sets the token, amount and rejection destination for future registrations.
    ///
    /// Existing deposits retain the terms recorded when their provider
    /// registered. An amount of zero disables deposits without changing the
    /// behavior of `register_provider`.
    pub fn set_registration_deposit(
        env: Env,
        admin: Address,
        token: Address,
        amount: i128,
        fee_account: Address,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        if amount < 0 {
            return Err(RegistryError::InvalidDepositAmount);
        }

        env.storage().instance().set(
            &DataKey::RegistrationDepositConfig,
            &RegistrationDepositConfig {
                token,
                amount,
                fee_account,
            },
        );
        extend_instance(&env);
        Ok(())
    }

    /// Reads the deposit terms for future registrations, if configured.
    pub fn registration_deposit(env: Env) -> Option<RegistrationDepositConfig> {
        extend_instance(&env);
        env.storage()
            .instance()
            .get(&DataKey::RegistrationDepositConfig)
    }

    /// Self-registers a provider in `Pending` state.
    ///
    /// Registration is permissionless; activation is not. A provider cannot
    /// receive vouchers until an admin moves it to `Active`.
    pub fn register_provider(
        env: Env,
        owner: Address,
        name: String,
        country: String,
        category: ProviderCategory,
    ) -> Result<(), RegistryError> {
        let _guard = common::enter(&env)?;
        owner.require_auth();
        Self::create_pending_provider(&env, owner, name, country, category, true)
    }

    /// Admin registers several providers in one transaction.
    ///
    /// Each entry is validated and written exactly as `register_provider`
    /// does: the provider starts `Pending`, is appended to the registration
    /// index, increments the pending count and emits `ProviderRegistered`.
    /// The admin signs once for the whole batch; the owners do not sign.
    ///
    /// Because the owners do not sign, the batch does not collect the
    /// optional registration deposit. Use `register_provider` when a deposit
    /// is configured and the provider is paying it.
    ///
    /// The whole call reverts if any entry is invalid or already registered.
    /// A batch larger than `MAX_PROVIDERS_PER_BATCH` is refused with
    /// `BatchTooLarge`. Returns the number of providers registered.
    pub fn register_providers_batch(
        env: Env,
        admin: Address,
        providers: Vec<ProviderRegistration>,
    ) -> Result<u32, RegistryError> {
        let _guard = common::enter(&env)?;
        Self::require_admin(&env, &admin)?;
        let count = providers.len();
        if count > MAX_PROVIDERS_PER_BATCH {
            return Err(RegistryError::BatchTooLarge);
        }
        for entry in providers.iter() {
            Self::create_pending_provider(
                &env,
                entry.owner.clone(),
                entry.name.clone(),
                entry.country.clone(),
                entry.category,
                false,
            )?;
        }
        Ok(count)
    }

    /// Validates and stores one pending provider. Shared by
    /// `register_provider` and `register_providers_batch`.
    fn create_pending_provider(
        env: &Env,
        owner: Address,
        name: String,
        country: String,
        category: ProviderCategory,
        collect_deposit: bool,
    ) -> Result<(), RegistryError> {
        if name.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        if name.len() > MAX_NAME_LEN {
            return Err(RegistryError::ValueTooLong);
        }
        // ISO 3166-1 alpha-2 is exactly two ASCII uppercase letters — never
        // two arbitrary characters. A lowercase "ng", a digit, two spaces or
        // a multi-byte character that happens to occupy two bytes would
        // split one country into two entries in the app and the indexer, so
        // it never enters the registry. The full ISO list is an off-chain
        // concern; the shape is not.
        let country_bytes = country.to_bytes();
        if country_bytes.len() != 2 || !country_bytes.iter().all(|byte| byte.is_ascii_uppercase()) {
            return Err(RegistryError::InvalidCountry);
        }
        // An address that handed its clinic to a new owner keeps an alias to
        // it, so it cannot register a second clinic under the old identity.
        if has_provider(env, &owner) || has_provider_alias(env, &owner) {
            return Err(RegistryError::ProviderExists);
        }

        let registered_at = env.ledger().timestamp();

        // Self-registration is permissionless, so an address that has just
        // been rejected is held off for a cooldown rather than being allowed
        // to re-register in the next ledger and spam the verifier queue.
        let cooldown_key = DataKey::RegistrationCooldown(owner.clone());
        if let Some(until) = env
            .storage()
            .temporary()
            .get::<_, u64>(&cooldown_key)
            .filter(|until| registered_at < *until)
        {
            let _ = until;
            return Err(RegistryError::RateLimitExceeded);
        }

        let deposit_config: Option<RegistrationDepositConfig> = env
            .storage()
            .instance()
            .get(&DataKey::RegistrationDepositConfig);
        if let Some(config) = deposit_config.as_ref().filter(|config| config.amount > 0) {
            if collect_deposit {
                Self::receive_registration_deposit(env, config, &owner)?;
                write_registration_deposit(env, &owner, config);
            }
        }

        let provider = Provider {
            owner: owner.clone(),
            name: name.clone(),
            country: country.clone(),
            status: ProviderStatus::Pending,
            registered_at,
            reason_code: 0,
            category,
            verification_evidence: None,
            region: None,
            verification_expires_at: 0,
            verification_warned_for: 0,
        };
        write_provider(env, &owner, &provider);
        extend_instance(env);

        // Append to the registration index so any app can enumerate clinics
        // without an indexer, in registration order.
        let count = storage::read_provider_count(env);
        storage::write_provider_at(env, count, &owner);
        storage::write_provider_count(env, &(count + 1));
        storage::increment_status_count(env, ProviderStatus::Pending);

        // `CountryCount` for this country is left unset; `read_country_count`
        // returns 0 when absent, so `providers_in` works even if the provider
        // never becomes active. The entry is created when the provider is
        // activated in `set_provider_status`.

        ProviderRegistered {
            provider: owner,
            name,
            country,
            registered_at,
            category,
        }
        .publish(env);
        Ok(())
    }

    /// Updates a clinic's name and/or country. Callable by provider owner only.
    ///
    /// An active provider that changes country moves between the per-country
    /// discovery indexes in the same call.
    pub fn update_provider(
        env: Env,
        owner: Address,
        name: String,
        country: String,
    ) -> Result<(), RegistryError> {
        Self::update_self_profile(env, owner, name, country)
    }

    /// Provider self-service profile updates (#491) with rate-limiting.
    pub fn update_self_profile(
        env: Env,
        owner: Address,
        name: String,
        country: String,
    ) -> Result<(), RegistryError> {
        let _guard = common::enter(&env)?;
        owner.require_auth();
        if name.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        if name.len() > MAX_NAME_LEN {
            return Err(RegistryError::ValueTooLong);
        }
        // Same shape rule as `register_provider`: two ASCII uppercase
        // letters, so a rename cannot split one country into two entries.
        let country_bytes = country.to_bytes();
        if country_bytes.len() != 2 || !country_bytes.iter().all(|byte| byte.is_ascii_uppercase()) {
            return Err(RegistryError::InvalidCountry);
        }

        let mut provider = read_provider(&env, &owner)?;
        let old_country = provider.country.clone();

        provider.name = name.clone();
        provider.country = country.clone();
        write_provider(&env, &owner, &provider);
        extend_instance(&env);

        if provider.status == ProviderStatus::Active && old_country != country {
            // Remove from old country index
            let total = storage::read_country_count(&env, &old_country);
            let mut idx = None;
            for i in 0..total {
                if let Some(addr) = storage::read_country_at(&env, &old_country, i) {
                    if addr == owner {
                        idx = Some(i);
                        break;
                    }
                }
            }
            if let Some(i) = idx {
                let last_idx = total.saturating_sub(1);
                if i != last_idx {
                    if let Some(last_addr) = storage::read_country_at(&env, &old_country, last_idx)
                    {
                        storage::write_country_at(&env, &old_country, i, &last_addr);
                    }
                }
                storage::write_country_count(&env, &old_country, &(total - 1));
            }

            // Add to new country index
            let new_count = storage::read_country_count(&env, &country);
            storage::write_country_at(&env, &country, new_count, &owner);
            storage::write_country_count(&env, &country, &(new_count + 1));
        }

        ProviderUpdated {
            owner,
            name,
            country,
        }
        .publish(&env);
        Ok(())
    }

    /// Declares the subdivision a provider operates in, inside its country.
    ///
    /// `region` is the ISO 3166-2 subdivision code *without* the country
    /// prefix: `"LA"` for Lagos in Nigeria (`NG-LA`), `"NAIROBI"` for the
    /// Kenyan county of Nairobi. One to six ASCII uppercase letters, digits or
    /// hyphens, not starting or ending with a hyphen. The country itself stays
    /// on `Provider.country`, so a region can never contradict it.
    ///
    /// Callable by the provider's own address, which is the anchor
    /// `register_provider` records. The region is optional: a provider that
    /// never sets one stays matchable by country, and a sponsor that targets
    /// regions treats it as ineligible rather than guessing (see
    /// `docs/developers/contracts.md`). Stored under its own key, so
    /// providers registered before regions existed keep working.
    pub fn set_provider_region(
        env: Env,
        provider_addr: Address,
        region: String,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();
        // A provider must exist before it can declare where it operates: a
        // region on an unknown address would be data nobody can attribute.
        read_provider(&env, &provider_addr)?;
        if !is_valid_region(&region) {
            return Err(RegistryError::InvalidRegion);
        }
        storage::write_provider_region(&env, &provider_addr, &region);
        extend_instance(&env);
        ProviderRegionSet {
            provider: provider_addr,
            region,
        }
        .publish(&env);
        Ok(())
    }

    /// Changes a provider's category. Callable by provider owner only.
    pub fn update_provider_category(
        env: Env,
        provider_addr: Address,
        category: ProviderCategory,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        let mut provider = read_provider(&env, &provider_addr)?;
        provider.category = category;
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);

        ProviderCategoryChanged {
            provider: provider_addr,
            category,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets up to `MAX_TAGS_PER_PROVIDER` (5) searchable specialisation tags
    /// for an active provider, replacing any previous tag list.
    ///
    /// Tags are ASCII-lowercased and restricted to `[a-z0-9_-]` with length
    /// `1..=MAX_TAG_LEN` (32 bytes). Duplicates (after normalization) are
    /// rejected with `DuplicateTag`. The reverse search index (`providers_by_tag`)
    /// is updated atomically: removed tags drop the provider via O(1) swap-and-pop,
    /// and newly added tags append it up to `MAX_PROVIDERS_PER_TAG`.
    pub fn set_provider_tags(
        env: Env,
        provider_addr: Address,
        tags: Vec<String>,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        if tags.len() > MAX_TAGS_PER_PROVIDER {
            return Err(RegistryError::TooManyTags);
        }

        let provider = read_provider(&env, &provider_addr)?;
        if provider.status != ProviderStatus::Active {
            return Err(RegistryError::ProviderNotActive);
        }

        let mut normalized = Vec::new(&env);
        for raw in tags.iter() {
            let tag = Self::normalize_tag(&env, &raw)?;
            if normalized.contains(&tag) {
                return Err(RegistryError::DuplicateTag);
            }
            normalized.push_back(tag);
        }

        let old_tags = storage::read_provider_tags(&env, &provider_addr);
        for old_tag in old_tags.iter() {
            if !normalized.contains(&old_tag) {
                storage::remove_provider_from_tag(&env, &old_tag, &provider_addr);
            }
        }
        for new_tag in normalized.iter() {
            if !old_tags.contains(&new_tag) {
                storage::add_provider_to_tag(&env, &new_tag, &provider_addr)?;
            }
        }

        storage::write_provider_tags(&env, &provider_addr, &normalized);
        extend_instance(&env);

        ProviderTagsUpdated {
            provider: provider_addr,
            tags: normalized,
        }
        .publish(&env);
        Ok(())
    }

    /// Moves a provider between lifecycle states. Admin or verifier.
    ///
    /// Only the four informative transitions are accepted — `Pending →
    /// Active`, `Pending → Suspended`, `Active → Suspended` and
    /// `Suspended → Active`. Setting the same status again, or moving a
    /// provider backwards to `Pending`, is refused with `InvalidTransition`
    /// instead of emitting an event that misleads the indexer and anyone
    /// auditing the registry's history. Entering `Retired` is likewise not
    /// the admin's call: the provider's own owner leaves with `retire`.
    ///
    /// `reason_code` is the documented reason for the change (see
    /// `docs/protocol/trust.md`); it is stored on the provider and emitted
    /// with the status, so a suspended clinic knows why and a funder can
    /// tell a fraud suspension from a paperwork one. Code `0` is reserved for
    /// "no status change yet" (written by registration) and is refused with
    /// `MissingReasonCode`, so every change — reinstating a suspended clinic
    /// included — records a real reason. Only the stored admin, signing, can
    /// call this; the check runs before anything else is read.
    ///
    /// When a provider becomes `Active`, they are added to the per-country
    /// index so `providers_in` can find them. When they become non-`Active`
    /// (e.g. `Suspended`), they are removed from the index using swap-and-pop
    /// so the index stays consistent and reads remain O(1) amortized.
    ///
    /// A pending provider's deposit is returned on activation and forwarded to
    /// the saved fee account on rejection (`Pending → Suspended`). If that
    /// transfer fails, the status change reverts and the deposit remains held.
    pub fn set_provider_status(
        env: Env,
        caller: Address,
        provider_addr: Address,
        status: ProviderStatus,
        reason_code: u32,
    ) -> Result<(), RegistryError> {
        Self::require_admin_or_verifier(&env, &caller)?;
        if reason_code == 0 {
            return Err(RegistryError::MissingReasonCode);
        }

        let mut provider = read_provider(&env, &provider_addr)?;
        if !ProviderStatus::is_transition_allowed(provider.status, status) {
            return Err(RegistryError::InvalidTransition);
        }
        let prev_status = provider.status;
        if prev_status == ProviderStatus::Pending {
            Self::release_registration_deposit(
                &env,
                &provider_addr,
                status == ProviderStatus::Suspended,
            )?;
        }
        provider.status = status;
        provider.reason_code = reason_code;
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);

        // Remember when an active provider was deactivated, so existing
        // vouchers keep their grace period, and clear it on reactivation.
        let now = env.ledger().timestamp();
        if prev_status == ProviderStatus::Active && status != ProviderStatus::Active {
            write_deactivated_at(&env, &provider_addr, now);
            DeactivationGraceStarted {
                provider: provider_addr.clone(),
                deactivated_at: now,
                grace_until: now.saturating_add(DEACTIVATION_GRACE_SECS),
            }
            .publish(&env);
        } else if status == ProviderStatus::Active {
            clear_deactivated_at(&env, &provider_addr);
        }

        // Update the per-country index when crossing the Active boundary.
        if prev_status != status {
            storage::decrement_status_count(&env, prev_status);
            storage::increment_status_count(&env, status);
            let country = &provider.country;
            match (prev_status, status) {
                // Provider just became active: add to country index.
                (_, ProviderStatus::Active) => {
                    let count = storage::read_country_count(&env, country);
                    storage::write_country_at(&env, country, count, &provider_addr);
                    storage::write_country_count(&env, country, &(count + 1));
                }
                // Provider just became non-active: remove from country index
                // using swap-and-pop.
                (ProviderStatus::Active, _) => {
                    // Find the provider's index in the country list.
                    let total = storage::read_country_count(&env, country);
                    let mut idx = None;
                    for i in 0..total {
                        if let Some(addr) = storage::read_country_at(&env, country, i) {
                            if addr == provider_addr {
                                idx = Some(i);
                                break;
                            }
                        }
                    }
                    if let Some(i) = idx {
                        // Swap with the last element and pop.
                        let last_idx = total.saturating_sub(1);
                        if i != last_idx {
                            if let Some(last_addr) =
                                storage::read_country_at(&env, country, last_idx)
                            {
                                storage::write_country_at(&env, country, i, &last_addr);
                            }
                        }
                        storage::write_country_count(&env, country, &(total - 1));
                    }
                }
                // Reactivation (Pending -> Active or Suspended -> Active) is
                // handled above; no double-add because we only act on the
                // transition from non-Active to Active.
                _ => {}
            }
        }

        ProviderStatusChanged {
            provider: provider_addr,
            status,
            reason_code,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets the verification evidence hash for a provider. Admin only.
    ///
    /// Records an on-chain hash of the verification bundle (licence,
    /// inspection report) to make provider verification auditable.
    /// Nominates an address to take over this provider. Owner signs.
    ///
    /// Two steps, like the contract admin handover: a typo in `new_owner`
    /// would otherwise hand a clinic's registration, services and
    /// verification to an address nobody controls. Proposing again replaces
    /// the earlier nominee.
    pub fn propose_owner(
        env: Env,
        owner: Address,
        new_owner: Address,
    ) -> Result<(), RegistryError> {
        owner.require_auth();

        let provider = read_provider(&env, &owner)?;
        if provider.status == ProviderStatus::Retired {
            return Err(RegistryError::InvalidTransition);
        }
        if new_owner == owner {
            return Err(RegistryError::InvalidNewOwner);
        }
        if has_provider(&env, &new_owner) || has_provider_alias(&env, &new_owner) {
            return Err(RegistryError::ProviderExists);
        }

        if let Some(previous) = read_pending_owner(&env, &owner) {
            if previous != new_owner {
                remove_pending_owner_of(&env, &previous);
            }
        }
        write_pending_owner(&env, &owner, &new_owner);
        write_pending_owner_of(&env, &new_owner, &owner);
        extend_instance(&env);

        OwnerProposed { owner, new_owner }.publish(&env);
        Ok(())
    }

    /// The nominated address accepts ownership of a provider, signing for it.
    ///
    /// Moves the provider record and every associated service entry to
    /// `new_owner`, keeps the verification status and other provider data, and
    /// removes the old provider and service entries. An alias from the old
    /// address to the new one is written so vouchers already funded to the old
    /// owner keep resolving their clinic (see `resolve_provider`).
    pub fn accept_owner(env: Env, new_owner: Address) -> Result<(), RegistryError> {
        new_owner.require_auth();

        let old_owner =
            read_pending_owner_of(&env, &new_owner).ok_or(RegistryError::NoPendingOwner)?;
        // The reverse entry alone is not enough: a later proposal to someone
        // else removes it, and a stale entry must not complete a transfer.
        if read_pending_owner(&env, &old_owner).as_ref() != Some(&new_owner) {
            return Err(RegistryError::NoPendingOwner);
        }
        if has_provider(&env, &new_owner) || has_provider_alias(&env, &new_owner) {
            return Err(RegistryError::ProviderExists);
        }
        let mut provider = read_provider(&env, &old_owner)?;
        if provider.status == ProviderStatus::Retired {
            return Err(RegistryError::InvalidTransition);
        }

        // Services: move each entry, then drop the old one. The code index is
        // what makes this a complete move rather than a best-effort copy.
        let codes = read_service_codes(&env, &old_owner);
        for code in codes.iter() {
            if let Ok(item) = read_service(&env, &old_owner, code) {
                write_service(&env, &new_owner, code, &item);
                storage_remove_service(&env, &old_owner, code);
            }
        }
        if !codes.is_empty() {
            write_service_codes(&env, &new_owner, &codes);
            remove_service_codes(&env, &old_owner);
        }

        let capacity = read_capacity(&env, &old_owner);
        if capacity > 0 {
            write_capacity(&env, &new_owner, capacity);
            remove_capacity(&env, &old_owner);
        }
        if let Some(deposit) = read_registration_deposit(&env, &old_owner) {
            write_registration_deposit(&env, &new_owner, &deposit);
            remove_registration_deposit(&env, &old_owner);
        }

        provider.owner = new_owner.clone();
        write_provider(&env, &new_owner, &provider);
        remove_provider(&env, &old_owner);

        write_provider_alias(&env, &old_owner, &new_owner);
        replace_provider_at(&env, &old_owner, &new_owner);
        if provider.status == ProviderStatus::Active {
            replace_country_at(&env, &provider.country, &old_owner, &new_owner);
        }

        remove_pending_owner(&env, &old_owner);
        remove_pending_owner_of(&env, &new_owner);
        extend_instance(&env);

        OwnerChanged {
            owner: old_owner,
            new_owner,
        }
        .publish(&env);
        Ok(())
    }

    /// The address that owns a provider today, following ownership aliases.
    ///
    /// Returns `addr` itself when it is a current owner or was never a
    /// provider. Vouchers funded before an ownership transfer store the old
    /// address; they resolve it through this view before paying or claiming.
    pub fn resolve_provider(env: Env, addr: Address) -> Address {
        if has_provider(&env, &addr) {
            return addr;
        }
        resolve_provider_alias(&env, &addr)
    }

    /// The address this provider nominated in `propose_owner`, if any.
    pub fn get_pending_owner(env: Env, owner: Address) -> Option<Address> {
        read_pending_owner(&env, &owner)
    }

    pub fn set_verification_evidence(
        env: Env,
        admin: Address,
        provider_addr: Address,
        evidence_hash: BytesN<32>,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;

        let mut provider = read_provider(&env, &provider_addr)?;
        provider.verification_evidence = Some(evidence_hash.clone());
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);

        VerificationEvidenceSet {
            provider: provider_addr,
            evidence_hash,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets, or clears with `0`, when a provider's verification lapses.
    /// Admin or verifier.
    ///
    /// Setting a new (non-zero) expiry starts a fresh warning cycle: a
    /// warning already fired for a previous expiry does not carry over, so
    /// a renewed provider gets warned again before the new date.
    pub fn set_verification_expiry(
        env: Env,
        caller: Address,
        provider_addr: Address,
        expires_at: u64,
    ) -> Result<(), RegistryError> {
        Self::require_admin_or_verifier(&env, &caller)?;

        let mut provider = read_provider(&env, &provider_addr)?;
        provider.verification_expires_at = expires_at;
        provider.verification_warned_for = 0;
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);

        VerificationExpirySet {
            provider: provider_addr,
            expires_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Sets when a provider's verification expires. Admin or verifier.
    ///
    /// Sets `verification_expires_at` to `until`. If `until` is zero, the expiry is
    /// cleared and the provider stays active indefinitely (subject to
    /// `is_active_provider` checking `verification_expires_at == 0`).
    pub fn set_provider_verification_until(
        env: Env,
        caller: Address,
        provider_addr: Address,
        until: u64,
    ) -> Result<(), RegistryError> {
        Self::require_admin_or_verifier(&env, &caller)?;

        let mut provider = read_provider(&env, &provider_addr)?;
        provider.verification_expires_at = until;
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);
        Ok(())
    }

    /// Extends or sets a provider's verification expiry. Admin or verifier.
    ///
    /// Sets `verification_expires_at` to `until`. If `until` is zero, the expiry is
    /// cleared and the provider stays active indefinitely (subject to
    /// `is_active_provider` checking `verification_expires_at == 0`).
    pub fn renew_verification(
        env: Env,
        caller: Address,
        provider_addr: Address,
        until: u64,
    ) -> Result<(), RegistryError> {
        Self::require_admin_or_verifier(&env, &caller)?;

        let mut provider = read_provider(&env, &provider_addr)?;
        provider.verification_expires_at = until;
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);
        Ok(())
    }

    /// Sets the window before `verification_expires_at` in which
    /// `check_verification_expiry` warns. Admin only.
    pub fn set_expiry_warning_window(
        env: Env,
        admin: Address,
        window: u64,
    ) -> Result<(), RegistryError> {
        Self::require_admin(&env, &admin)?;
        if window == 0 {
            return Err(RegistryError::InvalidExpiryWarningWindow);
        }
        write_expiry_warning_window(&env, window);
        extend_instance(&env);
        Ok(())
    }

    /// Permissionless: fires `VerificationExpiringSoon` once per
    /// `verification_expires_at` cycle if `now` falls inside the configured
    /// warning window before it lapses.
    ///
    /// Returns whether a warning fired on this call. Callers (off-chain
    /// schedulers, or anyone) can poll this cheaply; no harm comes from
    /// calling it early, late, or more than once a cycle.
    pub fn check_verification_expiry(
        env: Env,
        provider_addr: Address,
    ) -> Result<bool, RegistryError> {
        let mut provider = read_provider(&env, &provider_addr)?;
        let expires_at = provider.verification_expires_at;
        if expires_at == 0 {
            return Ok(false);
        }

        let now = env.ledger().timestamp();
        if now >= expires_at {
            return Ok(false);
        }
        let window = read_expiry_warning_window(&env, DEFAULT_EXPIRY_WARNING_WINDOW_SECS);
        let warn_from = expires_at.saturating_sub(window);
        if now < warn_from {
            return Ok(false);
        }
        if provider.verification_warned_for == expires_at {
            return Ok(false);
        }

        provider.verification_warned_for = expires_at;
        write_provider(&env, &provider_addr, &provider);
        extend_instance(&env);

        VerificationExpiringSoon {
            provider: provider_addr,
            expires_at,
            now,
        }
        .publish(&env);
        Ok(true)
    }

    /// Lets a provider withdraw from the registry. Its own owner only.
    ///
    /// Clinics close, and a closed clinic that stays listed keeps drawing
    /// funders' money into escrow it will never claim. `retire` sets the
    /// terminal `Retired` status: the clinic immediately stops being an
    /// active provider, so `voucher` refuses to fund it any new vouchers
    /// and an unclaimed one refunds without waiting for expiry, while a
    /// voucher claimed before the clinic retired still attests and
    /// settles as care delivered.
    ///
    /// Nothing can move a retired clinic back in, not even the admin: it
    /// must register again. Retiring an already-retired clinic is refused
    /// with `InvalidTransition`, so the lifecycle history stays free of
    /// no-op events. `reason_code` follows the same documented codes as
    /// `set_provider_status` (see `docs/protocol/trust.md`). Withdrawing while
    /// pending returns any registration deposit; a failed transfer leaves the
    /// provider pending so the deposit can be released later.
    pub fn retire(env: Env, owner: Address, reason_code: u32) -> Result<(), RegistryError> {
        owner.require_auth();

        let mut provider = read_provider(&env, &owner)?;
        if provider.status == ProviderStatus::Retired {
            return Err(RegistryError::InvalidTransition);
        }
        // A retired clinic has nothing left to transfer, so any outstanding
        // ownership nomination is cleared rather than left to fail later.
        if let Some(pending) = storage::read_pending_owner(&env, &owner) {
            storage::remove_pending_owner_of(&env, &pending);
            storage::remove_pending_owner(&env, &owner);
        }
        let prev_status = provider.status;
        if prev_status == ProviderStatus::Pending {
            Self::release_registration_deposit(&env, &owner, false)?;
        }
        provider.status = ProviderStatus::Retired;
        provider.reason_code = reason_code;
        write_provider(&env, &owner, &provider);
        extend_instance(&env);

        storage::decrement_status_count(&env, prev_status);
        storage::increment_status_count(&env, ProviderStatus::Retired);

        // Retiring an active provider starts the same deactivation grace as
        // a suspension; a provider already suspended keeps its original
        // grace window.
        if prev_status == ProviderStatus::Active {
            let now = env.ledger().timestamp();
            write_deactivated_at(&env, &owner, now);
            DeactivationGraceStarted {
                provider: owner.clone(),
                deactivated_at: now,
                grace_until: now.saturating_add(DEACTIVATION_GRACE_SECS),
            }
            .publish(&env);
        }

        ProviderStatusChanged {
            provider: owner,
            status: ProviderStatus::Retired,
            reason_code,
        }
        .publish(&env);
        Ok(())
    }

    /// Creates or updates a service the provider bills for.
    ///
    /// Only an `Active` provider may maintain a catalog, so a suspended
    /// clinic cannot quietly re-price itself back into circulation.
    ///
    /// A new service is listed at `price` straight away, and so is a lower
    /// price for an existing one. Raising an existing price is rejected with
    /// `PriceIncreaseNeedsNotice`: use `schedule_service_price`, so a funder
    /// never sees one price and finds another minutes later. A price already
    /// scheduled is left in place.
    pub fn upsert_service(
        env: Env,
        provider_addr: Address,
        code: u32,
        label: String,
        price: i128,
        metadata_uri: Option<String>,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        if price <= 0 {
            return Err(RegistryError::InvalidPrice);
        }
        if label.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        if label.len() > MAX_LABEL_LEN {
            return Err(RegistryError::ValueTooLong);
        }
        if let Some(ref uri) = metadata_uri {
            if uri.len() > MAX_METADATA_URI_LEN {
                return Err(RegistryError::MetadataUriTooLong);
            }
        }

        let provider = read_provider(&env, &provider_addr)?;
        if provider.status != ProviderStatus::Active {
            return Err(RegistryError::ProviderNotActive);
        }

        let item = match read_service(&env, &provider_addr, code) {
            Ok(existing) => {
                if price > existing.price {
                    return Err(RegistryError::PriceIncreaseNeedsNotice);
                }
                // Re-pricing or relabelling a paused service must not quietly
                // put it back on sale; only `set_service_available` does that.
                ServiceItem {
                    label: label.clone(),
                    price,
                    active: true,
                    metadata_uri: metadata_uri.clone(),
                    ..existing
                }
            }

            Err(_) => {
                Self::check_category(&env, code)?;
                // Remember the code so `accept_owner` can move every service
                // entry to a new owner without scanning storage.
                add_service_code(&env, &provider_addr, code);
                ServiceItem {
                    code,
                    label: label.clone(),
                    price,
                    active: true,
                    available: true,
                    pending_price: 0,
                    effective_at: 0,
                    metadata_uri: metadata_uri.clone(),
                }
            }
        };
        write_service(&env, &provider_addr, code, &item);
        extend_instance(&env);

        ServiceUpserted {
            provider: provider_addr,
            code,
            label,
            price,
            metadata_uri,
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
        remove_service_code(&env, &provider_addr, code);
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

    /// Declares how many vouchers this clinic can have active for one service
    /// at once. `0` means unlimited, which is also the default for a service
    /// that never sets it.
    ///
    /// A voucher becomes active when the clinic claims it and stops being
    /// active when it settles or refunds. `voucher` checks this limit at claim
    /// time, so a funder can still fund a voucher while the service is busy,
    /// but the clinic cannot take on more work than it declared it can serve.
    /// Lowering the limit below the current count affects only new claims;
    /// active vouchers settle or refund as normal.
    pub fn set_service_capacity(
        env: Env,
        provider_addr: Address,
        code: u32,
        max_active: u32,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        read_provider(&env, &provider_addr)?;
        read_service(&env, &provider_addr, code)?;
        write_service_capacity(&env, &provider_addr, code, max_active);
        extend_instance(&env);

        ServiceCapacityChanged {
            provider: provider_addr,
            code,
            max_active,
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
        if label.len() > MAX_LABEL_LEN {
            return Err(RegistryError::ValueTooLong);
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
        if !cat.active {
            return Err(RegistryError::CategoryDeprecated);
        }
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

    /// The metadata for a service category, if it was added.
    pub fn get_category(env: Env, code: u32) -> Option<Category> {
        env.storage().instance().get(&CategoryKey::Item(code))
    }

    /// Whether the category exists and is active.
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

    /// Delegates a secondary address that may claim and attest vouchers on
    /// this provider's behalf. Callable by the provider owner only.
    pub fn delegate_operator(
        env: Env,
        provider: Address,
        operator: Address,
    ) -> Result<(), RegistryError> {
        provider.require_auth();
        read_provider(&env, &provider)?;
        if operator == provider {
            return Err(RegistryError::InvalidOperator);
        }
        storage::write_operator(&env, &provider, &operator);
        extend_instance(&env);
        OperatorDelegated { provider, operator }.publish(&env);
        Ok(())
    }

    /// Alias for `delegate_operator`, matching the delegation terminology.
    pub fn set_operator(
        env: Env,
        provider: Address,
        operator: Address,
    ) -> Result<(), RegistryError> {
        Self::delegate_operator(env, provider, operator)
    }

    /// Revokes the provider's delegated operator. Callable by the provider
    /// owner only.
    pub fn revoke_operator(env: Env, provider: Address) -> Result<(), RegistryError> {
        provider.require_auth();
        read_provider(&env, &provider)?;
        storage::remove_operator(&env, &provider);
        extend_instance(&env);
        OperatorRevoked { provider }.publish(&env);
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

    /// Records one attestation or dispute outcome for a provider and
    /// recomputes its verification tier. Admin or verifier only.
    ///
    /// Tiers are earned from history, not granted directly:
    ///
    /// - `Bronze`: every registered provider starts here.
    /// - `Silver`: at least `SILVER_MIN_ATTESTATIONS` attestations and
    ///   disputes at most `SILVER_MAX_DISPUTE_BPS` of all recorded outcomes.
    /// - `Gold`: at least `GOLD_MIN_ATTESTATIONS` attestations and disputes
    ///   at most `GOLD_MAX_DISPUTE_BPS` of all recorded outcomes.
    ///
    /// A dispute can therefore demote a provider, and further attestations
    /// can earn the tier back. The registry cannot observe voucher
    /// attestations or disputes by itself — it holds no voucher address — so
    /// the admin/verifier records each outcome here; that recording step is
    /// the seam a future voucher-to-registry call would replace. Counts are
    /// checked: an overflowing counter fails with `MathOverflow` and records
    /// nothing.
    pub fn record_provider_outcome(
        env: Env,
        caller: Address,
        provider_addr: Address,
        outcome: ProviderOutcome,
    ) -> Result<ProviderVerificationStats, RegistryError> {
        Self::require_admin_or_verifier(&env, &caller)?;
        read_provider(&env, &provider_addr)?;

        let mut stats = storage::read_verification_stats(&env, &provider_addr);
        match outcome {
            ProviderOutcome::Attested => {
                stats.attestation_count = stats
                    .attestation_count
                    .checked_add(1)
                    .ok_or(RegistryError::MathOverflow)?;
            }
            ProviderOutcome::Disputed => {
                stats.dispute_count = stats
                    .dispute_count
                    .checked_add(1)
                    .ok_or(RegistryError::MathOverflow)?;
            }
        }
        stats.tier = Self::verification_tier(stats.attestation_count, stats.dispute_count);
        stats.updated_at = env.ledger().timestamp();
        storage::write_verification_stats(&env, &provider_addr, &stats);
        extend_instance(&env);

        ProviderTierChanged {
            provider: provider_addr,
            caller,
            outcome,
            attestation_count: stats.attestation_count,
            dispute_count: stats.dispute_count,
            tier: stats.tier,
        }
        .publish(&env);
        Ok(stats)
    }

    // ----- views -----

    pub fn get_admin(env: Env) -> Result<Address, RegistryError> {
        read_admin(&env)
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        read_pending_admin(&env)
    }

    pub fn get_provider(env: Env, provider_addr: Address) -> Result<Provider, RegistryError> {
        read_provider_resolved(&env, &provider_addr)
    }

    /// The ISO 3166-2 subdivision code a provider declared, or an empty
    /// string when it has not declared one.
    ///
    /// Empty rather than `Option` so the slice of this contract the sponsor
    /// desk depends on stays over primitives. Read-only; the entry is
    /// TTL-extended like every other persistent read.
    pub fn get_provider_region(env: Env, provider_addr: Address) -> String {
        match storage::read_provider_region(&env, &provider_addr) {
            Some(region) => region,
            None => String::from_str(&env, ""),
        }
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
    /// Returns false once the current ledger timestamp is past `verification_expires_at`,
    /// unless `verification_expires_at` is zero (no expiry tracked, provider stays active).
    pub fn is_active_provider(env: Env, provider_addr: Address) -> bool {
        match read_provider_resolved(&env, &provider_addr) {
            Ok(p) => {
                p.status == ProviderStatus::Active
                    && (p.verification_expires_at == 0
                        || env.ledger().timestamp() <= p.verification_expires_at)
            }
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
        match read_provider_resolved(&env, &provider_addr) {
            Ok(p) => p.country,
            Err(_) => String::from_str(&env, ""),
        }
    }

    pub fn get_service(
        env: Env,
        provider_addr: Address,
        code: u32,
    ) -> Result<ServiceItem, RegistryError> {
        read_service_resolved(&env, &provider_addr, code)
    }

    /// Returns the subset of `codes` that this provider actively bills for.
    ///
    /// Batched so a client can price a whole catalog in one RPC round trip
    /// instead of one call per service.
    pub fn get_services(env: Env, provider_addr: Address, codes: Vec<u32>) -> Vec<ServiceItem> {
        let mut out = Vec::new(&env);
        for code in codes.iter() {
            if let Ok(item) = read_service_resolved(&env, &provider_addr, code) {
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
        match read_service_resolved(&env, &provider_addr, code) {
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
        let item = read_service_resolved(&env, &provider_addr, code)?;
        Ok((item.pending_price, item.effective_at))
    }

    /// Whether the service is listed, active and not paused — the second
    /// check `voucher` makes before escrowing, after the price.
    pub fn is_service_available(env: Env, provider_addr: Address, code: u32) -> bool {
        match read_service_resolved(&env, &provider_addr, code) {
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

    /// Records a 1..=5 quality score from an attester for the provider of a
    /// voucher. Only the voucher contract, from `attest_with_rating`.
    ///
    /// Scores accumulate in `ProviderRating { total, count }`; the average is
    /// `total / count`.
    pub fn record_rating(
        env: Env,
        voucher: Address,
        attester: Address,
        provider_addr: Address,
        voucher_id: u64,
        rating: u32,
    ) -> Result<(), RegistryError> {
        Self::require_voucher_contract(&env, &voucher)?;
        if !(MIN_PROVIDER_RATING..=MAX_PROVIDER_RATING).contains(&rating) {
            return Err(RegistryError::InvalidRating);
        }
        storage::read_provider(&env, &provider_addr)?;
        let mut aggregate = storage::read_provider_rating(&env, &provider_addr);
        aggregate.total = aggregate.total.saturating_add(u64::from(rating));
        aggregate.count = aggregate.count.saturating_add(1);
        storage::write_provider_rating(&env, &provider_addr, &aggregate);
        extend_instance(&env);
        RatingRecorded {
            provider: provider_addr,
            attester,
            voucher_id,
            rating,
            total: aggregate.total,
            count: aggregate.count,
        }
        .publish(&env);
        Ok(())
    }

    /// A provider's aggregated rating: `total / count`, all zero until rated.
    pub fn provider_rating(env: Env, provider_addr: Address) -> ProviderRating {
        storage::read_provider_rating(&env, &provider_addr)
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
    /// Most active vouchers the clinic accepts for one service at once; `0`
    /// is unlimited. `voucher` reads this before a claim.
    pub fn get_service_capacity(env: Env, provider_addr: Address, code: u32) -> u32 {
        read_service_capacity(&env, &provider_addr, code)
    }

    /// The ledger time at which a deactivated provider's grace period ends,
    /// or `0` when the provider is active or was never active. Existing
    /// vouchers may still be claimed and settled while the ledger time is
    /// below this value.
    pub fn deactivation_grace_until(env: Env, provider_addr: Address) -> u64 {
        match read_provider(&env, &provider_addr) {
            Ok(p) if p.status == ProviderStatus::Active => 0,
            Ok(_) => match storage::read_deactivated_at(&env, &provider_addr) {
                Some(at) => at.saturating_add(DEACTIVATION_GRACE_SECS),
                None => 0,
            },
            Err(_) => 0,
        }
    }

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

    /// Returns the normalized specialisation tags set by `provider_addr`.
    pub fn get_provider_tags(env: Env, provider_addr: Address) -> Vec<String> {
        storage::read_provider_tags(&env, &provider_addr)
    }

    /// Returns `Active` providers matching `tag` (case-insensitive ASCII),
    /// paged by `start` and `limit` (capped at `MAX_PROVIDERS_PAGE`).
    ///
    /// Invalid or unknown tags return an empty list.
    pub fn providers_by_tag(env: Env, tag: String, start: u32, limit: u32) -> Vec<Provider> {
        let Ok(norm) = Self::normalize_tag(&env, &tag) else {
            return Vec::new(&env);
        };
        storage::list_providers_by_tag(&env, &norm, start, limit)
    }

    /// A provider's attestation/dispute history and verification tier.
    ///
    /// A registered provider with no recorded outcomes returns zero counts
    /// and `Bronze`; an unregistered address is `ProviderNotFound`, never a
    /// misleading Bronze.
    pub fn get_provider_verification_stats(
        env: Env,
        provider_addr: Address,
    ) -> Result<ProviderVerificationStats, RegistryError> {
        read_provider(&env, &provider_addr)?;
        Ok(storage::read_verification_stats(&env, &provider_addr))
    }

    /// A provider's verification tier: `Bronze`, `Silver` or `Gold`.
    pub fn get_provider_verification_tier(
        env: Env,
        provider_addr: Address,
    ) -> Result<ProviderVerificationTier, RegistryError> {
        Ok(Self::get_provider_verification_stats(env, provider_addr)?.tier)
    }

    /// Sets, or clears with `None`, a provider's coarse region.
    ///
    /// Callable by the provider's own owner only. A `Some` region must be
    /// 1–`MAX_REGION_LEN` characters from the geohash base32 alphabet
    /// (`InvalidRegion` otherwise); the shape is checked here, the off-chain
    /// app is responsible for the region being a real geohash prefix of
    /// wherever the clinic actually is.
    pub fn set_region(
        env: Env,
        owner: Address,
        region: Option<String>,
    ) -> Result<(), RegistryError> {
        owner.require_auth();

        if let Some(r) = &region {
            if !is_valid_geohash_region(r) {
                return Err(RegistryError::InvalidRegion);
            }
        }

        let mut provider = read_provider(&env, &owner)?;
        provider.region = region.clone();
        write_provider(&env, &owner, &provider);
        extend_instance(&env);

        RegionChanged {
            provider: owner,
            region: region.unwrap_or_else(|| String::from_str(&env, "")),
        }
        .publish(&env);
        Ok(())
    }

    /// A provider's region, or `None` if it never set one.
    pub fn get_region(env: Env, provider_addr: Address) -> Option<String> {
        read_provider(&env, &provider_addr).ok()?.region
    }

    /// The subset of `Active` providers in a country whose region starts
    /// with `region_prefix`, paged by `start` and `limit` over the same
    /// per-country index `providers_in` uses — so this costs the same as
    /// `providers_in` plus an in-memory filter, not a second on-chain index.
    /// A provider that never set a region never matches a non-empty prefix.
    pub fn providers_in_region(
        env: Env,
        country: String,
        region_prefix: String,
        start: u32,
        limit: u32,
    ) -> Vec<Provider> {
        let page = list_providers_by_country(&env, &country, start, limit);
        let mut out = Vec::new(&env);
        for provider in page.iter() {
            if let Some(region) = &provider.region {
                if region_has_prefix(region, &region_prefix) {
                    out.push_back(provider);
                }
            }
        }
        out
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
        common::write_contract_info(&env, FEATURES);
        Ok(())
    }

    /// The operator a provider delegated, if any.
    pub fn get_operator(env: Env, provider: Address) -> Option<Address> {
        storage::read_operator(&env, &provider)
    }

    /// Whether `operator` is the address `provider` delegated.
    pub fn is_operator(env: Env, provider: Address, operator: Address) -> bool {
        storage::read_operator(&env, &provider) == Some(operator)
    }

    /// Crate version this contract was built from, e.g. `"0.2.0"`.
    ///
    /// Lets integrators and the indexer tell deployments apart without
    /// comparing wasm hashes.
    pub fn version(env: Env) -> String {
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    }

    /// Numeric contract version and the bitfield of enabled features.
    ///
    /// Written to instance storage when the registry is initialised and
    /// refreshed by `migrate`. External tools and the indexer read it to see
    /// which build and optional features a deployment runs. No signature is
    /// required.
    pub fn contract_info(env: Env) -> common::ContractInfo {
        common::read_contract_info(&env, FEATURES)
    }

    // ----- internal -----
    /// The tier earned by an attestation/dispute history.
    ///
    /// The dispute share is disputes over all recorded outcomes, compared in
    /// basis points with `u64` arithmetic so `u32::MAX` counts cannot
    /// overflow the comparison.
    fn verification_tier(attestations: u32, disputes: u32) -> ProviderVerificationTier {
        let total = u64::from(attestations) + u64::from(disputes);
        let dispute_share_within =
            |max_bps: u32| total > 0 && u64::from(disputes) * 10_000 <= total * u64::from(max_bps);
        if attestations >= GOLD_MIN_ATTESTATIONS && dispute_share_within(GOLD_MAX_DISPUTE_BPS) {
            ProviderVerificationTier::Gold
        } else if attestations >= SILVER_MIN_ATTESTATIONS
            && dispute_share_within(SILVER_MAX_DISPUTE_BPS)
        {
            ProviderVerificationTier::Silver
        } else {
            ProviderVerificationTier::Bronze
        }
    }

    fn normalize_tag(env: &Env, raw: &String) -> Result<String, RegistryError> {
        const MAX_LEN: usize = MAX_TAG_LEN as usize;
        let bytes = raw.to_bytes();
        let len = bytes.len() as usize;
        if len == 0 || len > MAX_LEN {
            return Err(RegistryError::InvalidTag);
        }
        let mut buf = [0u8; MAX_LEN];
        for (idx, byte) in bytes.iter().enumerate() {
            let normalized = match byte {
                b'A'..=b'Z' => byte.to_ascii_lowercase(),
                b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' => byte,
                _ => return Err(RegistryError::InvalidTag),
            };
            buf[idx] = normalized;
        }
        let text = core::str::from_utf8(&buf[..len]).map_err(|_| RegistryError::InvalidTag)?;
        Ok(String::from_str(env, text))
    }

    fn check_category(env: &Env, code: u32) -> Result<(), RegistryError> {
        let gate: bool = env
            .storage()
            .instance()
            .get(&CategoryKey::Gate)
            .unwrap_or(false);
        if !gate {
            return Ok(());
        }
        match env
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
        let Some(deposit) = read_registration_deposit(env, owner) else {
            return Ok(());
        };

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
        remove_registration_deposit(env, owner);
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

    fn require_admin_or_verifier(env: &Env, caller: &Address) -> Result<(), RegistryError> {
        let admin = read_admin(env)?;
        let is_admin = &admin == caller;
        let is_verifier = read_verifier(env, caller);
        if !is_admin && !is_verifier {
            return Err(RegistryError::NotAuthorized);
        }
        caller.require_auth();
        Ok(())
    }
}

/// Whether `region` has the shape of an ISO 3166-2 subdivision code, without
/// its country prefix.
///
/// One to six ASCII uppercase letters, digits or hyphens, and never starting
/// or ending with a hyphen. The full ISO list is an off-chain concern, exactly
/// as it is for country codes: the shape is what keeps one region from being
/// split into two entries by a lowercase or multi-byte spelling.
pub(crate) fn is_valid_region(region: &String) -> bool {
    let bytes = region.to_bytes();
    let len = bytes.len();
    if len == 0 || len > 6 {
        return false;
    }
    let mut index = 0u32;
    while index < len {
        let byte = bytes.get_unchecked(index);
        let allowed = byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'-';
        if !allowed {
            return false;
        }
        index += 1;
    }
    let first = bytes.get_unchecked(0);
    let last = bytes.get_unchecked(len - 1);
    first != b'-' && last != b'-'
}

/// The geohash base32 alphabet (lowercase, excludes `a`, `i`, `l`, `o` to
/// avoid confusion with `0`/`1`). A region outside this alphabet is
/// rejected: it would not be a valid geohash prefix at all.
const GEOHASH_ALPHABET: &[u8] = b"0123456789bcdefghjkmnpqrstuvwxyz";

/// Whether `region` is a non-empty geohash-alphabet string of at most
/// `MAX_REGION_LEN` characters. This is the coarse location `set_region`
/// stores on the provider; the ISO 3166-2 subdivision `set_provider_region`
/// stores separately is checked by `is_valid_region`.
fn is_valid_geohash_region(region: &String) -> bool {
    let bytes = region.to_bytes();
    let len = bytes.len();
    if len == 0 || len > MAX_REGION_LEN {
        return false;
    }
    bytes.iter().all(|byte| GEOHASH_ALPHABET.contains(&byte))
}

/// Whether `region` starts with `prefix`, byte for byte. A `prefix` longer
/// than `region` never matches.
fn region_has_prefix(region: &String, prefix: &String) -> bool {
    let region_bytes = region.to_bytes();
    let prefix_bytes = prefix.to_bytes();
    if prefix_bytes.len() > region_bytes.len() {
        return false;
    }
    region_bytes
        .iter()
        .zip(prefix_bytes.iter())
        .all(|(r, p)| r == p)
}
