#!/usr/bin/env bash
#
# The judge demo: deploys this commit's contracts to Stellar testnet with
# fresh Friendbot accounts and runs both outcomes of a care voucher on
# chain, printing every transaction hash as it goes.
#
# Usage:  ./scripts/demo.sh
#
#   1. A funder (say, a relative abroad) escrows 3 USDC for one outpatient
#      consult at one clinic. The voucher carries only a hash of the
#      patient reference, never a name or diagnosis.
#   2. The clinic claims it and an independent attester confirms delivery.
#   3. Settling before the dispute window closes is refused by the
#      contract; once it closes, settlement pays the clinic, the attester
#      and the protocol fee, and the receipt book mints a care receipt.
#   4. A second voucher is disputed by the funder, and the dispute
#      resolution returns the escrow to the funder, never to anyone else.
#
# Requires: stellar CLI >= 27, Rust (rust-toolchain.toml installs 1.96 with
# the wasm32v1-none target), wasm-opt (binaryen), curl. Nothing to
# configure, no secrets: every account is created on the spot and funded
# by Friendbot. Takes about five minutes, most of it the first build.
#
# Output: demo-out/<run>/receipt.json (contract ids, tx hashes, balances)
# and an explorer link for every transaction.
#
# Environment (all optional):
#   DEMO_WINDOW    dispute window in seconds for this deployment (default 20)
#   DEMO_OUT       output directory (default demo-out/<timestamp>)
#   STELLAR_RPC_URL / Friendbot: the public testnet endpoints are used.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/lib.sh
source "$ROOT/scripts/lib.sh"

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  sed -n '2,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
  exit 0
fi

NETWORK=testnet
FRIENDBOT="https://friendbot.stellar.org"
EXPLORER="https://stellar.expert/explorer/testnet"
WINDOW="${DEMO_WINDOW:-20}"
RUN="$(date -u +%Y%m%d-%H%M%S)"
OUT="${DEMO_OUT:-$ROOT/demo-out/$RUN}"
PREFIX="sci-demo-$RUN"
mkdir -p "$OUT"
LOG="$OUT/demo.log"
: >"$LOG"
TXS="$OUT/transactions.tsv"
: >"$TXS"

require_command stellar "Install the Stellar CLI: https://developers.stellar.org/docs/tools/cli"
require_command cargo "Install Rust: https://rustup.rs"
require_command wasm-opt "Install binaryen (https://github.com/WebAssembly/binaryen/releases) or 'cargo install wasm-opt'."
require_command curl
grep -qx testnet < <(stellar network ls 2>/dev/null) ||
  die "the stellar CLI has no 'testnet' network configured; run: stellar network use testnet"

# ---------------------------------------------------------------- helpers

# Every on-chain write goes through `tx`, which records the hash the CLI
# signed. The CLI logs "Signing transaction: <hash>" on stderr.
tx() {
  local label="$1"
  shift
  local err="$OUT/.stderr" result hash
  if ! result="$(stellar contract invoke --network "$NETWORK" "$@" 2>"$err")"; then
    cat "$err" >&2
    die "$label failed"
  fi
  cat "$err" >>"$LOG"
  hash="$(grep -oE 'Signing transaction: [0-9a-f]{64}' "$err" | tail -1 | awk '{print $3}')"
  [ -n "$hash" ] || die "$label: no transaction hash in the CLI output"
  printf '%s\t%s\n' "$label" "$hash" >>"$TXS"
  printf '  %-44s %s/tx/%s\n' "$label" "$EXPLORER" "$hash"
  LAST_RESULT="$result"
}

# A read: simulated only, nothing is sent.
view() {
  stellar contract invoke --network "$NETWORK" --send=no "$@" 2>>"$LOG"
}

