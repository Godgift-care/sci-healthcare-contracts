use soroban_sdk::{
    contract, contractimpl, contracterror, contracttype, Address, Env, IntoVal, Symbol,
    unwrap::UnwrapOptimized,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VoucherError {
    NotAdmin = 1,
    AlreadyInitialized = 2,
    NotInitialized = 3,
    InvalidAmount = 4,
    VoucherNotFound = 5,
    VoucherNotActive = 6,
    Unauthorized = 7,
    Paused = 8,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Admin,
    Paused,
}

#[contract]
pub struct VoucherContract;

#[contractimpl]
impl VoucherContract {
    pub fn initialize(env: Env, admin: Address) -> Result<(), VoucherError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(VoucherError::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Paused, &false);
        Ok(())
    }

    pub fn pause(env: Env, admin: Address) -> Result<(), VoucherError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VoucherError::NotInitialized)?;
        if stored_admin != admin {
            return Err(VoucherError::NotAdmin);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Paused, &true);
        env.events().publish((Symbol::new(&env, "paused"),), admin);
        Ok(())
    }

    pub fn unpause(env: Env, admin: Address) -> Result<(), VoucherError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VoucherError::NotInitialized)?;
        if stored_admin != admin {
            return Err(VoucherError::NotAdmin);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Paused, &false);
        env.events().publish((Symbol::new(&env, "unpaused"),), admin);
        Ok(())
    }

    pub fn is_paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    fn check_paused(env: &Env) -> Result<(), VoucherError> {
        if Self::is_paused(env.clone()) {
            return Err(VoucherError::Paused);
        }
        Ok(())
    }

    pub fn create_voucher(env: Env, donor: Address) -> Result<(), VoucherError> {
        Self::check_paused(&env)?;
        donor.require_auth();
        // Voucher creation logic...
        Ok(())
    }

    pub fn claim(env: Env, beneficiary: Address) -> Result<(), VoucherError> {
        Self::check_paused(&env)?;
        beneficiary.require_auth();
        // Claim logic...
        Ok(())
    }

    pub fn attest(env: Env, attester: Address) -> Result<(), VoucherError> {
        Self::check_paused(&env)?;
        attester.require_auth();
        // Attest logic...
        Ok(())
    }

    pub fn settle(env: Env) -> Result<(), VoucherError> {
        // Invariant: Settle must always work even when paused
        Ok(())
    }

    pub fn refund(env: Env) -> Result<(), VoucherError> {
        // Invariant: Refund must always work even when paused
        Ok(())
    }

    pub fn resolve_dispute(env: Env, admin: Address) -> Result<(), VoucherError> {
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VoucherError::NotInitialized)?;
        if stored_admin != admin {
            return Err(VoucherError::NotAdmin);
        }
        admin.require_auth();
        // Invariant: Resolve dispute must always work even when paused
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_pause_unpause_admin_only() {
        let env = Env::default();
        let admin = Address::generate(&env);
        let non_admin = Address::generate(&env);

        let contract_id = env.register(VoucherContract, ());
        let client = VoucherContractClient::new(&env, &contract_id);

        client.initialize(&admin);
        assert!(!client.is_paused());

        let res = client.try_pause(&non_admin);
        assert_eq!(res, Err(Ok(VoucherError::NotAdmin)));

        client.pause(&admin);
        assert!(client.is_paused());

        let res = client.try_unpause(&non_admin);
        assert_eq!(res, Err(Ok(VoucherError::NotAdmin)));

        client.unpause(&admin);
        assert!(!client.is_paused());
    }

    #[test]
    fn test_blocked_functions_while_paused() {
        let env = Env::default();
        let admin = Address::generate(&env);
        let user = Address::generate(&env);

        let contract_id = env.register(VoucherContract, ());
        let client = VoucherContractClient::new(&env, &contract_id);

        client.initialize(&admin);
        client.pause(&admin);

        assert_eq!(client.try_create_voucher(&user), Err(Ok(VoucherError::Paused)));
        assert_eq!(client.try_claim(&user), Err(Ok(VoucherError::Paused)));
        assert_eq!(client.try_attest(&user), Err(Ok(VoucherError::Paused)));
    }

    #[test]
    fn test_exits_work_while_paused() {
        let env = Env::default();
        let admin = Address::generate(&env);

        let contract_id = env.register(VoucherContract, ());
        let client = VoucherContractClient::new(&env, &contract_id);

        client.initialize(&admin);
        client.pause(&admin);

        assert!(client.try_settle().is_ok());
        assert!(client.try_refund().is_ok());
        assert!(client.try_resolve_dispute(&admin).is_ok());
    }
}
