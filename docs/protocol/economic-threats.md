---
title: Economic threat model
nav_order: 6
---

# Economic threat model

The [trust model](trust.md) is about safety: who can steal or misdirect funds.
This page is about economic abuse: attacks that cost the protocol or other
users money or resources without ever breaking a safety guarantee. Every
guarantee in the trust model can hold while an attacker still drains gas,
rent or attention through sheer volume. This page lists the attacks that
matter and maps each to its mitigation, or records that the risk is accepted
and why.

## Dust: many tiny vouchers

**Attack.** Fund a very large number of vouchers for the smallest amount the
token allows (one stroop, or a few). Each voucher is cheap to create and
cheap to let expire or refund, but each one occupies a `Voucher(id)`
persistent ledger entry, extends the contract instance TTL on every write,
and adds one more read to any index that pages over it. At scale this is a
storage-rent and ledger-bloat attack, not a theft: no fee is ever large
enough on a dust voucher to be worth stealing, but the write itself still
costs the network and the protocol rent.

**Why it is attractive.** Unlike a normal attack, dust costs the attacker as
little as it costs the protocol — there is no capital at risk, only the
token's minimum transferable unit times however many vouchers the attacker
is willing to submit.

**Mitigation.**

- *Implemented:* every persistent write pays rent (`PERSISTENT_TTL_THRESHOLD`
  / `PERSISTENT_TTL_EXTEND` in `sci-common`), so a dust voucher is not free —
  it is merely cheap. An attacker bears a real, linear cost per voucher, even
  though that cost does not scale with the harm caused.
- *Implemented:* `receipts_of_provider`, `list_providers` and similar paged
  reads cap one call's page size (`MAX_RECEIPTS_PAGE`, `MAX_PROVIDERS_PAGE`),
  so a long dust-inflated index cannot be used to force one call over the
  host's resource limits; it can only be slower to page through.
- *Proposed, not yet implemented (#96):* a configurable minimum voucher
  amount, enforced at `create_voucher` and `create_voucher_with_options`,
  below which funding is rejected outright. This is the direct fix: it
  removes the dust voucher as an option rather than only taxing it. Tracked
  as its own issue because the right floor is a product decision (it must
  stay below the cheapest real service price) rather than a purely technical
  one.
- *Accepted risk, for now:* until #96 lands, a determined attacker can still
  write an unbounded number of small-but-not-free entries over time. The
  per-entry rent cost and the page caps keep any single call bounded and keep
  the cost linear in the attacker's spend, which is judged sufficient until a
  real instance of this attack is observed in production.

## Fee rounding: grinding for a zero-fee voucher

**Attack.** The protocol fee is `amount * fee_bps / 10_000`, truncated
towards zero (see [Economics](economics.md#the-fee)). At the production
`fee_bps = 100` (1%), any `amount` under 100 base units rounds the fee down
to zero. A funder who structures payment as many sub-100-unit vouchers
instead of one larger one pays no fee at all on any of them, while the
clinic still settles each one and the protocol still does the ledger work
for each.

**Why it is attractive.** It costs the attacker nothing beyond the dust cost
above, and unlike dust it has a direct financial motive: the fee is the
protocol's only revenue, so splitting payments below the rounding floor is a
way to use the protocol for free.

**Mitigation.**

- *Implemented:* truncation already favours the clinic over the protocol on
  every voucher, by design (see Economics) — this attack is a side effect of
  that choice, not a bug in it, and the protocol accepts losing fee revenue
  on genuinely small, legitimate vouchers (the worked example in Economics
  is a $1.00 malaria test paying $0.01; plenty of real care is this cheap).
  The question is only whether an attacker can *force* every voucher below
  the floor.
- *Proposed, not yet implemented (#95):* a no-fee threshold below which a
  voucher is intentionally fee-free, paired with the minimum voucher amount
  from #96 set at or above the point where `fee_bps` stops rounding to zero.
  Once the minimum amount is enforced, grinding below the rounding floor
  requires going below the minimum amount too, and the two together close
  this gap: either a voucher is below the no-fee threshold by design (and
  the protocol is deliberately not charging it), or it is above the minimum
  and large enough that `fee_bps` no longer rounds away.
- *Accepted risk, for now:* until both land, fee-grinding below the rounding
  floor is possible and is treated as an accepted revenue leak rather than a
  safety issue — it cannot move funds anywhere they should not go, and the
  amount at stake per voucher is, by construction, smaller than the dust
  floor the network rent already taxes.

## Dispute spam

**Attack.** `dispute` is available to the funder on any `Claimed` or
`Attested` voucher within its window, and costs nothing beyond one
transaction. A funder (or a clinic's competitor funding through a throwaway
identity) can dispute every voucher reaching a target clinic, whether or not
the care was actually in question. Each dispute moves the voucher to
`Disputed`, which — per the [trust model](trust.md) — freezes it until an
admin resolves it or 30 days pass (`DISPUTE_RESOLUTION_SECS`). At scale this
either consumes admin attention one dispute at a time or ties up a clinic's
pending settlements for a month each, with no cost to the funder beyond the
one transaction that opened each dispute.

**Why it is attractive.** Disputing is unilateral and free relative to the
damage it can do to a clinic's cash flow and reputation: it needs no evidence
and no stake, and the clinic has no way to pre-empt it.

**Mitigation.**

- *Implemented:* a clinic can respond to a dispute (`response_code`) so the
  admin has the clinic's side before resolving, which bounds how costly a
  spam wave is to review — the admin triages responded disputes first rather
  than chasing the clinic for context on each one.
- *Implemented:* the 30-day automatic refund (`DISPUTE_RESOLUTION_SECS`)
  bounds how long funds can be frozen by an unresolved dispute, spam or not —
  it is a ceiling on the damage, not a deterrent to opening one.
- *Proposed, not yet implemented:* a dispute bond — a small amount the
  funder escrows when opening a dispute, returned if the dispute is upheld
  and forfeited (to the clinic, or burned) if it is not. This is the direct
  deterrent: it turns "free to dispute" into "costs something to dispute
  frivolously," proportional to how often a given funder's disputes turn out
  to be unfounded. No issue number is tracked for this yet; raising one is
  the next step before implementation starts.
- *Accepted risk, for now:* until a dispute bond exists, dispute spam is
  possible and its cost is accepted as the price of a dispute mechanism with
  no gatekeeping — the alternative, requiring evidence or a bond before any
  dispute can be opened at all, would also make it harder for a funder with a
  genuine grievance to be heard, which is judged the worse failure mode for
  a protocol whose whole point is protecting that funder.

## Summary

| Attack | Status | Mitigation |
| --- | --- | --- |
| Dust: many tiny vouchers | Partially mitigated | Persistent-entry rent (implemented); paged reads capped (implemented); minimum voucher amount (#96, proposed) |
| Fee rounding / fee-griefing | Accepted risk | Truncation favours the clinic by design (implemented); minimum amount + no-fee threshold (#96, #95, proposed) |
| Dispute spam | Partially mitigated | Clinic response (implemented); 30-day auto-refund ceiling (implemented); dispute bond (proposed, not yet tracked) |

None of these attacks move funds anywhere the [trust model](trust.md) does
not already allow them to go — the worst any of them does is waste ledger
space, waive fee revenue, or freeze a clinic's cash flow for up to 30 days.
That is why none of them are safety issues, and why the mitigations above
are prioritised by cost to the protocol rather than treated as blocking.
