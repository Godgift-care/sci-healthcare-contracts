use soroban_sdk::{contracttype, Address, BytesN, Env, String, TryFromVal, Val, Vec};

use crate::{DataKey, Receipt, ReceiptError, SettlementDuration};

/// How a receipt is laid out in storage.
///
/// `Receipt` is a named struct, which the host encodes as an XDR map: every
/// field is stored with its name as a symbol key, so nine field names ride
/// along in every receipt entry and are paid for in rent for its whole life.
/// This tuple struct is encoded as an XDR vec — values only, in order.
///
/// Field order is part of the storage format: never reorder, only append.
///
/// Not in the contract spec: it is `pub(crate)` and never crosses the
/// contract boundary, which is what soroban-sdk 29 keys the spec off.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceipt(
    pub(crate) u64,            // voucher_id
    pub(crate) BytesN<32>,     // beneficiary_ref
    pub(crate) Address,        // provider
    pub(crate) u32,            // service_code
    pub(crate) i128,           // amount
    pub(crate) i128,           // fee
    pub(crate) i128,           // net
    pub(crate) u64,            // settled_at
    pub(crate) u64,            // created_at
    pub(crate) Option<String>, // external_ref
    pub(crate) Option<u64>,    // superseded_by
    pub(crate) Option<u64>,    // corrects
    pub(crate) Option<String>, // correction_reason
);

/// The positional layout written before the external reference and the
/// correction fields were recorded.
///
/// A receipt decoded from it carries no external reference and is neither
/// corrected nor a correction. It is rewritten in the current layout the
/// first time it is read.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceiptV3(
    pub(crate) u64,        // voucher_id
    pub(crate) BytesN<32>, // beneficiary_ref
    pub(crate) Address,    // provider
    pub(crate) u32,        // service_code
    pub(crate) i128,       // amount
    pub(crate) i128,       // fee
    pub(crate) i128,       // net
    pub(crate) u64,        // settled_at
    pub(crate) u64,        // created_at
);

/// The positional layout written before the voucher's creation time was
/// recorded.
///
/// A receipt decoded from this layout reports `created_at = 0`, which means
/// "the settlement duration is unknown". It is left out of the average
/// rather than counted as zero, and is rewritten in the current layout the
/// first time it is read.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceiptV2(
    pub(crate) u64,        // voucher_id
    pub(crate) BytesN<32>, // beneficiary_ref
    pub(crate) Address,    // provider
    pub(crate) u32,        // service_code
    pub(crate) i128,       // amount
    pub(crate) i128,       // fee
    pub(crate) i128,       // net
    pub(crate) u64,        // settled_at
);

/// The named layout every receipt minted before `fee` and `net` were recorded
/// was written with.
///
/// Kept only so a receipt written by an older deployment still decodes. New
/// writes always use `StoredReceipt`; a read falls back to this and reports
/// `fee = 0` and `net = amount`, meaning the split was never recorded on that
/// receipt. The invariant `net + fee == amount` still holds for it.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceiptV1 {
    pub(crate) voucher_id: u64,
    pub(crate) beneficiary_ref: BytesN<32>,
    pub(crate) provider: Address,
    pub(crate) service_code: u32,
    pub(crate) amount: i128,
    pub(crate) settled_at: u64,
}

impl StoredReceipt {
    pub(crate) fn from_receipt(r: &Receipt) -> Self {
        StoredReceipt(
            r.voucher_id,
            r.beneficiary_ref.clone(),
            r.provider.clone(),
            r.service_code,
            r.amount,
            r.fee,
            r.net,
            r.settled_at,
            r.created_at,
            r.external_ref.clone(),
            r.superseded_by,
            r.corrects,
            r.correction_reason.clone(),
        )
    }

    pub(crate) fn into_receipt(self) -> Receipt {
        Receipt {
            voucher_id: self.0,
            beneficiary_ref: self.1,
            provider: self.2,
            service_code: self.3,
            amount: self.4,
            fee: self.5,
            net: self.6,
            settled_at: self.7,
            created_at: self.8,
            external_ref: self.9,
            superseded_by: self.10,
            corrects: self.11,
            correction_reason: self.12,
        }
    }
}

impl StoredReceiptV3 {
    pub(crate) fn into_receipt(self) -> Receipt {
        Receipt {
            voucher_id: self.0,
            beneficiary_ref: self.1,
            provider: self.2,
            service_code: self.3,
            amount: self.4,
            fee: self.5,
            net: self.6,
            settled_at: self.7,
            created_at: self.8,
            external_ref: None,
            superseded_by: None,
            corrects: None,
            correction_reason: None,
        }
    }
}

