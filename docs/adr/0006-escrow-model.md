---
title: "0006 — Funds sit in per-voucher escrow until care is delivered"
parent: Architecture decision records
nav_order: 6
---

# 0006 — Funds sit in per-voucher escrow until care is delivered

- **Status:** Accepted
- **Date:** 2026-12-23
- **Decision area:** contracts

## Context

A funder sends money for a specific clinic and a specific service. The
question is what happens to that money between the transaction and the moment
care is confirmed. The two easy shapes are both wrong for this product: the
platform can hold the money in its own account and pay the clinic later, or the
funder can send it straight to the clinic and trust it to provide the care or
refund it.

The first makes the platform a custodian with a solvency question and a
withdrawal queue. The second gives the funder no recourse if the clinic never
delivers, and depends on the clinic's willingness to return funds. The protocol
needs the money to be committed enough to pay a clinic that delivers, but
recoverable when care does not happen.

## Decision

Each voucher escrows its own amount in the voucher contract against the
provider, service, expiry and beneficiary reference recorded on it. There is no
general balance to spend anywhere else; [ADR 0004](0004-no-general-balance.md)
explains why the contract has no `deposit` or `withdraw` path.

- `create_voucher` (and `create_voucher_with_options`, `create_voucher_at_price`)
  moves the amount from the funder into the contract in the same call that
  writes the voucher. The funder need not be the patient.
- `claim` / `claim_with_proof` marks the patient as presented. `decline` or
  `release_claim` returns an unserved claim to a state where it can be funded
  again, claimed again or refunded.
- `attest` confirms delivery and opens the funder's dispute window. Settlement
  is not immediate: `settle` is permissionless after the window closes.
- `pay_out` pays the stored provider the net amount, the stored attester their
  share of the fee, and the fee account the rest. `pay_back` returns the full
  amount to the funder (and the co-funder, if any) with no fee. Every payout
  reads its recipients and amounts from the stored voucher and config, never
  from the caller.
- Transfers are checked against the escrow balance before and after the token
  call. A token that refuses the transfer or moves a different amount fails
  the call and leaves the voucher state and balances unchanged.
- A second funder may add one co-funded share to a still-`Funded` voucher with
  `add_co_funder`. The clinic is paid against the combined amount, and a refund
  returns each funder's share.
- `redirect` and `reassign` can change the provider or the beneficiary
  reference only while the voucher is still `Funded`; `reduce_amount` returns
  an overpayment only in that same state. Once care is claimed, the provider,
  amount and reference are fixed.

## Consequences

- Money can leave escrow only to the provider named on the voucher, the funder
  (or co-funder) who paid, and the fee split carved out of the provider's
  amount. A compromised admin key cannot drain a float because there is no
  float.
- A clinic never needs the funder or an operator to settle; a funder can
  recover an expired voucher or one whose clinic is no longer active without
  the clinic's cooperation. Both paths are permissionless ([ADR 0002](0002-settle-and-refund-are-permissionless.md)).
- The contract holds one pooled token balance at its address, while per-voucher
  accounting (`open_escrow`) tracks what that balance is committed to.
  `escrow_summary` exposes both so a mismatch is visible.
- Rent is per voucher, not per account balance. A funder with several planned
  visits creates several vouchers, and there is no way to top up a voucher
  after the clinic claims it.
- Tokens sent directly to the contract address are not credited to any voucher
  and cannot be withdrawn. Integrators must not treat the contract as a
  wallet.

## Alternatives rejected

- **Platform custody: collect from funders, pay clinics from the platform
  account.** Simple to operate and to refund, but makes the platform a
  custodian with solvency and key-custody obligations, and purpose-binding
  becomes a database rule instead of a contract rule.
- **Direct payment to the clinic with a voluntary refund.** Removes escrow
  complexity, but a clinic that does not deliver keeps the money unless it
  chooses to return it. That is the failure mode the product exists to avoid.
- **A shared escrow pool with per-provider accounting.** Fewer storage entries
  and cheaper for repeat funders, but one provider's shortfall or a bug in the
  accounting can touch another provider's funds, and the contract gains a
  spendable float by another name.
- **Release funds at attestation without a dispute window.** Faster for the
  clinic, but leaves the funder no on-chain way to contest a false attestation.
  The window is the cost of keeping a human check between confirmation and
  payout.
- **Hold funds in a separate Stellar account per voucher.** Gives per-voucher
  isolation at the account level, but multiplies key management and accounts
  for every voucher and makes permissionless settlement harder to coordinate.
