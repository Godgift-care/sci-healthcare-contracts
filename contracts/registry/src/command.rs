use crate::events::*;
use crate::storage::{
    self, extend_instance, read_provider, read_service, write_provider, write_service,
    write_verifier,
};
use crate::types::{ProviderStatus, RegistryError, ServiceItem};
use crate::Registry;
use soroban_sdk::{Address, BytesN, Env, String};

impl Registry {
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

        if prev_status != status {
            storage::decrement_status_count(&env, prev_status);
            storage::increment_status_count(&env, status);
            let country = &provider.country;
            match (prev_status, status) {
                (_, ProviderStatus::Active) => {
                    let count = storage::read_country_count(&env, country);
                    storage::write_country_at(&env, country, count, &provider_addr);
                    storage::write_country_count(&env, country, &(count + 1));
        }
                (ProviderStatus::Active, _) => {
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

    pub fn retire(env: Env, owner: Address, reason_code: u32) -> Result<(), RegistryError> {
        owner.require_auth();

        let mut provider = read_provider(&env, &owner)?;
        if provider.status == ProviderStatus::Retired {
            return Err(RegistryError::InvalidTransition);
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

        ProviderStatusChanged {
            provider: owner,
            status: ProviderStatus::Retired,
            reason_code,
        }
        .publish(&env);
        Ok(())
    }

    pub fn upsert_service(
        env: Env,
        provider_addr: Address,
        code: u32,
        label: String,
        price: i128,
    ) -> Result<(), RegistryError> {
        provider_addr.require_auth();

        if price <= 0 {
            return Err(RegistryError::InvalidPrice);
        }
        if label.is_empty() {
            return Err(RegistryError::EmptyName);
        }
        if label.len() > crate::MAX_LABEL_LEN {
            return Err(RegistryError::ValueTooLong);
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
                ServiceItem {
                    label: label.clone(),
                    price,
                    active: true,
                    ..existing
                }
            }
            Err(_) => {
                Self::check_category(&env, code)?;
                ServiceItem {
                    code,
                    label: label.clone(),
                    price,
                    active: true,
                    available: true,
                    pending_price: 0,
                    effective_at: 0,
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
        }
        .publish(&env);
        Ok(())
    }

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
}
