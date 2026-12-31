#![no_std]

//! # SCI Healthcare — shared contract helpers
//!
//! Storage policy and admin handover used by `registry`, `voucher` and
//! `receipt`. These are the parts that were copied into every contract and
//! then drifted: TTL numbers, how an entry is extended, and the two-step
//! handover that protects an admin or minter role from a typo.
//!
//! Nothing here defines a public contract interface. Each contract keeps its
//! own `DataKey`, error type and events; only the storage mechanics are
//! shared, so the on-chain interface is unchanged by using this crate.
//!
//! One module per concern: `admin`, `ttl`, `paging` and `pause`. The upgrade
//! event is in its own crate, `sci-common-upgrade`, so contracts without `upgrade`
//! do not carry it.
//!
//! What breaks if this is wrong: an entry extended with a shorter TTL than the
//! contract documents is archived early, and a handover that skips the
//! acceptance step strands a role on an address nobody controls.

use soroban_sdk::{Address, String};

mod admin;
mod contract_info;
mod error_codes;
mod paging;
mod pause;
mod retry;
mod ttl;

// Golden-file XDR fixtures for emitted events (test support, every contract's
// test suite). Lives in `test.rs` rather than here: the CI coverage job's
// `--ignore-filename-regex '/(tests?/.*|src/test\.rs)$'` excludes that file,
// and this is test infrastructure, not contract logic to hold to the
// coverage bar.
// Declared under the name `testutils` so it does not collide with this
// crate's own `#[cfg(test)] mod test`, while keeping the `test.rs` file name
// the coverage regex above excludes.
#[cfg(feature = "testutils")]
#[path = "test.rs"]
pub mod testutils;

use soroban_sdk::{Env, Symbol};

pub use admin::{
    propose_admin, read_admin, read_pending_admin, require_admin, take_pending_admin, write_admin,
    AdminChanged, AdminProposed,
};
pub use contract_info::{
    pack_version, read_contract_info, write_contract_info, ContractInfo, ContractInfoKey,
    CONTRACT_VERSION, FEATURE_UPGRADE,
};
pub use error_codes::{error_machine_string, ErrorCode, ERROR_CODES};
pub use paging::page_bounds;
pub use pause::{read_pause, write_pause, Paused, PausedChanged};
pub use retry::{
    emit_retry_hint, is_retryable_error, retry_delay_secs, RetryHint, RETRY_BASE_DELAY_SECS,
    RETRY_MAX_DELAY_SECS,
};
pub use ttl::{
    extend_instance, extend_persistent, ATTESTATIONS_TTL, DAY_IN_LEDGERS, INSTANCE_TTL_EXTEND,
    INSTANCE_TTL_THRESHOLD, PERSISTENT_TTL_EXTEND, PERSISTENT_TTL_THRESHOLD,
};

/// Failures the shared helpers can report.
///
/// Each contract maps these onto its own `#[contracterror]` type, so the
/// numbers callers see on chain stay exactly what they were before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommonError {
    NotAuthorized,
    NoPendingAdmin,
    /// A state-mutating entry point was entered again before the outer
    /// invocation finished, typically through a malicious token or contract
    /// callback. The nested call is refused.
    Reentrant,
}

/// Instance-storage key of the re-entrancy lock. Each contract has its own
/// storage namespace, so one shared key never collides across contracts.
fn reentrancy_key(env: &Env) -> Symbol {
    Symbol::new(env, "reentrancy_lock")
}

/// Holds the per-contract re-entrancy lock for as long as the guard lives.
///
/// The lock is set in instance storage on entry and removed on drop, so every
/// state-mutating entry point of a contract rejects a nested call from a
/// token or other contract it invokes. On an error the host reverts the whole
/// invocation, lock included.
pub struct ReentrancyGuard<'a> {
    env: &'a Env,
}

impl Drop for ReentrancyGuard<'_> {
    fn drop(&mut self) {
        self.env
            .storage()
            .instance()
            .remove(&reentrancy_key(self.env));
    }
}

