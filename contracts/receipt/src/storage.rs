use soroban_sdk::{contracttype, Address, BytesN, Env, String, TryFromVal, Val, Vec};

use crate::{DataKey, Receipt, ReceiptError};

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceipt(
    u64,
    BytesN<32>,
    Address,
    u32,
    i128,
    i128,
    i128,
    Option<String>,
    u64,
);

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoredReceiptV2(
    pub u64,
    pub BytesN<32>,
    pub Address,
    pub u32,
    pub i128,
    pub i128,
    pub i128,
    pub u64,
);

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
            r.external_ref.clone(),
            r.settled_at,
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
            external_ref: self.7,
            settled_at: self.8,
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
            external_ref: None,
            settled_at: self.7,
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
            fee: 0,
            net: self.amount,
            external_ref: None,
            settled_at: self.settled_at,
        }
    }
}

pub(crate) fn read_receipt(env: &Env, voucher_id: u64) -> Result<Receipt, ReceiptError> {
    let key = DataKey::Receipt(voucher_id);
    let raw: Val = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(ReceiptError::ReceiptNotFound)?;

    if let Ok(fields) = Vec::<Val>::try_from_val(env, &raw) {
        let len = fields.len() as usize;
        if len == 9 {
            return StoredReceipt::try_from_val(env, &raw)
                .map(|stored| stored.into_receipt())
                .map_err(|_| ReceiptError::ReceiptNotFound);
        }
        if len == 8 {
            return StoredReceiptV2::try_from_val(env, &raw)
                .map(|stored| stored.into_receipt())
                .map_err(|_| ReceiptError::ReceiptNotFound);
        }
        return Err(ReceiptError::ReceiptNotFound);
    }

    StoredReceiptV1::try_from_val(env, &raw)
        .map(|old| old.into_receipt())
        .map_err(|_| ReceiptError::ReceiptNotFound)
}

pub(crate) fn write_receipt(env: &Env, receipt: &Receipt) {
    let key = DataKey::Receipt(receipt.voucher_id);
    env.storage()
        .persistent()
        .set(&key, &StoredReceipt::from_receipt(receipt));
    sci_common::extend_persistent(env, &key);
}
