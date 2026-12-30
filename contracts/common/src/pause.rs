//!
//! A shared pausable helper used by registry, voucher, sponsor and faucet.
//!
//! Each contract provides its own `DataKey`, error type and events, but the
//! storage mechanics and admin checks are consistent.
//!
//! ## Types
//!
//! * `Paused` — wrapper around a boolean stored in persistent storage.
//! * `PausedChanged` — event emitted when the pause state changes.
//!
//! ## Storage
//!
//! The pause state is stored as a single boolean in persistent storage under
//! the key supplied by the calling contract.  To prevent the entry from being
//! archived, call `common::extend_pause_ttl` after `write_pause`.
//!
//! ## Admin check
//!
//! Checking the caller is left to each contract: they store their own admin
//! and verify it before toggling the pause state.
//!
//! ## Usage
//!
//! 1. Declare `Paused` and `PausedChanged` in the contract's `DataKey` enum
//!    and `#[contractevent]`.
//! 2. Use `write_pause`/`read_pause` to persist/read the boolean.
//! 3. Call `common::extend_pause_ttl` after each write to extend the TTL.
//! 4. Verify the caller is the contract admin before writing a new value.

use soroban_sdk::{contracttype, Env, String as SorobanString};

/// Wrapper around a boolean stored in persistent storage, indicating whether
/// the contract is currently paused.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paused(pub bool);

/// Event emitted when the pause state changes.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PausedChanged {
    /// The new pause state.
    pub paused: bool,
}

/// Read the current pause state from persistent storage.
///
/// Returns `Paused(true)` if the contract is paused, `Paused(false)` if not,
/// or `Paused(false)` if no entry exists (unpaused by default).
pub fn read_pause(env: &Env, key: &str) -> Paused {
    let val: bool = env
        .storage()
        .persistent()
        .get(&SorobanString::from_str(env, key))
        .unwrap_or(false);
    Paused(val)
}

/// Write the pause state to persistent storage.
///
/// After calling this, the caller must call `common::extend_pause_ttl` to
/// prevent the entry from being archived.
pub fn write_pause(env: &Env, key: &str, paused: bool) {
    // Stored as the bare bool `read_pause` decodes. Storing the `Paused`
    // wrapper (a one-field tuple, so a vector on chain) made every read
    // after a write fail to decode and trap.
    env.storage()
        .persistent()
        .set(&SorobanString::from_str(env, key), &paused);
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::{contract, Env};

    #[contract]
    struct PauseProbe;

    #[test]
    fn unpaused_until_written() {
        let env = Env::default();
        let id = env.register(PauseProbe, ());
        env.as_contract(&id, || {
            assert_eq!(read_pause(&env, "paused"), Paused(false));
        });
    }

    #[test]
    fn a_written_state_reads_back() {
        let env = Env::default();
        let id = env.register(PauseProbe, ());
        env.as_contract(&id, || {
            write_pause(&env, "paused", true);
            assert_eq!(read_pause(&env, "paused"), Paused(true));
            write_pause(&env, "paused", false);
            assert_eq!(read_pause(&env, "paused"), Paused(false));
        });
    }

    #[test]
    fn keys_are_independent() {
        let env = Env::default();
        let id = env.register(PauseProbe, ());
        env.as_contract(&id, || {
            write_pause(&env, "registry_paused", true);
            assert_eq!(read_pause(&env, "registry_paused"), Paused(true));
            assert_eq!(read_pause(&env, "voucher_paused"), Paused(false));
        });
    }
}