/// Acquires the contract's re-entrancy lock, or fails with `Reentrant` when
/// the entry point is already running.
pub fn enter(env: &Env) -> Result<ReentrancyGuard<'_>, CommonError> {
    let key = reentrancy_key(env);
    let held: bool = env.storage().instance().get(&key).unwrap_or(false);
    if held {
        return Err(CommonError::Reentrant);
    }
    env.storage().instance().set(&key, &true);
    Ok(ReentrancyGuard { env })
}

// ----- governance scaffolding -----

/// A lightweight on-chain governance proposal.
///
/// Token-weighted voting on parameter changes (fee rates, caps) before they
/// take effect. The proposal carries the proposed value and the votes cast;
/// execution applies it once quorum and a majority are reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GovernanceProposal {
    pub id: u64,
    pub proposer: Address,
    pub description: String,
    pub votes_for: i128,
    pub votes_against: i128,
    pub executed: bool,
}

// ----- tests -----

#[cfg(test)]
mod reentrancy_tests {
    use super::*;

    #[soroban_sdk::contract]
    pub struct GuardProbe;

    #[soroban_sdk::contractimpl]
    impl GuardProbe {
        pub fn probe(env: Env) -> u32 {
            let guard = enter(&env).expect("first entry acquires the lock");
            let nested_rejected = matches!(enter(&env), Err(CommonError::Reentrant)) as u32;
            drop(guard);
            let released = enter(&env).is_ok() as u32;
            nested_rejected * 10 + released
        }
    }

    #[test]
    fn enter_rejects_a_nested_entry_and_releases_on_drop() {
        let env = Env::default();
        let address = env.register(GuardProbe, ());
        let result = GuardProbeClient::new(&env, &address).probe();
        assert_eq!(result, 11, "nested entry rejected, lock released on drop");
    }
}

#[cfg(test)]
mod test {
    use soroban_sdk::{
        contract, contractimpl, contracttype, testutils::Address as _, Address, Env,
    };

    use crate::{
        extend_instance, extend_persistent, page_bounds, propose_admin, read_pending_admin,
        require_admin, take_pending_admin, CommonError,
    };

    /// Minimal key type used only in tests — real contracts supply their own.
    #[contracttype]
    enum Key {
        Admin,
        Pending,
        Data,
    }

    /// A no-op contract used only to get a valid contract context for storage
    /// operations, which require `env.as_contract()`.
    #[contract]
    struct Ctx;

    #[contractimpl]
    impl Ctx {}

    fn ctx(env: &Env) -> Address {
        env.register(Ctx, ())
    }

    // ----- propose_admin -----

    #[test]
    fn propose_stores_the_nominee() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let new_admin = Address::generate(&env);

