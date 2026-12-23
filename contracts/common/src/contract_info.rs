//! Contract version and enabled-feature storage.
//!
//! Every contract writes one [`ContractInfo`] entry to its instance storage at
//! initialisation, under the shared [`ContractInfoKey::ContractInfo`] key.
//! External tools and the indexer read it to learn the numeric version of the
//! running build and the optional features it enables, without calling each
//! feature's view or comparing wasm hashes.

use soroban_sdk::{contracttype, Env};

use crate::extend_instance;

/// Bit set in `ContractInfo::features` for a contract that has the `upgrade`
/// and `migrate` entry points.
pub const FEATURE_UPGRADE: u64 = 1 << 0;

/// Packs `major.minor.patch` into one `u32`: `major << 16 | minor << 8 | patch`.
///
/// Minor and patch must each be below 256; major fits 16 bits.
pub const fn pack_version(major: u32, minor: u32, patch: u32) -> u32 {
    (major << 16) | (minor << 8) | patch
}

/// Parses the numeric prefix of a semver string such as `"0.2.0"` into the
/// packed form. A pre-release (`-`) or build (`+`) suffix is ignored.
const fn parse_version(version: &str) -> u32 {
    let bytes = version.as_bytes();
    let mut parts = [0u32; 3];
    let mut part = 0u32;
    let mut index = 0u32;

    while index < bytes.len() as u32 {
        let byte = bytes[index as usize];
        if byte == b'.' {
            part += 1;
            if part >= 3 {
                break;
            }
        } else if byte.is_ascii_digit() {
            if part < 3 {
                parts[part as usize] = parts[part as usize] * 10 + (byte - b'0') as u32;
            }
        } else {
            break;
        }
        index += 1;
    }

    pack_version(parts[0], parts[1], parts[2])
}

/// Numeric version of the workspace crate the contracts are built from.
///
/// Matches the string returned by each contract's `version()` view, packed as
/// `major << 16 | minor << 8 | patch`.
pub const CONTRACT_VERSION: u32 = parse_version(env!("CARGO_PKG_VERSION"));

/// The version of one contract build and the bitfield of its enabled features.
///
/// `version` is packed as `major << 16 | minor << 8 | patch`. `features` has
/// one bit per feature: bit N is set when the feature it names is enabled.
/// Bits are added, never reassigned, so an external tool can remember what a
/// bit meant in an older build.
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContractInfo {
    pub version: u32,
    pub features: u64,
}

impl ContractInfo {
    /// Whether every bit in `flag` is set.
    pub fn has_feature(&self, flag: u64) -> bool {
        self.features & flag == flag
    }
}

/// Shared instance-storage key for [`ContractInfo`].
///
/// Every contract uses the same key, so a tool reading raw instance storage
/// finds the entry in the same place in each contract.
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractInfoKey {
    ContractInfo,
}

/// Stores the running build's version and `features` bitfield in instance
/// storage, keeping the instance alive, and returns what was written.
pub fn write_contract_info(env: &Env, features: u64) -> ContractInfo {
    let info = ContractInfo {
        version: CONTRACT_VERSION,
        features,
    };
    env.storage()
        .instance()
        .set(&ContractInfoKey::ContractInfo, &info);
    extend_instance(env);
    info
}

/// Reads the stored [`ContractInfo`].
///
/// A contract that was initialised before this entry existed has nothing
/// stored: the running build's version and `fallback_features` are returned
/// instead, so the view still answers until `migrate` writes the entry.
pub fn read_contract_info(env: &Env, fallback_features: u64) -> ContractInfo {
    env.storage()
        .instance()
        .get(&ContractInfoKey::ContractInfo)
        .unwrap_or(ContractInfo {
            version: CONTRACT_VERSION,
            features: fallback_features,
        })
}

#[cfg(test)]
mod test {
    extern crate std;

    use soroban_sdk::{contract, contractimpl, Address, Env};

    use super::*;

    #[contract]
    struct Ctx;

    #[contractimpl]
    impl Ctx {}

    fn ctx(env: &Env) -> Address {
        env.register(Ctx, ())
    }

    #[test]
    fn pack_version_packs_major_minor_patch() {
        assert_eq!(pack_version(0, 2, 0), 0x0000_0200);
        assert_eq!(pack_version(1, 4, 12), 0x0001_040c);
        assert_eq!(pack_version(3, 0, 255), 0x0003_00ff);
    }

    #[test]
    fn parse_version_reads_the_numeric_prefix() {
        assert_eq!(parse_version("0.2.0"), pack_version(0, 2, 0));
        assert_eq!(parse_version("1.4.12-rc.1+build.5"), pack_version(1, 4, 12));
        assert_eq!(parse_version("3.0.0"), pack_version(3, 0, 0));
    }

    #[test]
    fn contract_version_is_the_packed_crate_version() {
        let parts: std::vec::Vec<u32> = env!("CARGO_PKG_VERSION")
            .split('.')
            .map(|part| part.parse().unwrap())
            .collect();
        assert_eq!(CONTRACT_VERSION, pack_version(parts[0], parts[1], parts[2]));
    }

    #[test]
    fn write_then_read_returns_the_stored_info() {
        let env = Env::default();
        let id = ctx(&env);
        env.as_contract(&id, || {
            let written = write_contract_info(&env, FEATURE_UPGRADE | (1 << 5));
            let read = read_contract_info(&env, 0);

            assert_eq!(read, written);
            assert_eq!(read.version, CONTRACT_VERSION);
            assert!(read.has_feature(FEATURE_UPGRADE));
            assert!(read.has_feature(1 << 5));
            assert!(!read.has_feature(1 << 4));
        });
    }

    #[test]
    fn read_falls_back_to_the_running_build_when_nothing_is_stored() {
        let env = Env::default();
        let id = ctx(&env);
        env.as_contract(&id, || {
            let info = read_contract_info(&env, 3);
            assert_eq!(
                info,
                ContractInfo {
                    version: CONTRACT_VERSION,
                    features: 3,
                }
            );
        });
    }
}
