//! Stable numeric codes and machine strings for every contract error.
//!
//! `CommonError` is deliberately absent: it is an internal Rust enum that each
//! contract maps onto its own `#[contracterror]` codes, so it never reaches a
//! caller as `Error(Contract, #N)`.

/// A mapping from an error's numeric code to its stable machine-readable
/// string. Off-chain tooling (the indexer, alert rules, dashboards) keys on
/// `machine` rather than the numeric code, so it survives error renaming.
///
/// The `error_codes_table_covers_every_variant` test in this crate verifies
/// that every variant in every contract's error enum appears here exactly
/// once, and that codes never collide.
pub struct ErrorCode {
    pub contract: &'static str,
    pub code: u32,
    pub machine: &'static str,
}

/// Every contract error in the protocol, keyed by contract and numeric code.
///
/// **Stability rule**: a row's `code` and `machine` values must never change
/// once released. New variants are appended; retired ones stay in the table
/// so dashboards do not break.
pub const ERROR_CODES: &[ErrorCode] = &[
    // ----- registry -----
    ErrorCode {
        contract: "registry",
        code: 1,
        machine: "already_initialized",
    },
    ErrorCode {
        contract: "registry",
        code: 2,
        machine: "not_initialized",
    },
    ErrorCode {
        contract: "registry",
        code: 3,
        machine: "not_authorized",
    },
    ErrorCode {
        contract: "registry",
        code: 4,
        machine: "provider_not_found",
    },
    ErrorCode {
        contract: "registry",
        code: 5,
        machine: "provider_exists",
    },
    ErrorCode {
        contract: "registry",
        code: 6,
        machine: "provider_not_active",
    },
    ErrorCode {
        contract: "registry",
        code: 7,
        machine: "service_not_found",
    },
    ErrorCode {
        contract: "registry",
        code: 8,
        machine: "invalid_price",
    },
    ErrorCode {
        contract: "registry",
        code: 9,
        machine: "invalid_country",
    },
    ErrorCode {
        contract: "registry",
        code: 10,
        machine: "empty_name",
    },
    ErrorCode {
        contract: "registry",
        code: 11,
        machine: "no_pending_admin",
    },
    ErrorCode {
        contract: "registry",
        code: 12,
        machine: "price_notice_too_short",
    },
    ErrorCode {
        contract: "registry",
        code: 13,
        machine: "price_increase_needs_notice",
    },
    ErrorCode {
        contract: "registry",
        code: 14,
        machine: "invalid_transition",
    },
    ErrorCode {
        contract: "registry",
        code: 15,
        machine: "large_price_jump_needs_confirmation",
    },
    ErrorCode {
        contract: "registry",
        code: 16,
        machine: "missing_reason_code",
    },
    ErrorCode {
        contract: "registry",
        code: 17,
        machine: "invalid_deposit_amount",
    },
    ErrorCode {
        contract: "registry",
        code: 18,
        machine: "token_transfer_failed",
    },
    ErrorCode {
        contract: "registry",
        code: 19,
        machine: "token_amount_mismatch",
    },
    ErrorCode {
        contract: "registry",
        code: 20,
        machine: "value_too_long",
    },
    ErrorCode {
        contract: "registry",
        code: 22,
        machine: "metadata_uri_too_long",
    },
    ErrorCode {
        contract: "registry",
        code: 90,
        machine: "unknown_category",
    },
    ErrorCode {
        contract: "registry",
        code: 91,
        machine: "category_deprecated",
    },
    ErrorCode {
        contract: "registry",
        code: 92,
        machine: "category_exists",
    },
    ErrorCode {
        contract: "registry",
        code: 93,
        machine: "invalid_expiry_warning_window",
    },
    // ----- voucher -----
    ErrorCode {
        contract: "voucher",
        code: 1,
        machine: "already_initialized",
    },
    ErrorCode {
        contract: "voucher",
        code: 2,
        machine: "not_initialized",
    },
    ErrorCode {
        contract: "voucher",
        code: 3,
        machine: "not_authorized",
    },
    ErrorCode {
        contract: "voucher",
        code: 4,
        machine: "voucher_not_found",
    },
    ErrorCode {
        contract: "voucher",
        code: 5,
        machine: "provider_not_active",
    },
    ErrorCode {
        contract: "voucher",
        code: 6,
        machine: "service_not_offered",
    },
    ErrorCode {
        contract: "voucher",
        code: 7,
        machine: "amount_below_price",
    },
    ErrorCode {
        contract: "voucher",
        code: 8,
        machine: "invalid_amount",
    },
    ErrorCode {
        contract: "voucher",
        code: 9,
        machine: "invalid_expiry",
    },
    ErrorCode {
        contract: "voucher",
        code: 10,
        machine: "invalid_status",
    },
    ErrorCode {
        contract: "voucher",
        code: 11,
        machine: "voucher_expired",
    },
    ErrorCode {
        contract: "voucher",
        code: 12,
        machine: "not_yet_expired",
    },
    ErrorCode {
        contract: "voucher",
        code: 13,
        machine: "dispute_window_open",
    },
    ErrorCode {
        contract: "voucher",
        code: 14,
        machine: "dispute_window_closed",
    },
    ErrorCode {
        contract: "voucher",
        code: 15,
        machine: "invalid_fee",
    },
    ErrorCode {
        contract: "voucher",
        code: 16,
        machine: "math_overflow",
    },
    ErrorCode {
        contract: "voucher",
        code: 17,
        machine: "no_pending_admin",
    },
    ErrorCode {
        contract: "voucher",
        code: 18,
        machine: "service_unavailable",
    },
    ErrorCode {
        contract: "voucher",
        code: 19,
        machine: "attestation_cap_reached",
    },
    ErrorCode {
        contract: "voucher",
        code: 20,
        machine: "invalid_attestation_cap",
    },
    ErrorCode {
        contract: "voucher",
        code: 21,
        machine: "invalid_attester_share",
    },
    ErrorCode {
        contract: "voucher",
        code: 22,
        machine: "amount_not_reduced",
    },
    ErrorCode {
        contract: "voucher",
        code: 23,
        machine: "escrow_shortfall",
    },
    ErrorCode {
        contract: "voucher",
        code: 24,
        machine: "token_transfer_failed",
    },
    ErrorCode {
        contract: "voucher",
        code: 25,
        machine: "provider_at_capacity",
    },
    ErrorCode {
        contract: "voucher",
        code: 26,
        machine: "escrow_cap_reached",
    },
    ErrorCode {
        contract: "voucher",
        code: 27,
        machine: "invalid_escrow_cap",
    },
    ErrorCode {
        contract: "voucher",
        code: 28,
        machine: "presence_proof_required",
    },
    ErrorCode {
        contract: "voucher",
        code: 29,
        machine: "invalid_presence_proof",
    },
    ErrorCode {
        contract: "voucher",
        code: 30,
        machine: "no_presence_commitment",
    },
    ErrorCode {
        contract: "voucher",
        code: 31,
        machine: "invalid_dispute_window",
    },
    ErrorCode {
        contract: "voucher",
        code: 35,
        machine: "amount_above_max_price",
    },
    ErrorCode {
        contract: "voucher",
        code: 36,
        machine: "invalid_max_amount",
    },
    ErrorCode {
        contract: "voucher",
        code: 37,
        machine: "max_amount_notice_too_short",
    },
    ErrorCode {
        contract: "voucher",
        code: 38,
        machine: "no_pending_max_amount",
    },
    ErrorCode {
        contract: "voucher",
        code: 39,
        machine: "max_amount_change_not_ready",
    },
    ErrorCode {
        contract: "voucher",
        code: 40,
        machine: "dispute_already_responded",
    },
    ErrorCode {
        contract: "voucher",
        code: 41,
        machine: "invalid_response_code",
    },
    ErrorCode {
        contract: "voucher",
        code: 42,
        machine: "self_funded",
    },
    ErrorCode {
        contract: "voucher",
        code: 43,
        machine: "presence_commitment_required",
    },
    ErrorCode {
        contract: "voucher",
        code: 44,
        machine: "amount_exceeds_max",
    },
    ErrorCode {
        contract: "voucher",
        code: 45,
        machine: "price_changed",
    },
    ErrorCode {
        contract: "voucher",
        code: 46,
        machine: "token_amount_mismatch",
    },
    ErrorCode {
        contract: "voucher",
        code: 47,
        machine: "invalid_presence_threshold",
    },
    ErrorCode {
        contract: "voucher",
        code: 48,
        machine: "invalid_outcome_code",
    },
    ErrorCode {
        contract: "voucher",
        code: 49,
        machine: "co_funder_already_set",
    },
    ErrorCode {
        contract: "voucher",
        code: 50,
        machine: "invalid_co_funder_amount",
    },
    ErrorCode {
        contract: "voucher",
        code: 51,
        machine: "invalid_co_funder",
    },
    ErrorCode {
        contract: "voucher",
        code: 52,
        machine: "receipt_mint_failed",
    },
    ErrorCode {
        contract: "voucher",
        code: 53,
        machine: "invalid_dispute_bond",
    },
    ErrorCode {
        contract: "voucher",
        code: 54,
        machine: "invalid_expiry_warning_interval",
    },
    ErrorCode {
        contract: "voucher",
        code: 55,
        machine: "invalid_escrow_cap_warn_bps",
    },
    ErrorCode {
        contract: "voucher",
        code: 57,
        machine: "invalid_rounding_policy",
    },
    // ----- receipt -----
    ErrorCode {
        contract: "receipt",
        code: 1,
        machine: "already_initialized",
    },
    ErrorCode {
        contract: "receipt",
        code: 2,
        machine: "not_initialized",
    },
    ErrorCode {
        contract: "receipt",
        code: 3,
        machine: "not_authorized",
    },
    ErrorCode {
        contract: "receipt",
        code: 4,
        machine: "receipt_not_found",
    },
    ErrorCode {
        contract: "receipt",
        code: 5,
        machine: "receipt_exists",
    },
    ErrorCode {
        contract: "receipt",
        code: 6,
        machine: "invalid_amount",
    },
    ErrorCode {
        contract: "receipt",
        code: 7,
        machine: "no_pending_admin",
    },
    ErrorCode {
        contract: "receipt",
        code: 8,
        machine: "no_pending_minter",
    },
    ErrorCode {
        contract: "receipt",
        code: 9,
        machine: "math_overflow",
    },
    ErrorCode {
        contract: "receipt",
        code: 10,
        machine: "amount_split_mismatch",
    },
    ErrorCode {
        contract: "receipt",
        code: 11,
        machine: "batch_too_large",
    },
    // ----- faucet -----
    ErrorCode {
        contract: "faucet",
        code: 1,
        machine: "already_initialized",
    },
    ErrorCode {
        contract: "faucet",
        code: 2,
        machine: "not_initialized",
    },
    ErrorCode {
        contract: "faucet",
        code: 3,
        machine: "not_authorized",
    },
    ErrorCode {
        contract: "faucet",
        code: 4,
        machine: "invalid_amount",
    },
    ErrorCode {
        contract: "faucet",
        code: 5,
        machine: "cooling_down",
    },
    ErrorCode {
        contract: "faucet",
        code: 6,
        machine: "daily_cap_reached",
    },
    ErrorCode {
        contract: "faucet",
        code: 7,
        machine: "paused",
    },
    ErrorCode {
        contract: "faucet",
        code: 8,
        machine: "lifetime_cap_reached",
    },
    // ----- sponsor -----
    ErrorCode {
        contract: "sponsor",
        code: 1,
        machine: "already_initialized",
    },
    ErrorCode {
        contract: "sponsor",
        code: 2,
        machine: "not_initialized",
    },
    ErrorCode {
        contract: "sponsor",
        code: 3,
        machine: "not_authorized",
    },
    ErrorCode {
        contract: "sponsor",
        code: 4,
        machine: "invalid_amount",
    },
    ErrorCode {
        contract: "sponsor",
        code: 5,
        machine: "invalid_rules",
    },
    ErrorCode {
        contract: "sponsor",
        code: 6,
        machine: "rules_not_set",
    },
    ErrorCode {
        contract: "sponsor",
        code: 7,
        machine: "voucher_not_found",
    },
    ErrorCode {
        contract: "sponsor",
        code: 8,
        machine: "voucher_not_funded",
    },
    ErrorCode {
        contract: "sponsor",
        code: 9,
        machine: "voucher_expired",
    },
    ErrorCode {
        contract: "sponsor",
        code: 10,
        machine: "already_matched",
    },
    ErrorCode {
        contract: "sponsor",
        code: 11,
        machine: "self_match_not_allowed",
    },
    ErrorCode {
        contract: "sponsor",
        code: 12,
        machine: "country_not_eligible",
    },
    ErrorCode {
        contract: "sponsor",
        code: 13,
        machine: "service_not_eligible",
    },
    ErrorCode {
        contract: "sponsor",
        code: 14,
        machine: "voucher_too_new",
    },
    ErrorCode {
        contract: "sponsor",
        code: 15,
        machine: "voucher_too_small",
    },
    ErrorCode {
        contract: "sponsor",
        code: 16,
        machine: "match_below_price",
    },
    ErrorCode {
        contract: "sponsor",
        code: 17,
        machine: "budget_exhausted",
    },
    ErrorCode {
        contract: "sponsor",
        code: 18,
        machine: "withdraw_exceeds_budget",
    },
    ErrorCode {
        contract: "sponsor",
        code: 19,
        machine: "too_many_open_matches",
    },
    ErrorCode {
        contract: "sponsor",
        code: 20,
        machine: "paused",
    },
    ErrorCode {
        contract: "sponsor",
        code: 21,
        machine: "voucher_call_failed",
    },
    ErrorCode {
        contract: "sponsor",
        code: 22,
        machine: "provider_not_eligible",
    },
    ErrorCode {
        contract: "sponsor",
        code: 23,
        machine: "service_unavailable",
    },
    ErrorCode {
        contract: "sponsor",
        code: 24,
        machine: "match_too_small",
    },
    ErrorCode {
        contract: "sponsor",
        code: 25,
        machine: "math_overflow",
    },
    ErrorCode {
        contract: "sponsor",
        code: 26,
        machine: "cap_exceeded",
    },
    ErrorCode {
        contract: "sponsor",
        code: 27,
        machine: "no_pending_admin",
    },
];

/// Look up the machine string for a contract error.
pub fn error_machine_string(contract: &str, code: u32) -> Option<&'static str> {
    ERROR_CODES
        .iter()
        .find(|e| e.contract == contract && e.code == code)
        .map(|e| e.machine)
}
