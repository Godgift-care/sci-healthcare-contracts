#![no_std]

pub mod events;
pub mod storage;

#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, Address, Bytes, BytesN, Env};

use crate::storage::{DataKey, Voucher, VoucherStatus};

#[contract]
pub struct VoucherContract;

#[contractimpl]
impl VoucherContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        token: Address,
        min_amount: i128,
        max_amount: i128,
    ) -> Result<(), u32> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(100);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage()
            .instance()
            .set(&DataKey::NextVoucherId, &1u64);
        env.storage()
            .instance()
            .set(&DataKey::VoucherBounds, &(min_amount, max_amount));

        env.events().publish(
            (events::Initialized {
                admin: admin.clone(),
            },),
            events::Initialized { admin },
        );
        Ok(())
    }

    pub fn set_voucher_bounds(
        env: Env,
        admin: Address,
        min_amount: i128,
        max_amount: i128,
    ) -> Result<(), u32> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(101)?;
        if admin != stored_admin {
            return Err(102);
        }
        if min_amount < 0 || (max_amount > 0 && min_amount > max_amount) {
            return Err(103);
        }
        env.storage()
            .instance()
            .set(&DataKey::VoucherBounds, &(min_amount, max_amount));
        env.events().publish(
            (events::VoucherBoundsChanged {
                admin: admin.clone(),
                min_amount,
                max_amount,
            },),
            events::VoucherBoundsChanged {
                admin,
                min_amount,
                max_amount,
            },
        );
        Ok(())
    }

    pub fn get_voucher_bounds(env: Env) -> (i128, i128) {
        env.storage()
            .instance()
            .get(&DataKey::VoucherBounds)
            .unwrap_or((0, 0))
    }

    pub fn pause_voucher(env: Env, admin: Address, voucher_id: u64) -> Result<(), u32> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(101)?;
        if admin != stored_admin {
            return Err(102);
        }
        let _voucher: Voucher = env
            .storage()
            .persistent()
            .get(&DataKey::Voucher(voucher_id))
            .ok_or(104)?;
        env.storage()
            .persistent()
            .set(&DataKey::VoucherPaused(voucher_id), &true);
        env.events().publish(
            (events::VoucherPaused {
                admin: admin.clone(),
                voucher_id,
            },),
            events::VoucherPaused { admin, voucher_id },
        );
        Ok(())
    }

    pub fn unpause_voucher(env: Env, admin: Address, voucher_id: u64) -> Result<(), u32> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(101)?;
        if admin != stored_admin {
            return Err(102);
        }
        let _voucher: Voucher = env
            .storage()
            .persistent()
            .get(&DataKey::Voucher(voucher_id))
            .ok_or(104)?;
        env.storage()
            .persistent()
            .set(&DataKey::VoucherPaused(voucher_id), &false);
        env.events().publish(
            (events::VoucherUnpaused {
                admin: admin.clone(),
                voucher_id,
            },),
            events::VoucherUnpaused { admin, voucher_id },
        );
        Ok(())
    }

    pub fn is_voucher_paused(env: Env, voucher_id: u64) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::VoucherPaused(voucher_id))
            .unwrap_or(false)
    }

    pub fn create_voucher(
        env: Env,
        funder: Address,
        provider: Address,
        beneficiary_ref: BytesN<32>,
        service_code: u32,
        amount: i128,
        expires_at: u64,
        programme_tag: Bytes,
    ) -> Result<u64, u32> {
        funder.require_auth();

        let (min_amount, max_amount): (i128, i128) = env
            .storage()
            .instance()
            .get(&DataKey::VoucherBounds)
            .unwrap_or((0, 0));

        if amount < min_amount || (max_amount > 0 && amount > max_amount) {
            return Err(105);
        }

        let voucher_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextVoucherId)
            .unwrap_or(1);
        env.storage()
            .instance()
            .set(&DataKey::NextVoucherId, &(voucher_id + 1));

        let created_at = env.ledger().timestamp();

        let voucher = Voucher {
            id: voucher_id,
            funder: funder.clone(),
            provider: provider.clone(),
            beneficiary_ref: beneficiary_ref.clone(),
            service_code,
            amount,
            created_at,
            expires_at,
            status: VoucherStatus::Active,
            dispute_deadline: 0,
            dispute_reason: 0,
            response_code: 0,
            programme_tag: programme_tag.clone(),
        };

        env.storage()
            .persistent()
            .set(&DataKey::Voucher(voucher_id), &voucher);

        env.events().publish(
            (
                events::VoucherCreated {
                    funder: funder.clone(),
                    provider: provider.clone(),
                    beneficiary_ref: beneficiary_ref.clone(),
                },
            ),
            events::VoucherCreated {
                funder,
                provider,
                beneficiary_ref,
                voucher_id,
                service_code,
                amount,
                created_at,
                expires_at,
                programme_tag,
            },
        );

        Ok(voucher_id)
    }

    pub fn get_voucher(env: Env, voucher_id: u64) -> Result<Voucher, u32> {
        env.storage()
            .persistent()
            .get(&DataKey::Voucher(voucher_id))
            .ok_or(104)
    }
}