impl StoredReceiptV2 {
    pub(crate) fn into_receipt(self) -> Receipt {
        Receipt {
            voucher_id: self.0,
            beneficiary_ref: self.1,
            provider: self.2,
            service_code: self.3,
            amount: self.4,
            fee: self.5,
            net: self.6,
            settled_at: self.7,
            // The voucher's creation time was not recorded on this receipt, so
            // its settlement duration is unknown, not zero.
            created_at: 0,
            external_ref: None,
            superseded_by: None,
            corrects: None,
            correction_reason: None,
        }
    }
}

impl StoredReceiptV1 {
    pub(crate) fn into_receipt(self) -> Receipt {
        Receipt {
            voucher_id: self.voucher_id,
            beneficiary_ref: self.beneficiary_ref,
            provider: self.provider,
            service_code: self.service_code,
            amount: self.amount,
            // The fee was not on the receipt: the gross amount was all it
            // recorded, so the clinic's known net is the whole of it.
            fee: 0,
            net: self.amount,
            settled_at: self.settled_at,
            created_at: 0,
            external_ref: None,
            superseded_by: None,
            corrects: None,
            correction_reason: None,
        }
    }
}

/// Reads a receipt written by this or an earlier release.
///
/// The stored value is inspected before it is decoded: an old receipt is a
/// named map or a shorter positional vec, and a current one is a thirteen-value
/// positional vec, so a conversion into the wrong layout would fail at best
/// and trap inside the host at worst.
pub(crate) fn read_receipt(env: &Env, voucher_id: u64) -> Result<Receipt, ReceiptError> {
    let key = DataKey::Receipt(voucher_id);
    let raw: Val = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(ReceiptError::ReceiptNotFound)?;

    if let Ok(fields) = Vec::<Val>::try_from_val(env, &raw) {
        return match fields.len() {
            13 => StoredReceipt::try_from_val(env, &raw)
                .map(|stored| stored.into_receipt())
                .map_err(|_| ReceiptError::ReceiptNotFound),
            9 => {
                let old = StoredReceiptV3::try_from_val(env, &raw)
                    .map_err(|_| ReceiptError::ReceiptNotFound)?;
                let receipt = old.into_receipt();
                // Migrate lazily: a receipt minted before the external
                // reference and the correction fields were recorded is
                // rewritten in the current layout the first time it is read.
                env.storage()
                    .persistent()
                    .set(&key, &StoredReceipt::from_receipt(&receipt));
                sci_common::extend_persistent(env, &key);
                Ok(receipt)
            }
            8 => {
                let old = StoredReceiptV2::try_from_val(env, &raw)
                    .map_err(|_| ReceiptError::ReceiptNotFound)?;
                let receipt = old.into_receipt();
                // Migrate lazily: a receipt minted before the creation time was
                // recorded is rewritten in the current layout the first time it
                // is read, keeping `created_at = 0`.
                env.storage()
                    .persistent()
                    .set(&key, &StoredReceipt::from_receipt(&receipt));
                sci_common::extend_persistent(env, &key);
                Ok(receipt)
            }
            _ => Err(ReceiptError::ReceiptNotFound),
        };
    }

    match StoredReceiptV1::try_from_val(env, &raw) {
        Ok(old) => {
            // Migrate lazily: a receipt minted before fee/net were recorded is
            // rewritten in the current positional layout the first time it is
            // read. `migrate` cannot enumerate receipts by itself because the
            // receipt book has no id index over the legacy entries.
            let receipt = old.into_receipt();
            env.storage()
                .persistent()
                .set(&key, &StoredReceipt::from_receipt(&receipt));
            sci_common::extend_persistent(env, &key);
            Ok(receipt)
        }
        Err(_) => Err(ReceiptError::ReceiptNotFound),
    }
}

pub(crate) fn write_receipt(env: &Env, receipt: &Receipt) {
    let key = DataKey::Receipt(receipt.voucher_id);
    env.storage()
        .persistent()
        .set(&key, &StoredReceipt::from_receipt(receipt));
    sci_common::extend_persistent(env, &key);
}

/// A provider's settlement-duration accumulator.
///
/// Only receipts whose voucher creation time is known are counted here. A
/// receipt written before the field existed is never folded in as a zero
/// duration, because that would drag every clinic's average towards "settled
/// instantly" — a number nobody measured.
pub(crate) fn read_settlement_duration(env: &Env, provider: &Address) -> SettlementDuration {
    let key = DataKey::ProviderDuration(provider.clone());
    match env
        .storage()
        .persistent()
        .get::<_, SettlementDuration>(&key)
    {
        Some(duration) => {
            sci_common::extend_persistent(env, &key);
            duration
        }
        None => SettlementDuration::default(),
    }
}

pub(crate) fn write_settlement_duration(
    env: &Env,
    provider: &Address,
    duration: &SettlementDuration,
) {
    let key = DataKey::ProviderDuration(provider.clone());
    env.storage().persistent().set(&key, duration);
    sci_common::extend_persistent(env, &key);
}
