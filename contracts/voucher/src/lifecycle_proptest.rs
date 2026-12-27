#![cfg(test)]

//! Property-based tests for the voucher lifecycle state machine (#456).
//!
//! `proptest` generates random sequences of fund, claim, attest, settle,
//! dispute, refund and time advances. After every call the test checks two
//! things against an independent model of the allowed transitions:
//!
//! * a successful call must produce exactly the status that operation is
//!   allowed to produce from the previous status, and
//! * a refused call must leave the voucher's status unchanged.
//!
//! `Settled` and `Refunded` are terminal, so no later call may move a voucher
//! out of either state. Together these check that no illegal state transition
//! is reachable for any generated sequence.

extern crate std;

use proptest::prelude::*;
use soroban_sdk::{
    testutils::{Address as _, EnvTestConfig, Ledger as _},
    token, Address, BytesN, Env, String,
};
use std::vec::Vec as StdVec;

use crate::{VoucherEscrow, VoucherEscrowClient, VoucherStatus, DEFAULT_MAX_VOUCHER_AMOUNT};
use sci_receipt::{ReceiptBook, ReceiptBookClient};
use sci_registry::{ProviderCategory, ProviderStatus, Registry, RegistryClient};

const START_TIME: u64 = 1_700_000_000;
const DISPUTE_WINDOW: u64 = 72 * 60 * 60;
const FEE_BPS: u32 = 100;
const ATTESTER_SHARE_BPS: u32 = 50;
const SERVICE: u32 = 101;
const PRICE: i128 = 30_000_000;
const DAY: u64 = 24 * 60 * 60;
/// One property case creates many short-lived subsidy environments; none of
/// them belongs in `test_snapshots/`.
const NO_TEST_SNAPSHOT: EnvTestConfig = EnvTestConfig {
    capture_snapshot_at_drop: false,
};

#[derive(Clone, Debug)]
enum Op {
    Fund { overpay_bps: u32, expiry_secs: u64 },
    Claim(u32),
    Attest(u32),
    Settle(u32),
    Dispute(u32),
    Refund(u32),
    Advance { secs: u64 },
}

fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u32..=2_000, 1u64..=14 * DAY).prop_map(|(overpay_bps, expiry_secs)| Op::Fund {
            overpay_bps,
            expiry_secs,
        }),
        (0u32..10_000).prop_map(Op::Claim),
        (0u32..10_000).prop_map(Op::Attest),
        (0u32..10_000).prop_map(Op::Settle),
        (0u32..10_000).prop_map(Op::Dispute),
        (0u32..10_000).prop_map(Op::Refund),
        (0u64..=10 * DAY).prop_map(|secs| Op::Advance { secs }),
    ]
}

fn is_terminal(status: VoucherStatus) -> bool {
    matches!(status, VoucherStatus::Settled | VoucherStatus::Refunded)
}

/// Whether `op` is allowed to move a voucher from `prev` to `next`.
fn legal_transition(op: &Op, prev: VoucherStatus, next: VoucherStatus) -> bool {
    match op {
        Op::Claim(_) => prev == VoucherStatus::Funded && next == VoucherStatus::Claimed,
        Op::Attest(_) => prev == VoucherStatus::Claimed && next == VoucherStatus::Attested,
        Op::Settle(_) => prev == VoucherStatus::Attested && next == VoucherStatus::Settled,
        Op::Dispute(_) => {
            matches!(prev, VoucherStatus::Claimed | VoucherStatus::Attested)
                && next == VoucherStatus::Disputed
        }
        Op::Refund(_) => {
            matches!(
                prev,
                VoucherStatus::Funded | VoucherStatus::Claimed | VoucherStatus::Disputed
            ) && next == VoucherStatus::Refunded
        }
        Op::Fund { .. } | Op::Advance { .. } => false,
    }
}

struct Fixture {
    env: Env,
    voucher: VoucherEscrowClient<'static>,
    funder: Address,
    provider: Address,
    attester: Address,
    patient_salt: u16,
}

