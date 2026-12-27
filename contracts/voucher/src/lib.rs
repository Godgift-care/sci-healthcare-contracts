//! Voucher contract settlement calculations and state management.

#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, IntoVal, Symbol};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VoucherError {
    InvalidAmount = 1,
    AlreadySettled = 2,
    NotFound = 3,
    NotAuthorized = 4,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementResult {
    pub provider_amount: i128,
    pub platform_fee: i128,
}

/// Pure function to calculate fee splits without side effects or floating point math.
pub fn calculate_settlement(total_amount: i128, fee_bps: u32) -> Result<SettlementResult, VoucherError> {
    if total_amount <= 0 {
        return Err(VoucherError::InvalidAmount);
    }
    if fee_bps > 10000 {
        return Err(VoucherError::InvalidAmount);
    }
    // Using integer math strictly per healthcare domain rules (no floats)
    let platform_fee = (total_amount * fee_bps as i128) / 10000;
    let provider_amount = total_amount - platform_fee;
    Ok(SettlementResult {
        provider_amount,
        platform_fee,
    })
}

#[contract]
pub struct VoucherContract;

#[contractimpl]
impl VoucherContract {
    pub fn settle(env: Env, total_amount: i128, fee_bps: u32) -> Result<SettlementResult, VoucherError> {
        calculate_settlement(total_amount, fee_bps)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_calculate_settlement_pure() {
        let res = calculate_settlement(1000, 500).unwrap();
        assert_eq!(res.platform_fee, 50);
        assert_eq!(res.provider_amount, 950);
    }

    #[test]
    fn test_calculate_settlement_invalid() {
        assert_eq!(calculate_settlement(0, 500), Err(VoucherError::InvalidAmount));
        assert_eq!(calculate_settlement(-100, 500), Err(VoucherError::InvalidAmount));
        assert_eq!(calculate_settlement(1000, 10001), Err(VoucherError::InvalidAmount));
    }
}
