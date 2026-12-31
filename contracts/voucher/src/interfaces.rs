// The generated client for `ReceiptInterface::mint` carries the same argument
// list as the contract, which is longer than clippy's default budget.
#![allow(clippy::too_many_arguments)]

use soroban_sdk::{contractclient, Address, BytesN, Env, String};

/// The slice of `sci-registry` this contract depends on.
///
/// Declared locally, over primitives only, so the two contracts share no
/// types and can be upgraded independently.
#[allow(dead_code)]
#[contractclient(name = "RegistryClient")]
pub trait RegistryInterface {
    fn is_active_provider(env: Env, provider_addr: Address) -> bool;
    fn is_attester(env: Env, addr: Address) -> bool;
    fn get_service_price(env: Env, provider_addr: Address, code: u32) -> i128;
    fn is_service_available(env: Env, provider_addr: Address, code: u32) -> bool;
    fn get_capacity(env: Env, provider_addr: Address) -> u32;
    fn get_service_capacity(env: Env, provider_addr: Address, code: u32) -> u32;
    fn record_rating(
        env: Env,
        voucher: Address,
        attester: Address,
        provider_addr: Address,
        voucher_id: u64,
        rating: u32,
    );
    fn record_attestation(env: Env, voucher: Address, attester: Address, voucher_id: u64);
    fn record_dispute_upheld(env: Env, voucher: Address, attester: Address, voucher_id: u64);
    fn is_operator(env: Env, provider_addr: Address, operator: Address) -> bool;
    /// The clinic that owns a provider today, following the registry's
    /// ownership aliases. Vouchers funded before a clinic changed owner store
    /// the old address and resolve it through this call before paying it.
    fn resolve_provider(env: Env, addr: Address) -> Address;
    /// When a deactivated provider's claim grace ends; 0 when it has none.
    fn deactivation_grace_until(env: Env, provider_addr: Address) -> u64;
}

/// The slice of `sci-receipt` this contract depends on.
#[allow(dead_code, clippy::too_many_arguments)]
#[contractclient(name = "ReceiptClient")]
pub trait ReceiptInterface {
    fn mint(
        env: Env,
        minter: Address,
        voucher_id: u64,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        fee: i128,
        net: i128,
        // Optional off-chain reference the clinic's own system uses. The
        // voucher contract has none to pass, so it always sends `None`.
        external_ref: Option<String>,
    );
    /// Records a settled episode with the time its voucher was funded, so the
    /// receipt book can report a real average settlement time.
    fn mint_with_created_at(
        env: Env,
        minter: Address,
        voucher_id: u64,
        beneficiary_ref: BytesN<32>,
        provider: Address,
        service_code: u32,
        amount: i128,
        fee: i128,
        net: i128,
        created_at: u64,
    );
}