usdc() { view --id "$USDC_CONTRACT_ID" --source-account "$ADMIN" -- balance --id "$1" | tr -d '"'; }
fmt_usdc() { awk -v s="$1" 'BEGIN { printf "%.4f USDC", s / 10000000 }'; }
voucher_status() {
  view --id "$VOUCHER_CONTRACT_ID" --source-account "$ADMIN" -- get_voucher --voucher_id "$1" |
    grep -oE '"status":"?[A-Za-z0-9]+' | head -1 | sed 's/.*://; s/"//g' |
    sed 's/^0$/Funded/; s/^1$/Claimed/; s/^2$/Attested/; s/^3$/Settled/; s/^4$/Disputed/; s/^5$/Refunded/'
}

new_account() {
  local name="$PREFIX-$1"
  stellar keys generate "$name" --network "$NETWORK" >/dev/null 2>>"$LOG" ||
    die "could not create the $1 key"
  local addr
  addr="$(stellar keys address "$name")"
  curl -fsS --retry 5 --retry-delay 2 "$FRIENDBOT/?addr=$addr" >/dev/null ||
    die "Friendbot did not fund $addr"
  printf '  %-9s %s\n' "$1" "$addr" >&2
  printf '%s' "$addr"
}

# ------------------------------------------------------------- accounts

say "Creating five testnet accounts with Friendbot"
ADMIN="$PREFIX-admin"
ISSUER="$PREFIX-issuer"
CLINIC_ID="$PREFIX-clinic"
ATTESTER_ID="$PREFIX-attester"
FUNDER_ID="$PREFIX-funder"
ADMIN_ADDR="$(new_account admin)"
ISSUER_ADDR="$(new_account issuer)"
CLINIC="$(new_account clinic)"
ATTESTER="$(new_account attester)"
FUNDER="$(new_account funder)"

# ---------------------------------------------------------------- deploy

say "Building and deploying this commit's contracts (log: $LOG)"
ADMIN="$ADMIN" ISSUER="$ISSUER" DISPUTE_WINDOW="$WINDOW" DEPLOY_OUT="$OUT/deployment.env" \
  "$ROOT/scripts/deploy.sh" "$NETWORK" >>"$LOG" 2>&1 || {
  tail -30 "$LOG" >&2
  die "deploy.sh failed"
}
set -a
# shellcheck disable=SC1091
source "$OUT/deployment.env"
set +a
printf '  %-9s %s/contract/%s\n' registry "$EXPLORER" "$REGISTRY_CONTRACT_ID" \
  voucher "$EXPLORER" "$VOUCHER_CONTRACT_ID" receipt "$EXPLORER" "$RECEIPT_CONTRACT_ID" \
  sponsor "$EXPLORER" "$SPONSOR_CONTRACT_ID" USDC "$EXPLORER" "$USDC_CONTRACT_ID"
printf '  wasm sizes: %s\n' "$(cd "$ROOT/dist" && wc -c sci_*.wasm | awk '$2 != "total" {printf "%s %s  ", $2, $1}')"

# ----------------------------------------------------------------- setup

say "Trustlines and test USDC"
for who in "$FUNDER_ID" "$CLINIC_ID" "$ATTESTER_ID" "$ADMIN"; do
  stellar tx new change-trust --source-account "$who" --network "$NETWORK" \
    --line "USDC:$ISSUER_ADDR" >>"$LOG" 2>&1 || die "trustline for $who failed"
done
echo "  funder, clinic, attester and fee account trust USDC:$ISSUER_ADDR"
tx "issuer mints 10 USDC to the funder" --id "$USDC_CONTRACT_ID" --source-account "$ISSUER" \
  -- mint --to "$FUNDER" --amount 100000000

say "Onboarding a clinic and an attester"
tx "clinic registers (pending)" --id "$REGISTRY_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- register_provider --owner "$CLINIC" --name "Ikeja General Clinic" --country NG --category 0
tx "admin verifies the clinic (active)" --id "$REGISTRY_CONTRACT_ID" --source-account "$ADMIN" \
  -- set_provider_status --caller "$ADMIN_ADDR" --provider_addr "$CLINIC" --status 1 --reason_code 1
