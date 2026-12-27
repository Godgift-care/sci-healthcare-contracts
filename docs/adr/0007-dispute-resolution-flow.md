---
title: "0007 — Disputes are resolved by a narrowly scoped admin"
parent: Architecture decision records
nav_order: 7
---

# 0007 — Disputes are resolved by a narrowly scoped admin

- **Status:** Accepted
- **Date:** 2026-12-23
- **Decision area:** contracts, operations

## Context

Whether care happened is an off-chain fact. An attester confirms it, but an
attester can be wrong, a clinic can attest care that was not delivered, and a
funder can dispute care that was. The contract cannot inspect a medical record
or interview the parties, so some decisions cannot be automated on chain.

Doing nothing means an honest clinic waits forever on a disputed voucher. Letting
the admin move funds freely turns the protocol into a custodian with an
arbitrary payout key. The protocol needs a way out of a disagreement that is
bounded enough that a compromised or careless admin cannot take funds beyond
the voucher in dispute.

## Decision

The dispute path has three parts: a time-bounded funder challenge, a bounded
admin resolution, and a permissionless fallback if the admin does not act.

- **Funder challenge.** `dispute(funder, voucher_id, reason_code)` is available
  while the voucher is `Claimed` or `Attested`, and for `Attested` only until
  the voucher's `dispute_deadline` (the dispute window opened by `attest`). The
  dispute moves the voucher to `Disputed` and records `disputed_at`. When a
  dispute bond is configured, the funder also posts it into escrow.
- **Provider response.** `respond_to_dispute(provider, voucher_id,
  response_code)` lets the provider record one nonzero response while the
  voucher is `Disputed`. This is information for the resolver, not a transfer.
- **Admin resolution.** `resolve_dispute(admin, voucher_id, refund_funder)`
  sends the whole voucher to either the funder or the provider. `resolve_split`
  takes a gross `to_provider` between `0` and the voucher amount and divides it
  between the clinic (net of fee), the fee account and the funder. Both require
  the stored admin's signature and only accept a voucher in `Disputed` state.
  They cannot name a different recipient: every address comes from the voucher
  and the protocol config. A bond follows the same split between the funder and
  the clinic.
- **Fallback.** `refund` is permissionless. A `Disputed` voucher whose
  `disputed_at` is older than `DISPUTE_RESOLUTION_SECS` (30 days) can be
  refunded to the funder by anyone, and a bond posted with that dispute returns
  in full. An unresolved dispute cannot freeze funds indefinitely.
- **Handover.** The admin role is moved through the two-step `propose_admin` /
  `accept_admin` handover so a typo cannot strand resolution. On mainnet the
  admin is expected to be a 2-of-3 multisig, as the mainnet checklist requires.

The resolution calls publish `dispute_resolved` with the split and emit the
normal payout event. A full refund also records an upheld dispute against the
attester in the registry (best effort), and `resolve_split` mints a receipt only
when the clinic is paid something.

## Consequences

- An admin key compromise can misdirect the funds of vouchers that are in
  `Disputed` state, but cannot touch `Funded`, `Claimed`, `Attested` or
  `Settled` vouchers and cannot send funds to an address other than the
  voucher's own parties and fee account.
- Resolution is a human decision and the protocol's trust model says so
  plainly. The security of funds in dispute depends on the admin's key custody
  and judgement, not on the contract alone.
- A provider can be paid or a funder refunded without waiting for the admin if
  the dispute is never resolved, at the cost of a 30-day delay.
- Disputes can be opened on a `Claimed` voucher even before attestation, which
  covers a clinic that claimed and then disappeared. The claim grace period and
  the dispute fallback both bound how long any voucher can stay stuck.
- The dispute bond is a deterrent, not a fee: it returns when the funder wins
  or the dispute goes unresolved, and goes to the clinic when the dispute is
  rejected. It is off by default and capped at 10% of the voucher.

## Alternatives rejected

- **Admin can move escrow at any time, not only in `Disputed`.** Simpler to
  operate, but makes every voucher dependent on an admin key and removes the
  guarantee that settled or uncontested care is final.
- **Admin can refund to any address.** Useful for recovering a mistyped
  destination, but turns the admin into a custodian who can extract funds from
  any disputed voucher. The voucher's stored parties are the only destinations.
- **Let the funder veto any attestation without a time limit.** Protects a
  careful funder, but lets a funder hold a clinic's payment indefinitely after
  care is delivered. The dispute window and the 30-day fallback bound this.
- **Automatic resolution by an on-chain vote or oracle.** Removes the trusted
  human, but creates a new trust set (voters or oracle operators) with an
  incentive to collude, and the evidence is still off chain. A vote also has
  liveness and governance costs that the narrow single-dispute decision does
  not need.
- **No fallback when the admin does not act.** Cheaper to build, but one lost
  admin key or one inactive admin would lock every disputed voucher forever.
