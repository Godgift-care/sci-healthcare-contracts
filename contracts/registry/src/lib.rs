#![no_std]

pub mod types;

use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, String, Symbol};
use types::{Provider, RegistryError};

const PROVIDER_KEY: Symbol = symbol_short!("PROVIDER");

#[contract]
pub struct RegistryContract;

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
        env.storage().instance().set(&key, &provider);
        Ok(())
    }

    pub fn get_provider(env: Env, id: Address) -> Result<Provider, RegistryError> {
        let key = (PROVIDER_KEY, id);
        env.storage()
            .instance()
            .get(&key)
            .ok_or(RegistryError::NotFound)
    }

    pub fn add_rating(env: Env, id: Address, rating: u32) -> Result<Provider, RegistryError> {
        if rating == 0 || rating > 5 {
            return Err(RegistryError::InvalidRating);
        }
        let key = (PROVIDER_KEY, id);
        let mut provider: Provider = env
            .storage()
            .instance()
            .get(&key)
            .ok_or(RegistryError::NotFound)?;
        provider.total_rating += rating as u64;
        provider.rating_count += 1;
        env.storage().instance().set(&key, &provider);
        Ok(provider)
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