tx "clinic lists service 101 at 3 USDC" --id "$REGISTRY_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- upsert_service --provider_addr "$CLINIC" --code 101 --label "Outpatient consult" --price 30000000
tx "clinic lists service 202 at 1 USDC" --id "$REGISTRY_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- upsert_service --provider_addr "$CLINIC" --code 202 --label "Malaria rapid test" --price 10000000
tx "admin authorises an independent attester" --id "$REGISTRY_CONTRACT_ID" --source-account "$ADMIN" \
  -- add_attester --admin "$ADMIN_ADDR" --attester "$ATTESTER"

# ------------------------------------------------- 1. care delivered, paid

BREF="$(printf 'patient-demo-%s' "$RUN" | sha256sum | cut -d' ' -f1)"
EXPIRY=$(($(date +%s) + 30 * 24 * 60 * 60))
FUNDER_START="$(usdc "$FUNDER")"

say "Story 1: care is delivered and the clinic is paid"
tx "funder escrows 3 USDC for service 101" --id "$VOUCHER_CONTRACT_ID" --source-account "$FUNDER_ID" \
  -- create_voucher --funder "$FUNDER" --beneficiary_ref "$BREF" --provider "$CLINIC" \
  --service_code 101 --amount 30000000 --expires_at "$EXPIRY"
V1="$(printf '%s' "$LAST_RESULT" | tr -d '"')"
echo "  voucher #$V1 holds 3 USDC; on chain the patient is only sha256 ${BREF:0:16}..."
tx "clinic claims voucher #$V1" --id "$VOUCHER_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- claim --provider "$CLINIC" --voucher_id "$V1"
tx "attester confirms the consult happened" --id "$VOUCHER_CONTRACT_ID" --source-account "$ATTESTER_ID" \
  -- attest --attester "$ATTESTER" --voucher_id "$V1"

if stellar contract invoke --network "$NETWORK" --id "$VOUCHER_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- settle --voucher_id "$V1" >>"$LOG" 2>&1; then
  die "settle succeeded inside the dispute window; the contract should have refused it"
fi
echo "  settle inside the ${WINDOW}s dispute window: refused by the contract (funds stay in escrow)"

CLINIC_BEFORE="$(usdc "$CLINIC")"
ATTESTER_BEFORE="$(usdc "$ATTESTER")"
FEE_BEFORE="$(usdc "$ADMIN_ADDR")"
printf '  waiting %ss for the dispute window to close' "$((WINDOW + 10))"
for _ in $(seq $(((WINDOW + 10) / 5))); do
  sleep 5
  printf '.'
done
echo
tx "anyone settles voucher #$V1" --id "$VOUCHER_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- settle --voucher_id "$V1"
CLINIC_PAID=$(($(usdc "$CLINIC") - CLINIC_BEFORE))
ATTESTER_PAID=$(($(usdc "$ATTESTER") - ATTESTER_BEFORE))
FEE_PAID=$(($(usdc "$ADMIN_ADDR") - FEE_BEFORE))
echo "  clinic received   $(fmt_usdc "$CLINIC_PAID")"
echo "  attester received $(fmt_usdc "$ATTESTER_PAID")"
echo "  protocol fee      $(fmt_usdc "$FEE_PAID")"
V1_STATUS="$(voucher_status "$V1")"
echo "  voucher #$V1 status: $V1_STATUS"
RECEIPT_JSON="$(view --id "$RECEIPT_CONTRACT_ID" --source-account "$ADMIN" -- get_receipt --voucher_id "$V1")"
echo "  care receipt minted: $RECEIPT_JSON" | cut -c1-200

# --------------------------------------------- 2. disputed, money goes back

say "Story 2: the funder disputes and gets the money back"
tx "funder escrows 1 USDC for service 202" --id "$VOUCHER_CONTRACT_ID" --source-account "$FUNDER_ID" \
  -- create_voucher --funder "$FUNDER" --beneficiary_ref "$BREF" --provider "$CLINIC" \
  --service_code 202 --amount 10000000 --expires_at "$EXPIRY"
V2="$(printf '%s' "$LAST_RESULT" | tr -d '"')"
tx "clinic claims voucher #$V2" --id "$VOUCHER_CONTRACT_ID" --source-account "$CLINIC_ID" \
  -- claim --provider "$CLINIC" --voucher_id "$V2"
