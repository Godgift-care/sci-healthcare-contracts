//! Retry hints for cross-contract calls that fail for a transient reason.
//!
//! A contract cannot pause and retry later, so when a best-effort
//! cross-contract call fails because of a host or resource limit it publishes
//! a `RetryHint` event instead. The event carries the call that failed, the
//! attempt number, the suggested delay and the ledger timestamp at which a
//! retry should be scheduled. An indexer or client can watch for the event and
//! retry without guessing when the network or resource budget has recovered.

use soroban_sdk::{contractevent, xdr::ScErrorType, Address, Env, Error, Symbol};

/// Delay before the first retry, in seconds. One ledger is about five seconds.
pub const RETRY_BASE_DELAY_SECS: u64 = 5;

/// Largest delay a hint suggests, in seconds. Five minutes.
pub const RETRY_MAX_DELAY_SECS: u64 = 300;

/// Delay for `attempt` (1-based), doubling from `RETRY_BASE_DELAY_SECS` and
/// capped at `RETRY_MAX_DELAY_SECS`.
///
/// Attempts below 1 are treated as attempt 1 so a caller cannot ask for a
/// zero delay. The shift is bounded before it is applied, and the
/// multiplication saturates, so a large attempt cannot overflow.
pub fn retry_delay_secs(attempt: u32) -> u64 {
    let attempt = attempt.max(1);
    let shift = attempt - 1;
    let factor = if shift >= 64 { u64::MAX } else { 1u64 << shift };
    RETRY_BASE_DELAY_SECS
        .saturating_mul(factor)
        .min(RETRY_MAX_DELAY_SECS)
}

/// Published when a cross-contract call fails for a reason a later retry can
/// fix, such as hitting a host resource limit.
///
/// `target` is the contract that was called and `function` is the function
/// name. `attempt` counts from 1; `delay_secs` is the suggested wait before
/// the next attempt and `retry_at` is the ledger timestamp to retry at.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetryHint {
    #[topic]
    pub target: Address,
    #[topic]
    pub function: Symbol,
    pub attempt: u32,
    pub delay_secs: u64,
    pub retry_at: u64,
}

/// Whether a cross-contract failure is retryable rather than deterministic.
///
/// A `ScErrorType::Contract` error is the callee deliberately returning a
/// contract error (for example, refusing an unauthorised caller); retrying
/// the same call would fail the same way. Any other error type is a host or
/// resource failure — budget, storage, VM or a panic — that may succeed on a
/// later attempt, so the caller publishes a retry hint.
pub fn is_retryable_error(error: &Error) -> bool {
    !error.is_type(ScErrorType::Contract)
}

/// Publishes a `RetryHint` for a failed `target.function` call.
pub fn emit_retry_hint(env: &Env, target: &Address, function: Symbol, attempt: u32) {
    let delay_secs = retry_delay_secs(attempt);
    let retry_at = env.ledger().timestamp().saturating_add(delay_secs);
    RetryHint {
        target: target.clone(),
        function,
        attempt: attempt.max(1),
        delay_secs,
        retry_at,
    }
    .publish(env);
}

#[cfg(test)]
mod test {
    extern crate std;

    use super::*;
    use soroban_sdk::{
        contract, contractimpl,
        testutils::{Address as _, Events as _, Ledger as _},
        xdr::{ContractEventBody, ScVal},
        Env,
    };

    #[contract]
    struct Ctx;

    #[contractimpl]
    impl Ctx {}

    fn setup() -> (Env, Address) {
        let env = Env::default();
        let id = env.register(Ctx, ());
        (env, id)
    }

    #[test]
    fn backoff_doubles_and_caps() {
        assert_eq!(retry_delay_secs(1), 5);
        assert_eq!(retry_delay_secs(2), 10);
        assert_eq!(retry_delay_secs(3), 20);
        assert_eq!(retry_delay_secs(4), 40);
        assert_eq!(retry_delay_secs(7), 300);
        assert_eq!(retry_delay_secs(u32::MAX), 300);
        assert_eq!(retry_delay_secs(0), 5);
    }

    #[test]
    fn contract_errors_are_not_retried() {
        let contract_error = Error::from_contract_error(3);
        assert!(!is_retryable_error(&contract_error));
        let budget_error = Error::from_type_and_code(
            soroban_sdk::xdr::ScErrorType::Budget,
            soroban_sdk::xdr::ScErrorCode::ExceededLimit,
        );
        assert!(is_retryable_error(&budget_error));
    }

    #[test]
    fn publish_retry_hint_event() {
        let (env, id) = setup();
        env.ledger().with_mut(|li| li.timestamp = 1_700_000_000);
        let target = Address::generate(&env);
        let function = Symbol::new(&env, "record_attestation");

        env.as_contract(&id, || {
            emit_retry_hint(&env, &target, function.clone(), 2);
        });

        let events = env.events().all().filter_by_contract(&id);
        let list = events.events();
        assert_eq!(list.len(), 1);
        let event = list[0].clone();
        let ContractEventBody::V0(v0) = &event.body;
        assert_eq!(v0.topics.len(), 3);
        assert!(matches!(v0.topics[0], ScVal::Symbol(_)));
        assert!(matches!(v0.topics[1], ScVal::Address(_)));
        assert!(matches!(v0.topics[2], ScVal::Symbol(_)));

        let data = match &v0.data {
            ScVal::Map(Some(map)) => map,
            other => panic!("unexpected event data: {other:?}"),
        };
        assert_eq!(data.len(), 3);
        let mut attempt = None;
        let mut delay = None;
        let mut retry_at = None;
        for entry in data.iter() {
            match &entry.val {
                ScVal::U32(v) => attempt = Some(*v),
                ScVal::U64(v) if *v < 1_000_000_000 => delay = Some(*v),
                ScVal::U64(v) => retry_at = Some(*v),
                other => panic!("unexpected field value: {other:?}"),
            }
        }
        assert_eq!(attempt, Some(2));
        assert_eq!(delay, Some(10));
        assert_eq!(retry_at, Some(1_700_000_010));
    }
}
