#![no_std]

//! # SCI Healthcare — shared event helper
//!
//! Every contract publishes through [`emit!`], so every event has the topic
//! shape described in `docs/developers/events.md` ("Topic convention"): the
//! event name first, then at most three indexed values an indexer can filter
//! on. `tests/topic_convention.rs` checks the declarations themselves.
//!
//! Its own crate, and it defines no event: the faucet links it without
//! carrying the interface spec of the admin events in `sci-common`.
//!
//! What breaks if this is wrong: an indexer that filters by topic position
//! silently misses events.

use soroban_sdk::{Address, BytesN, Env, Event, Symbol, TryFromVal, Val};

/// Most topics an event may have, the name included. Stellar RPC topic filters
/// match at most four segments.
pub const MAX_TOPICS: u32 = 4;

/// Publishes a `#[contractevent]` after checking its topics.
///
/// A macro rather than a function on purpose. The SDK keeps an event in the
/// contract's interface spec only when the `publish` generated on the event
/// type is called; going through the `Event` trait instead would compile, emit
/// the event, and drop it from the spec.
#[macro_export]
macro_rules! emit {
    ($env:expr, $event:expr $(,)?) => {{
        let event = $event;
        $crate::check_topics($env, &event);
        event.publish($env);
    }};
}

/// Panics in debug builds when an event's topics break the convention, which
/// makes every contract test a check on the events it emits. Compiles to
/// nothing in the release wasm.
#[inline(always)]
pub fn check_topics(env: &Env, event: &impl Event) {
    if cfg!(debug_assertions) {
        let topics = event.topics(env);
        assert!(
            topics.len() <= MAX_TOPICS,
            "an event has more than {MAX_TOPICS} topics",
        );
        assert!(
            topics
                .first()
                .is_some_and(|name| Symbol::try_from_val(env, &name).is_ok()),
            "the first topic must be the event name",
        );
        assert!(
            topics.iter().skip(1).all(|topic| is_indexable(env, &topic)),
            "an indexed topic must be an address, a 32-byte reference or an integer id",
        );
    }
}

fn is_indexable(env: &Env, topic: &Val) -> bool {
    Address::try_from_val(env, topic).is_ok()
        || BytesN::<32>::try_from_val(env, topic).is_ok()
        || u32::try_from_val(env, topic).is_ok()
        || u64::try_from_val(env, topic).is_ok()
}
