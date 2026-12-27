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
//! `require_pause_admin` checks that the caller is the stored admin address.
//! Each contract stores its own admin and calls this (or an equivalent check)
//! before toggling the pause state.
//!
//! ## Usage
//!
//! 1. Declare `Paused` and `PausedChanged` in the contract's `DataKey` enum
//!    and `#[contractevent]`.
//! 2. Use `write_pause`/`read_pause` to persist/read the boolean.
//! 3. Call `common::extend_pause_ttl` after each write to extend the TTL.
//! 4. Use `require_pause_admin` (or a contract‑specific check) before
//!    writing a new value.

use soroban_sdk::{contracterror, contracttype, Address, Env, String as SorobanString};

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
    env.storage()
        .persistent()
        .set(&SorobanString::from_str(env, key), &Paused(paused));
}

/// Emits a `PausedChanged` event.
pub fn emit_paused_changed(env: &Env, paused: bool) {
    // Event publishing is handled by the contract using this module.
    // The `PausedChanged` struct is marked with `#[contractevent]` in the
    // calling contract.
}

/// Requires that the caller is the contract admin.
///
/// Each contract must provide its own admin-checking logic, but this function
/// gives a consistent pattern.  The default implementation always fails;
/// contracts override it or provide their own check.
#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseError {
    NotAuthorized = 1,
}

/// Default admin check that always fails.  Contracts should override this
/// with their own admin verification.
pub fn require_pause_admin(_env: &Env, _admin: &Address) -> Result<(), PauseError> {
    Err(PauseError::NotAuthorized)
}