        env.as_contract(&id, || {
            propose_admin(&env, &Key::Pending, &new_admin);
            assert_eq!(read_pending_admin(&env, &Key::Pending), Some(new_admin));
        });
    }

    #[test]
    fn proposing_twice_replaces_the_nominee() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let first = Address::generate(&env);
        let second = Address::generate(&env);

        env.as_contract(&id, || {
            propose_admin(&env, &Key::Pending, &first);
            propose_admin(&env, &Key::Pending, &second);
            assert_eq!(read_pending_admin(&env, &Key::Pending), Some(second));
        });
    }

    // ----- take_pending_admin -----

    #[test]
    fn take_pending_admin_accepts_the_correct_nominee() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let new_admin = Address::generate(&env);

        env.as_contract(&id, || {
            propose_admin(&env, &Key::Pending, &new_admin);
            let accepted = take_pending_admin(&env, &Key::Pending, &new_admin).unwrap();
            assert_eq!(accepted, new_admin);
            // Nomination is consumed.
            assert_eq!(read_pending_admin(&env, &Key::Pending), None);
        });
    }

    #[test]
    fn take_pending_admin_rejects_wrong_nominee() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let real_nominee = Address::generate(&env);
        let impostor = Address::generate(&env);

        env.as_contract(&id, || {
            propose_admin(&env, &Key::Pending, &real_nominee);
            let err = take_pending_admin(&env, &Key::Pending, &impostor).unwrap_err();
            assert_eq!(err, CommonError::NotAuthorized);
            // Nomination is not consumed.
            assert_eq!(read_pending_admin(&env, &Key::Pending), Some(real_nominee));
        });
    }

    #[test]
    fn take_pending_admin_errors_when_nothing_proposed() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let addr = Address::generate(&env);

        env.as_contract(&id, || {
            let err = take_pending_admin(&env, &Key::Pending, &addr).unwrap_err();
            assert_eq!(err, CommonError::NoPendingAdmin);
        });
    }

    // ----- require_admin -----

    #[test]
    fn require_admin_passes_for_the_stored_address() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let admin = Address::generate(&env);

        // require_auth needs a contract context too.
        env.as_contract(&id, || {
            assert!(require_admin(&admin, &admin).is_ok());
        });
    }

    #[test]
    fn require_admin_fails_for_a_different_address() {
        let env = Env::default();
        env.mock_all_auths();
        let stored = Address::generate(&env);
        let caller = Address::generate(&env);

        // No contract context needed: the error fires before require_auth.
        let err = require_admin(&stored, &caller).unwrap_err();
        assert_eq!(err, CommonError::NotAuthorized);
    }

    // ----- TTL helpers -----

    #[test]
    fn extend_instance_does_not_panic() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        env.as_contract(&id, || {
            extend_instance(&env);
        });
    }

    #[test]
    fn extend_persistent_does_not_panic_for_present_key() {
        let env = Env::default();
        env.mock_all_auths();
        let id = ctx(&env);
        let addr = Address::generate(&env);
        env.as_contract(&id, || {
            env.storage().persistent().set(&Key::Data, &addr);
            extend_persistent(&env, &Key::Data);
        });
    }

    // ----- page_bounds -----

    #[test]
    fn page_bounds_returns_full_range_when_within_total() {
        assert_eq!(page_bounds(0, 10, 50, 50), Some((0, 10)));
    }

    #[test]
    fn page_bounds_clamps_limit_to_max() {
        assert_eq!(page_bounds(0, 100, 50, 25), Some((0, 25)));
    }

    #[test]
    fn page_bounds_clamps_end_to_total() {
        assert_eq!(page_bounds(45, 10, 50, 50), Some((45, 50)));
    }

    #[test]
    fn page_bounds_returns_none_when_start_equals_total() {
        assert_eq!(page_bounds(50, 10, 50, 50), None);
    }

    #[test]
    fn page_bounds_returns_none_when_start_exceeds_total() {
        assert_eq!(page_bounds(60, 10, 50, 50), None);
    }

    #[test]
    fn page_bounds_returns_none_when_limit_is_zero() {
        assert_eq!(page_bounds(0, 0, 50, 50), None);
    }

    #[test]
    fn page_bounds_returns_none_when_max_is_zero() {
        assert_eq!(page_bounds(0, 10, 50, 0), None);
    }

    #[test]
    fn page_bounds_handles_start_plus_limit_overflow() {
        // u32::MAX start is already beyond any sane total, so returns None.
        assert_eq!(page_bounds(u32::MAX, u32::MAX, 100, u32::MAX), None);
        // u32::MAX limit saturates to total.
        assert_eq!(page_bounds(0, u32::MAX, 100, u32::MAX), Some((0, 100)));
    }

    #[test]
    fn page_bounds_total_zero_always_returns_none() {
        assert_eq!(page_bounds(0, 10, 0, 50), None);
    }

    #[test]
    fn page_bounds_caps_and_handles_boundaries() {
        assert_eq!(page_bounds(0, 10, 3, 50), Some((0, 3)));
        assert_eq!(page_bounds(2, 10, 3, 50), Some((2, 3)));
        assert_eq!(page_bounds(0, u32::MAX, 60, 50), Some((0, 50)));
        assert_eq!(page_bounds(50, u32::MAX, 60, 50), Some((50, 60)));
        assert_eq!(page_bounds(0, 0, 60, 50), None);
        assert_eq!(page_bounds(60, 10, 60, 50), None);
        assert_eq!(page_bounds(u32::MAX, u32::MAX, u32::MAX, 50), None);
        assert_eq!(
            page_bounds(u32::MAX - 1, u32::MAX, u32::MAX, 50),
            Some((u32::MAX - 1, u32::MAX))
        );
    }
}
