# Protocol Domain Glossary

This glossary maps core Healthcare Contracts protocol concepts to their respective contract-level implementations, types, and representations.

| Term | Description | Contract / Type Representation |
| --- | --- | --- |
| **Voucher** | A cryptographic authorization representing patient care entitlements, spending caps, and service eligibility. | `voucher::types::Voucher` |
| **Attestation** | Proof of service delivery or feedback submitted by authorized providers or oracle nodes. | `receipt::Receipt`, `registry::ProviderFeedback` |
| **Settlement** | The execution of token transfers and financial balancing based on verified vouchers and receipts. | `voucher::contract::settle` / `sponsor` matching |
| **Escrow Cap** | Maximum allowable locked funds or liabilities per provider, sponsor, or voucher program. | `sponsor::types::SponsorConfig`, `voucher::types::EscrowCap` |
| **Sponsor Match** | Contribution and subsidy pairing provided by external sponsors for specific healthcare programs. | `sponsor::types::SponsorMatch`, `sponsor::contract` |
