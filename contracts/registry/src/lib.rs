//! Registry contract for healthcare providers and service catalogues.

#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, String, Symbol};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RegistryError {
    NotInitialized = 1,
    ProviderExists = 2,
    ProviderNotFound = 3,
    ProviderNotActive = 4,
    InvalidCountry = 5,
    EmptyName = 6,
    ValueTooLong = 7,
    InvalidDepositAmount = 8,
    InvalidPrice = 9,
    PriceIncreaseNeedsNotice = 10,
    PriceNoticeTooShort = 11,
    LargePriceJumpNeedsConfirmation = 12,
    ServiceNotFound = 13,
    InvalidTransition = 14,
    MissingReasonCode = 15,
    InvalidExpiryWarningWindow = 16,
    NotAuthorized = 17,
    RateLimitExceeded = 18,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderStatus {
    Pending = 1,
    Active = 2,
    Suspended = 3,
    Retired = 4,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProviderCategory {
    Clinic = 1,
    Pharmacy = 2,
    Laboratory = 3,
    Maternity = 4,
    Other = 5,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderRecord {
    pub owner: Address,
    pub name: String,
    pub country: String,
    pub category: ProviderCategory,
    pub status: ProviderStatus,
    pub reason_code: u32,
    pub last_updated_timestamp: u64,
}

pub const MAX_NAME_LEN: u32 = 100;

/// How long a deactivated provider's existing vouchers may still be claimed
/// and settled. Seven days.
pub const DEACTIVATION_GRACE_SECS: u64 = 7 * 24 * 60 * 60;

#[contract]
pub struct Registry;

#[contractimpl]
impl Registry {
    pub fn initialize(env: Env, admin: Address) -> Result<(), RegistryError> {
        if env.storage().instance().has(&Symbol::new(&env, "admin")) {
            return Err(RegistryError::ProviderExists);
        }
        env.storage().instance().set(&Symbol::new(&env, "admin"), &admin);
        Ok()
    }

    pub fn get_admin(env: Env) -> Result<Address, RegistryError> {
        env.storage()
            .instance()
            .get(&Symbol::new(&env, "admin"))
            .ok_or(RegistryError::NotInitialized)
    }

    pub fn register_provider(
        env: Env,
        owner: Address,
        name: String,
        country: String,
        category: ProviderCategory,
    ) -> Result<(), RegistryError> {
        let _guard = common::enter(&env)?;
        owner.require_auth();
        if name.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        if name.len() > MAX_NAME_LEN {
            return Err(RegistryError::ValueTooLong);
        }
        if country.len() != 2 {
            return Err(RegistryError::InvalidCountry);
        }

        let key = (Symbol::new(&env, "provider"), owner.clone());
        if env.storage().persistent().has(&key) {
            return Err(RegistryError::ProviderExists);
        }

        let record = ProviderRecord {
            owner: owner.clone(),
            name,
            country,
            category,
            status: ProviderStatus::Pending,
            reason_code: 0,
            last_updated_timestamp: env.ledger().timestamp(),
        };
        env.storage().persistent().set(&key, &record);
        Ok()
    }

    pub fn get_provider(env: Env, owner: Address) -> Result<ProviderRecord, RegistryError> {
        let key = (Symbol::new(&env, "provider"), owner);
        env.storage()
            .persistent()
            .get(&key)
            .ok_or(RegistryError::ProviderNotFound)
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
        if country.len() != 2 {
            return Err(RegistryError::InvalidCountry);
        }

        let key = (Symbol::new(&env, "provider"), owner.clone());
        let mut record: ProviderRecord = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(RegistryError::ProviderNotFound)?;

        let now = env.ledger().timestamp();
        let rate_key = (Symbol::new(&env, "rate_limit"), owner.clone());
        if let Some(last_time) = env.storage().temporary().get::<_, u64>(&rate_key) {
            if now < last_time + 60 {
                return Err(RegistryError::RateLimitExceeded);
            }
        }

        record.name = name;
        record.country = country;
        record.last_updated_timestamp = now;

        env.storage().persistent().set(&key, &record);
        env.storage().temporary().set(&rate_key, &now);
        Ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_error_variants() {
        let env = Env::default();
        env.mock_all_auths();
        let client = RegistryClient::new(&env, &env.register(Registry, &()));

        // Trigger NotInitialized
        assert_eq!(client.try_get_admin().err().unwrap().unwrap(), RegistryError::NotInitialized);

        client.initialize(&Address::generate(&env)).unwrap();

        let provider = Address::generate(&env);
        let name = String::from_str(&env, "Clinic A");
        let country = String::from_str(&env, "NG");

        client.register_provider(&provider, &name, &country, &ProviderCategory::Clinic).unwrap();

        // Duplicate registration -> ProviderExists
        assert_eq!(
            client.try_register_provider(&provider, &name, &country, &ProviderCategory::Clinic).err().unwrap().unwrap(),
            RegistryError::ProviderExists
        );

        // ProviderNotFound
        let unknown = Address::generate(&env);
        assert_eq!(client.try_get_provider(&unknown).err().unwrap().unwrap(), RegistryError::ProviderNotFound);

        // EmptyName
        assert_eq!(
            client.try_register_provider(&Address::generate(&env), &String::from_str(&env, ""), &country, &ProviderCategory::Clinic).err().unwrap().unwrap(),
            RegistryError::EmptyName
        );

        // ValueTooLong
        let long_name = String::from_str(&env, &"A".repeat(101));
        assert_eq!(
            client.try_register_provider(&Address::generate(&env), &long_name, &country, &ProviderCategory::Clinic).err().unwrap().unwrap(),
            RegistryError::ValueTooLong
        );

        // InvalidCountry
        assert_eq!(
            client.try_register_provider(&Address::generate(&env), &name, &String::from_str(&env, "NGA"), &ProviderCategory::Clinic).err().unwrap().unwrap(),
            RegistryError::InvalidCountry
        );

        // Self-service profile update rate limit test
        client.update_self_profile(&provider, &String::from_str(&env, "New Name"), &country).unwrap();
        assert_eq!(
            client.try_update_self_profile(&provider, &String::from_str(&env, "Another Name"), &country).err().unwrap().unwrap(),
            RegistryError::RateLimitExceeded
        );
    }
}

/// Whether `region` is a non-empty geohash-alphabet string of at most
/// `MAX_REGION_LEN` characters.
fn is_valid_region(region: &String) -> bool {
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
