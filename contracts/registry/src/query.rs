use crate::storage::{self, extend_instance, read_attester, read_capacity, read_provider, read_service, read_verifier};
use crate::types::{Provider, RegistryError, ServiceItem};
use soroban_sdk::{contractimpl, Address, Env, String, Vec};


impl crate::Registry {
    pub fn get_provider(env: Env, provider_addr: Address) -> Result<Provider, RegistryError> {
        extend_instance(&env);
        read_provider(&env, &provider_addr)
    }

    pub fn get_service(
        env: Env,
        provider_addr: Address,
        code: u32,
    ) -> Result<ServiceItem, RegistryError> {
        extend_instance(&env);
        let item = read_service(&env, &provider_addr, code)?;
        Ok(item)
    }

    pub fn get_capacity(env: Env, provider_addr: Address) -> u32 {
        extend_instance(&env);
        read_capacity(&env, &provider_addr)
    }

    pub fn is_attester(env: Env, addr: Address) -> bool {
        extend_instance(&env);
        read_attester(&env, &addr)
    }

    pub fn providers_in(env: Env, country: String, start: u32, limit: u32) -> Vec<Provider> {
        extend_instance(&env);
        storage::list_providers_by_country(&env, &country, start, limit)
    }

    pub fn is_verifier(env: Env, addr: Address) -> bool {
        extend_instance(&env);
        read_verifier(&env, &addr)
    }
}