fn setup() -> Fixture {
    let mut env = Env::default();
    env.set_config(NO_TEST_SNAPSHOT);
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = START_TIME);

    let admin = Address::generate(&env);
    let funder = Address::generate(&env);
    let provider = Address::generate(&env);
    let attester = Address::generate(&env);
    let fee_account = Address::generate(&env);

    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_addr = sac.address();
    token::StellarAssetClient::new(&env, &token_addr).mint(&funder, &1_000_000_000_000i128);

    let registry_addr = env.register(Registry, ());
    let registry = RegistryClient::new(&env, &registry_addr);
    registry.initialize(&admin);

    let voucher_addr = env.register(VoucherEscrow, ());
    let voucher = VoucherEscrowClient::new(&env, &voucher_addr);

    let receipt_addr = env.register(ReceiptBook, ());
    let receipts = ReceiptBookClient::new(&env, &receipt_addr);
    receipts.initialize(&admin, &voucher_addr);

    voucher.initialize(
        &admin,
        &registry_addr,
        &receipt_addr,
        &token_addr,
        &DEFAULT_MAX_VOUCHER_AMOUNT,
        &DISPUTE_WINDOW,
        &FEE_BPS,
        &ATTESTER_SHARE_BPS,
        &fee_account,
    );

    registry.register_provider(
        &provider,
        &String::from_str(&env, "Property Test Clinic"),
        &String::from_str(&env, "NG"),
        &ProviderCategory::Clinic,
    );
    registry.set_provider_status(&admin, &provider, &ProviderStatus::Active, &1);
    registry.upsert_service(
        &provider,
        &SERVICE,
        &String::from_str(&env, "Outpatient consult"),
        &PRICE,
        &None::<String>,
    );
    registry.add_attester(&admin, &attester);
    registry.set_voucher_contract(&admin, &voucher_addr);

    Fixture {
        env,
        voucher,
        funder,
        provider,
        attester,
        patient_salt: 0,
    }
}

fn patient(env: &Env, salt: u16) -> BytesN<32> {
    let mut bytes = [7u8; 32];
    bytes[0] = (salt >> 8) as u8;
    bytes[1] = salt as u8;
    BytesN::from_array(env, &bytes)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn random_sequences_never_reach_an_illegal_voucher_transition(
        ops in prop::collection::vec(op_strategy(), 0..=24)
    ) {
        let mut f = setup();
        let mut ids: StdVec<u64> = StdVec::new();
        let mut statuses: StdVec<VoucherStatus> = StdVec::new();

        for (step, op) in ops.iter().enumerate() {
            match op {
                Op::Fund { overpay_bps, expiry_secs } => {
                    let amount = PRICE + (PRICE * i128::from(*overpay_bps)) / 10_000;
                    let expires_at = f.env.ledger().timestamp() + expiry_secs;
                    f.patient_salt = f.patient_salt.wrapping_add(1);
                    let res = f.voucher.try_create_voucher(
                        &f.funder,
                        &patient(&f.env, f.patient_salt),
                        &f.provider,
                        &SERVICE,
                        &amount,
                        &expires_at,
                    );
                    if let Ok(Ok(id)) = res {
                        let voucher = f.voucher.get_voucher(&id);
                        prop_assert_eq!(voucher.status, VoucherStatus::Funded);
                        prop_assert!(voucher.amount >= PRICE);
                        ids.push(id);
                        statuses.push(VoucherStatus::Funded);
                    }
                }
                Op::Advance { secs } => {
                    f.env.ledger().with_mut(|li| li.timestamp += secs);
                }
                _ => {
                    if ids.is_empty() {
                        continue;
                    }
                    let target_seed = match op {
                        Op::Claim(seed)
                        | Op::Attest(seed)
                        | Op::Settle(seed)
                        | Op::Dispute(seed)
                        | Op::Refund(seed) => *seed,
                        Op::Fund { .. } | Op::Advance { .. } => unreachable!(),
                    };
                    let index = (target_seed as usize + step) % ids.len();
                    let id = ids[index];
                    let prev = statuses[index];

                    let res = match op {
                        Op::Claim(_) => f.voucher.try_claim(&f.provider, &id),
                        Op::Attest(_) => f.voucher.try_attest(&f.attester, &id),
                        Op::Settle(_) => f.voucher.try_settle(&id),
                        Op::Dispute(_) => f.voucher.try_dispute(&f.funder, &id, &1u32),
                        Op::Refund(_) => f.voucher.try_refund(&id),
                        Op::Fund { .. } | Op::Advance { .. } => unreachable!(),
                    };
                    let succeeded = matches!(res, Ok(Ok(())));
                    let next = f.voucher.get_voucher(&id).status;

                    if is_terminal(prev) {
                        prop_assert!(
                            !succeeded,
                            "terminal status {:?} moved to {:?} on step {}",
                            prev,
                            next,
                            step
                        );
                    }
                    prop_assert_eq!(next, f.voucher.get_voucher(&id).status);
                    if succeeded {
                        prop_assert!(
                            legal_transition(op, prev, next),
                            "illegal transition {:?} -> {:?} from operation {:?}",
                            prev,
                            next,
                            op
                        );
                    } else {
                        prop_assert_eq!(
                            next,
                            prev,
                            "failed operation {:?} changed status",
                            op
                        );
                    }
                    statuses[index] = next;
                }
            }
        }
    }
}