tx "attester attests voucher #$V2" --id "$VOUCHER_CONTRACT_ID" --source-account "$ATTESTER_ID" \
  -- attest --attester "$ATTESTER" --voucher_id "$V2"
tx "funder disputes inside the window" --id "$VOUCHER_CONTRACT_ID" --source-account "$FUNDER_ID" \
  -- dispute --funder "$FUNDER" --voucher_id "$V2" --reason_code 1
FUNDER_BEFORE_REFUND="$(usdc "$FUNDER")"
tx "admin upholds it: escrow back to funder" --id "$VOUCHER_CONTRACT_ID" --source-account "$ADMIN" \
  -- resolve_dispute --admin "$ADMIN_ADDR" --voucher_id "$V2" --refund_funder true
REFUNDED=$(($(usdc "$FUNDER") - FUNDER_BEFORE_REFUND))
V2_STATUS="$(voucher_status "$V2")"
echo "  funder got back $(fmt_usdc "$REFUNDED"); voucher #$V2 status: $V2_STATUS"

# ------------------------------------------------------------- solvency

ESCROW="$(view --id "$VOUCHER_CONTRACT_ID" --source-account "$ADMIN" -- escrow_summary)"
FUNDER_END="$(usdc "$FUNDER")"
say "Books balance"
echo "  escrow_summary (open escrow, token balance): $ESCROW"
echo "  funder spent $(fmt_usdc $((FUNDER_START - FUNDER_END))) in total: 3 USDC of delivered care, the disputed 1 USDC returned"

# --------------------------------------------------------------- receipt

{
  printf '{\n  "network": "testnet",\n  "run": "%s",\n  "commit": "%s",\n' \
    "$RUN" "$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || echo unknown)"
  printf '  "contracts": {"registry": "%s", "voucher": "%s", "receipt": "%s", "sponsor": "%s", "usdc": "%s"},\n' \
    "$REGISTRY_CONTRACT_ID" "$VOUCHER_CONTRACT_ID" "$RECEIPT_CONTRACT_ID" "$SPONSOR_CONTRACT_ID" "$USDC_CONTRACT_ID"
  printf '  "accounts": {"admin": "%s", "clinic": "%s", "attester": "%s", "funder": "%s"},\n' \
    "$ADMIN_ADDR" "$CLINIC" "$ATTESTER" "$FUNDER"
  printf '  "story1": {"voucher": %s, "status": "%s", "clinic_paid": %s, "attester_paid": %s, "fee": %s},\n' \
    "$V1" "$V1_STATUS" "$CLINIC_PAID" "$ATTESTER_PAID" "$FEE_PAID"
  printf '  "story2": {"voucher": %s, "status": "%s", "refunded": %s},\n' "$V2" "$V2_STATUS" "$REFUNDED"
  printf '  "transactions": [\n'
  awk -F'\t' '{printf "%s    {\"step\": \"%s\", \"hash\": \"%s\"}", (NR > 1 ? ",\n" : ""), $1, $2} END {print ""}' "$TXS"
  printf '  ]\n}\n'
} >"$OUT/receipt.json"

[ "$V1_STATUS" = "Settled" ] || die "voucher #$V1 ended as $V1_STATUS, expected Settled"
[ "$V2_STATUS" = "Refunded" ] || die "voucher #$V2 ended as $V2_STATUS, expected Refunded"
[ "$REFUNDED" = "10000000" ] || die "the funder got back $REFUNDED stroops, expected 10000000"
[ $((CLINIC_PAID + ATTESTER_PAID + FEE_PAID)) = "30000000" ] ||
  die "story 1 paid out $((CLINIC_PAID + ATTESTER_PAID + FEE_PAID)) stroops, expected exactly the 30000000 escrowed"

say "Demo complete: $(wc -l <"$TXS" | tr -d ' ') transactions on testnet"
echo "  every hash above opens on stellar.expert; the full record is $OUT/receipt.json"
