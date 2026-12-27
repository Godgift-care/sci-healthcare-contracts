//! State-machine fuzzer for the dispute flow.
//!
//! Explores random sequences of voucher lifecycle actions to prove that no
//! sequence leaves a voucher stuck in a non-terminal state forever, and that
//! every terminal voucher has released its escrow.

use super::*;

/// Actions the fuzzer can attempt on a voucher.
#[derive(Clone, Copy, Debug)]
enum Action {
    Claim,
    Attest,
    Settle,
    Dispute,
    ResolveRefund,
    ResolveUphold,
    ResolveSplit,
    Refund,
    AdvanceTime,
}

const ALL_ACTIONS: [Action; 9] = [
    Action::Claim,
    Action::Attest,
    Action::Settle,
    Action::Dispute,
    Action::ResolveRefund,
    Action::ResolveUphold,
    Action::ResolveSplit,
    Action::Refund,
    Action::AdvanceTime,
];

fn run_sequence(actions: &[Action]) -> VoucherStatus {
    let f = setup();
    let id = fund(&f);

    for action in actions {
        let result = match action {
            Action::Claim => f.voucher.try_claim(&f.provider, &id),
            Action::Attest => f.voucher.try_attest(&f.attester, &id),
            Action::Settle => f.voucher.try_settle(&id),
            Action::Dispute => f.voucher.try_dispute(&f.funder, &id, &1u32),
            Action::ResolveRefund => f.voucher.try_resolve_dispute(&f.admin, &id, &true),
            Action::ResolveUphold => f.voucher.try_resolve_dispute(&f.admin, &id, &false),
            Action::ResolveSplit => {
                f.voucher
                    .try_resolve_split(&f.admin, &id, &(CONSULT_PRICE / 2))
            }
            Action::Refund => f.voucher.try_refund(&id),
            Action::AdvanceTime => {
                advance(&f.env, 31 * 24 * 60 * 60);
                continue;
            }
        };
        let _ = result;
    }

    f.voucher.get_voucher(&id).status
}

fn is_terminal(status: VoucherStatus) -> bool {
    matches!(status, VoucherStatus::Settled | VoucherStatus::Refunded)
}

/// Deterministic pseudo-random generator (xorshift32) for reproducibility.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn pick(&mut self, len: usize) -> usize {
        (self.next() as usize) % len
    }
}

#[test]
fn no_stuck_states_in_random_sequences() {
    let mut rng = Rng(0xDEAD_BEEF);
    let mut stuck_count = 0;

    for _ in 0..200 {
        let seq_len = 3 + rng.pick(8);
        let actions: std::vec::Vec<Action> = (0..seq_len)
            .map(|_| ALL_ACTIONS[rng.pick(ALL_ACTIONS.len())])
            .collect();

        let status = run_sequence(&actions);

        if !is_terminal(status) {
            // A non-terminal voucher must be reachable to a terminal state.
            // Try all possible completions to verify it can reach terminal.
            let can_complete = try_complete(&actions, status);
            assert!(
                can_complete,
                "voucher stuck in {status:?} after {actions:?} — no completion leads to a terminal state"
            );
            stuck_count += 1;
        }
    }

    // Sanity: at least some sequences ended in a terminal state directly.
    assert!(
        stuck_count < 200,
        "every random sequence was non-terminal — the fuzzer is broken"
    );
}

/// Given that a voucher is in `status` after `prefix`, tries canonical
/// completions to verify it can reach a terminal state.
fn try_complete(prefix: &[Action], status: VoucherStatus) -> bool {
    let completions: &[&[Action]] = match status {
        VoucherStatus::Funded => &[
            &[Action::AdvanceTime, Action::Refund],
            &[
                Action::Claim,
                Action::Attest,
                Action::AdvanceTime,
                Action::Settle,
            ],
        ],
        VoucherStatus::Claimed => &[
            &[Action::Attest, Action::AdvanceTime, Action::Settle],
            &[Action::Dispute, Action::ResolveRefund],
            &[Action::AdvanceTime, Action::AdvanceTime, Action::Refund],
        ],
        VoucherStatus::Attested => &[
            &[Action::AdvanceTime, Action::Settle],
            &[Action::Dispute, Action::ResolveRefund],
        ],
        VoucherStatus::Disputed => &[
            &[Action::ResolveRefund],
            &[Action::ResolveUphold],
            &[Action::ResolveSplit],
        ],
        VoucherStatus::Settled | VoucherStatus::Refunded => return true,
    };

    for suffix in completions {
        let mut full: std::vec::Vec<Action> = prefix.to_vec();
        full.extend_from_slice(suffix);
        let result = run_sequence(&full);
        if is_terminal(result) {
            return true;
        }
    }
    false
}

#[test]
fn every_terminal_voucher_drains_escrow() {
    let terminal_paths: &[&[Action]] = &[
        // Settle via happy path
        &[
            Action::Claim,
            Action::Attest,
            Action::AdvanceTime,
            Action::Settle,
        ],
        // Refund expired funded voucher
        &[Action::AdvanceTime, Action::Refund],
        // Dispute then refund
        &[Action::Claim, Action::Dispute, Action::ResolveRefund],
        // Dispute then uphold (settle)
        &[Action::Claim, Action::Dispute, Action::ResolveUphold],
        // Dispute after attestation, then resolve split
        &[
            Action::Claim,
            Action::Attest,
            Action::Dispute,
            Action::ResolveSplit,
        ],
        // Refund claimed but unattested after expiry + grace
        &[
            Action::Claim,
            Action::AdvanceTime,
            Action::AdvanceTime,
            Action::Refund,
        ],
    ];

    for path in terminal_paths {
        let f = setup();
        let id = fund(&f);

        for action in *path {
            let result = match action {
                Action::Claim => f.voucher.try_claim(&f.provider, &id),
                Action::Attest => f.voucher.try_attest(&f.attester, &id),
                Action::Settle => f.voucher.try_settle(&id),
                Action::Dispute => f.voucher.try_dispute(&f.funder, &id, &1u32),
                Action::ResolveRefund => f.voucher.try_resolve_dispute(&f.admin, &id, &true),
                Action::ResolveUphold => f.voucher.try_resolve_dispute(&f.admin, &id, &false),
                Action::ResolveSplit => {
                    f.voucher
                        .try_resolve_split(&f.admin, &id, &(CONSULT_PRICE / 2))
                }
                Action::Refund => f.voucher.try_refund(&id),
                Action::AdvanceTime => {
                    advance(&f.env, 31 * 24 * 60 * 60);
                    continue;
                }
            };
            let _ = result;
        }

        let v = f.voucher.get_voucher(&id);
        assert!(
            is_terminal(v.status),
            "path {path:?} did not reach a terminal state: {:?}",
            v.status
        );

        let escrow_balance = f.token.balance(&f.voucher.address);
        assert_eq!(
            escrow_balance, 0,
            "escrow not drained after {path:?}: balance = {escrow_balance}"
        );
    }
}
