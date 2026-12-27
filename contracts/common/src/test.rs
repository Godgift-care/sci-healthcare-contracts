//! Test-only support shared across every contract's own test suite. Compiled
//! only with the `testutils` Cargo feature, which each contract enables in
//! its own `[dev-dependencies]`; it never reaches the wasm build (`#![no_std]`
//! on the crate still holds there, since this file is the only thing in the
//! crate that links `std`).
#![cfg(feature = "testutils")]

/// Golden-file XDR fixtures for emitted events, shared by every contract's
/// test suite so a change to an event's shape is caught by a diff in a
/// committed fixture — reviewed like any other change — rather than
/// discovered later by the indexer.
pub mod event_xdr_fixture {
    extern crate std;

    use soroban_sdk::xdr::{ContractEvent, Limits, WriteXdr};
    use std::string::String;

    fn to_hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        for byte in bytes {
            let _ = write!(&mut out, "{byte:02x}");
        }
        out
    }

    /// Hex-encodes `event`'s canonical XDR and compares it against the
    /// committed golden file at `<manifest_dir>/fixtures/event_xdr/<name>.hex`
    /// (pass `env!("CARGO_MANIFEST_DIR")` as `manifest_dir`). Set
    /// `UPDATE_EVENT_XDR_FIXTURES=1` to (re)write it instead of asserting.
    pub fn check_event_xdr(manifest_dir: &str, name: &str, event: &ContractEvent) {
        let bytes = event
            .to_xdr(Limits::none())
            .unwrap_or_else(|e| panic!("event `{name}` failed to encode as XDR: {e:?}"));
        let hex = to_hex(&bytes);
        let path = std::path::Path::new(manifest_dir)
            .join("fixtures/event_xdr")
            .join(std::format!("{name}.hex"));

        if std::env::var_os("UPDATE_EVENT_XDR_FIXTURES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, std::format!("{hex}\n")).unwrap();
            return;
        }

        let committed = std::fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!(
                "{} is missing; regenerate golden event-XDR fixtures with \
                 `UPDATE_EVENT_XDR_FIXTURES=1 cargo test -p <crate>`",
                path.display()
            )
        });
        assert_eq!(
            hex,
            committed.trim(),
            "the XDR of event `{name}` changed. This is a golden file: review the new \
             bytes for an unintended shape change, then regenerate with \
             `UPDATE_EVENT_XDR_FIXTURES=1 cargo test -p <crate>`",
        );
    }
}
