//! Declarative descriptions of each derivation programme.
//!
//! Every `m-...` tool in this directory differs from the others only in the path
//! it walks, the address scheme it encodes with, and where it reads the account
//! level extended keys from. Describing those differences as data keeps the
//! binaries down to a handful of lines each.

use crate::address::{wif_compressed, AddressScheme};
use crate::error::Result;
use crate::keys::{render_path, ExtendedKey, KeyVersion, PathElement};
use crate::mnemonic;
use crate::report::{AddressRecord, DerivationReport};

/// Where the account level extended keys come from.
#[derive(Debug, Clone, Copy)]
pub enum AccountSource {
    /// The BIP32 master key itself.
    Master,
    /// An explicit path below the master key.
    AtPath(&'static [PathElement]),
    /// The fixed prefix of the address path.
    Base,
    /// The first derived address node.
    FirstAddress,
}

/// A complete description of one derivation programme.
#[derive(Debug, Clone, Copy)]
pub struct DerivationSpec {
    /// The template name, matching the Python script it ports.
    pub template: &'static str,
    /// Human readable description of the derivation scheme, including its path
    /// and address type, reported as `address_type`.
    pub address_type: &'static str,
    /// The fixed path elements walked before the address index.
    pub base: &'static [PathElement],
    /// Whether a trailing address index is appended to the fixed path.
    pub index: bool,
    /// Where the account extended keys are read from.
    pub account_source: AccountSource,
    /// The address encoding scheme.
    pub scheme: AddressScheme,
    /// The SLIP-132 prefixes used for the account extended keys.
    pub key_version: KeyVersion,
}

impl DerivationSpec {
    /// The full address path, including the index element when present.
    fn address_path(&self) -> Vec<PathElement> {
        let mut path = self.base.to_vec();
        if self.index {
            path.push(PathElement::Index);
        }
        path
    }

    /// Derives `count` addresses from `mnemonic` and assembles the JSON report.
    ///
    /// # Errors
    /// Returns an error when the mnemonic is invalid or a BIP32 derivation step
    /// fails.
    pub fn run(
        &self,
        mnemonic_phrase: &str,
        passphrase: &str,
        count: usize,
    ) -> Result<DerivationReport> {
        let seed = mnemonic::seed(mnemonic_phrase, passphrase)?;
        let master = ExtendedKey::master(&seed)?;
        let base = master.derive_path(self.base)?;

        let mut addresses = Vec::with_capacity(count);
        for index in 0..count as u32 {
            let node = if self.index {
                base.derive_child(index, false)?
            } else {
                base.clone()
            };
            addresses.push(self.record(&node, Some(index))?);
        }

        // Paths for fixed templates carry no index, so render them without one.
        if !self.index {
            for (position, record) in addresses.iter_mut().enumerate() {
                record.index = Some(position as u32);
                record.derivation_path = render_path(self.base, None);
            }
        }

        let account_node = match self.account_source {
            AccountSource::Master => Some(master),
            AccountSource::AtPath(path) => Some(master.derive_path(path)?),
            AccountSource::Base => Some(base),
            AccountSource::FirstAddress => addresses
                .first()
                .map(|_| {
                    if self.index {
                        base.derive_child(0, false)
                    } else {
                        Ok(base.clone())
                    }
                })
                .transpose()?,
        };

        Ok(DerivationReport {
            mnemonic_phrase: mnemonic_phrase.trim().to_string(),
            passphrase: passphrase.to_string(),
            seed_hex: hex::encode(seed),
            address_type: self.address_type.to_string(),
            account_extended_public_key: account_node
                .as_ref()
                .map(|node| node.to_extended_public(self.key_version)),
            account_extended_private_key: account_node
                .as_ref()
                .map(|node| node.to_extended_private(self.key_version)),
            addresses,
        })
    }

    fn record(&self, node: &ExtendedKey, index: Option<u32>) -> Result<AddressRecord> {
        let secret = node.secret_key()?;
        let public = node.public_key()?;

        Ok(AddressRecord {
            index,
            derivation_path: render_path(&self.address_path(), index),
            address: self.scheme.encode(&public)?.to_string(),
            public_key: hex::encode(public.inner.serialize()),
            private_key: hex::encode(secret.secret_bytes()),
            wif: wif_compressed(&secret)?,
        })
    }
}

const PURPOSE_44: PathElement = PathElement::FixedHardened(44);
const PURPOSE_49: PathElement = PathElement::FixedHardened(49);
const PURPOSE_84: PathElement = PathElement::FixedHardened(84);
const PURPOSE_86: PathElement = PathElement::FixedHardened(86);
const COIN: PathElement = PathElement::FixedHardened(0);
const ACCOUNT: PathElement = PathElement::FixedHardened(0);
const EXTERNAL: PathElement = PathElement::Fixed(0);
const CHANGE: PathElement = PathElement::Fixed(1);

/// Pre-HD style `m/0/{i}`, straight off the master key (2009 Bitcoin Core).
pub const M_0_I: DerivationSpec = DerivationSpec {
    template: "m-0-i",
    address_type: "Pre-HD Bitcoin Core (m/0/i, compressed pubkey, Legacy P2PKH)",
    base: &[PathElement::Fixed(0)],
    index: true,
    account_source: AccountSource::Master,
    scheme: AddressScheme::P2pkh,
    key_version: KeyVersion::Xpub,
};

/// MultiBit Classic `m/0'/0/{i}`.
pub const M_0H_0_I: DerivationSpec = DerivationSpec {
    template: "m-0h-0-i",
    address_type: "MultiBit Classic (m/0'/0/i, compressed pubkey, Legacy P2PKH)",
    base: &[PathElement::FixedHardened(0), PathElement::Fixed(0)],
    index: true,
    account_source: AccountSource::FirstAddress,
    scheme: AddressScheme::P2pkh,
    key_version: KeyVersion::Xpub,
};

/// Bitcoin Core pre-BIP44 HD `m/0'/0'/0'` (2012).
pub const M_0H_0H_0H: DerivationSpec = DerivationSpec {
    template: "m-0h-0h-0h",
    address_type: "Bitcoin Core HD (m/0'/0'/0', compressed pubkey, Legacy P2PKH)",
    base: &[
        PathElement::FixedHardened(0),
        PathElement::FixedHardened(0),
        PathElement::FixedHardened(0),
    ],
    index: false,
    account_source: AccountSource::FirstAddress,
    scheme: AddressScheme::P2pkh,
    key_version: KeyVersion::Xpub,
};

/// BIP44 external chain node, `m/44'/0'/0'/0`.
pub const M_44H_0H_0H_0: DerivationSpec = DerivationSpec {
    template: "m-44h-0h-0h-0",
    address_type: "BIP44 external chain (m/44'/0'/0'/0, compressed pubkey, Legacy P2PKH)",
    base: &[PURPOSE_44, COIN, ACCOUNT, EXTERNAL],
    index: false,
    account_source: AccountSource::FirstAddress,
    scheme: AddressScheme::P2pkh,
    key_version: KeyVersion::Xpub,
};

/// BIP44 external chain receive addresses, `m/44'/0'/0'/0/{i}`.
pub const M_44H_0H_0H_0_I: DerivationSpec = DerivationSpec {
    template: "m-44h-0h-0h-0-i",
    address_type: "BIP44 external chain (m/44'/0'/0'/0/i, compressed pubkey, Legacy P2PKH)",
    base: &[PURPOSE_44, COIN, ACCOUNT, EXTERNAL],
    index: true,
    account_source: AccountSource::Base,
    scheme: AddressScheme::P2pkh,
    key_version: KeyVersion::Xpub,
};

/// BIP44 change chain addresses, `m/44'/0'/0'/1/{i}`.
pub const M_44H_0H_0H_1_I: DerivationSpec = DerivationSpec {
    template: "m-44h-0h-0h-1-i",
    address_type: "BIP44 change chain (m/44'/0'/0'/1/i, compressed pubkey, Legacy P2PKH)",
    base: &[PURPOSE_44, COIN, ACCOUNT, CHANGE],
    index: true,
    account_source: AccountSource::Base,
    scheme: AddressScheme::P2pkh,
    key_version: KeyVersion::Xpub,
};

/// BIP49 P2SH-wrapped P2WPKH receive addresses, `m/49'/0'/0'/0/{i}`.
pub const M_49H_0H_0H_0_I: DerivationSpec = DerivationSpec {
    template: "m-49h-0h-0h-0-i",
    address_type: "BIP49 Nested SegWit P2SH-P2WPKH (m/49'/0'/0'/0/i, compressed pubkey)",
    base: &[PURPOSE_49, COIN, ACCOUNT, EXTERNAL],
    index: true,
    account_source: AccountSource::Base,
    scheme: AddressScheme::P2shP2wpkh,
    key_version: KeyVersion::Xpub,
};

/// BIP49 change chain addresses, `m/49'/0'/0'/1/{i}`.
pub const M_49H_0H_0H_1_I: DerivationSpec = DerivationSpec {
    template: "m-49h-0h-0h-1-i",
    address_type: "BIP49 Nested SegWit P2SH-P2WPKH change (m/49'/0'/0'/1/i, compressed pubkey)",
    base: &[PURPOSE_49, COIN, ACCOUNT, CHANGE],
    index: true,
    account_source: AccountSource::Base,
    scheme: AddressScheme::P2shP2wpkh,
    key_version: KeyVersion::Xpub,
};

/// BIP84 native SegWit receive addresses, `m/84'/0'/0'/0/{i}`.
pub const M_84H_0H_0H_0_I: DerivationSpec = DerivationSpec {
    template: "m-84h-0h-0h-0-i",
    address_type: "BIP84 Native SegWit P2WPKH (m/84'/0'/0'/0/i, compressed pubkey)",
    base: &[PURPOSE_84, COIN, ACCOUNT, EXTERNAL],
    index: true,
    account_source: AccountSource::AtPath(&[PURPOSE_84, COIN, ACCOUNT]),
    scheme: AddressScheme::P2wpkh,
    key_version: KeyVersion::Zpub,
};

/// BIP84 native SegWit change addresses, `m/84'/0'/0'/1/{i}`.
pub const M_84H_0H_0H_1_I: DerivationSpec = DerivationSpec {
    template: "m-84h-0h-0h-1-i",
    address_type: "BIP84 Native SegWit P2WPKH change (m/84'/0'/0'/1/i, compressed pubkey)",
    base: &[PURPOSE_84, COIN, ACCOUNT, CHANGE],
    index: true,
    account_source: AccountSource::AtPath(&[PURPOSE_84, COIN, ACCOUNT]),
    scheme: AddressScheme::P2wpkh,
    key_version: KeyVersion::Zpub,
};

/// BIP86 Taproot receive addresses, `m/86'/0'/0'/0/{i}`.
pub const M_86H_0H_0H_I: DerivationSpec = DerivationSpec {
    template: "m-86h-0h-0h-i",
    address_type: "BIP86 Taproot P2TR (m/86'/0'/0'/0/i, tweaked x-only key)",
    base: &[PURPOSE_86, COIN, ACCOUNT, EXTERNAL],
    index: true,
    account_source: AccountSource::AtPath(&[PURPOSE_86, COIN, ACCOUNT]),
    scheme: AddressScheme::P2tr,
    key_version: KeyVersion::Xpub,
};

/// BIP86 Taproot receive addresses, `m/86'/0'/0'/0/{i}` (standardized 0-i name).
pub const M_86H_0H_0H_0_I: DerivationSpec = DerivationSpec {
    template: "m-86h-0h-0h-0-i",
    address_type: "BIP86 Taproot P2TR (m/86'/0'/0'/0/i, tweaked x-only key)",
    base: &[PURPOSE_86, COIN, ACCOUNT, EXTERNAL],
    index: true,
    account_source: AccountSource::AtPath(&[PURPOSE_86, COIN, ACCOUNT]),
    scheme: AddressScheme::P2tr,
    key_version: KeyVersion::Xpub,
};

/// BIP86 Taproot change addresses, `m/86'/0'/0'/1/{i}`.
pub const M_86H_0H_0H_1_I: DerivationSpec = DerivationSpec {
    template: "m-86h-0h-0h-1-i",
    address_type: "BIP86 Taproot P2TR change (m/86'/0'/0'/1/i, tweaked x-only key)",
    base: &[PURPOSE_86, COIN, ACCOUNT, CHANGE],
    index: true,
    account_source: AccountSource::AtPath(&[PURPOSE_86, COIN, ACCOUNT]),
    scheme: AddressScheme::P2tr,
    key_version: KeyVersion::Xpub,
};

/// Every derivation programme, keyed by its template name.
pub const ALL_SPECS: [DerivationSpec; 13] = [
    M_0_I,
    M_0H_0_I,
    M_0H_0H_0H,
    M_44H_0H_0H_0,
    M_44H_0H_0H_0_I,
    M_44H_0H_0H_1_I,
    M_49H_0H_0H_0_I,
    M_49H_0H_0H_1_I,
    M_84H_0H_0H_0_I,
    M_84H_0H_0H_1_I,
    M_86H_0H_0H_I,
    M_86H_0H_0H_0_I,
    M_86H_0H_0H_1_I,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_name_is_unique() {
        let mut names: Vec<&str> = ALL_SPECS.iter().map(|spec| spec.template).collect();
        names.sort_unstable();
        let unique = names.len();
        names.dedup();

        assert_eq!(names.len(), unique, "duplicate template names in ALL_SPECS");
    }

    #[test]
    fn bip44_account_keys_match_the_reference_vector() {
        let seed = mnemonic::seed(mnemonic::DEFAULT_MNEMONIC, "").expect("seed");
        let master = ExtendedKey::master(&seed).expect("master");
        let account = master
            .derive_path(&[PURPOSE_44, COIN, ACCOUNT])
            .expect("derives");

        assert_eq!(
            account.to_extended_public(KeyVersion::Xpub),
            "xpub6BosfCnifzxcFwrSzQiqu2DBVTshkCXacvNsWGYJVVhhawA7d4R5WSWGFNbi8Aw6ZRc1brxMyWMzG3DSSSSoekkudhUd9yLb6qx39T9nMdj"
        );
    }

    #[test]
    fn fixed_paths_repeat_the_same_address_for_every_index() {
        let report = M_44H_0H_0H_0
            .run(mnemonic::DEFAULT_MNEMONIC, "", 3)
            .expect("derives");

        assert_eq!(report.addresses.len(), 3);
        assert!(report
            .addresses
            .iter()
            .all(|record| record.address == report.addresses[0].address));
        assert!(report
            .addresses
            .iter()
            .all(|record| record.derivation_path == "m/44'/0'/0'/0"));
        assert_eq!(report.addresses[2].index, Some(2));
    }

    #[test]
    fn bip84_account_keys_use_zprv_prefixes() {
        let report = M_84H_0H_0H_0_I
            .run(mnemonic::DEFAULT_MNEMONIC, "", 1)
            .expect("derives");

        assert!(report
            .account_extended_public_key
            .as_deref()
            .is_some_and(|key| key.starts_with("zpub")));
        assert!(report
            .account_extended_private_key
            .as_deref()
            .is_some_and(|key| key.starts_with("zprv")));
    }

    #[test]
    fn bip86_taproot_addresses_match_the_reference_vector() {
        let report = M_86H_0H_0H_I
            .run(mnemonic::DEFAULT_MNEMONIC, "", 1)
            .expect("derives");

        assert_eq!(report.addresses[0].derivation_path, "m/86'/0'/0'/0/0");
        assert_eq!(
            report.addresses[0].address,
            "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr"
        );
    }

    #[test]
    fn change_chains_derive_expected_paths_and_schemes() {
        // BIP44 change: m/44'/0'/0'/1/{i}
        let b44 = M_44H_0H_0H_1_I
            .run(mnemonic::DEFAULT_MNEMONIC, "", 1)
            .unwrap();
        assert_eq!(b44.addresses[0].derivation_path, "m/44'/0'/0'/1/0");
        assert!(b44.addresses[0].address.starts_with('1'));

        // BIP49 change: m/49'/0'/0'/1/{i}
        let b49 = M_49H_0H_0H_1_I
            .run(mnemonic::DEFAULT_MNEMONIC, "", 1)
            .unwrap();
        assert_eq!(b49.addresses[0].derivation_path, "m/49'/0'/0'/1/0");
        assert!(b49.addresses[0].address.starts_with('3'));

        // BIP84 change: m/84'/0'/0'/1/{i}
        let b84 = M_84H_0H_0H_1_I
            .run(mnemonic::DEFAULT_MNEMONIC, "", 1)
            .unwrap();
        assert_eq!(b84.addresses[0].derivation_path, "m/84'/0'/0'/1/0");
        assert!(b84.addresses[0].address.starts_with("bc1q"));
        assert!(b84
            .account_extended_public_key
            .as_deref()
            .unwrap()
            .starts_with("zpub"));

        // BIP86 change: m/86'/0'/0'/1/{i}
        let b86 = M_86H_0H_0H_1_I
            .run(mnemonic::DEFAULT_MNEMONIC, "", 1)
            .unwrap();
        assert_eq!(b86.addresses[0].derivation_path, "m/86'/0'/0'/1/0");
        assert!(b86.addresses[0].address.starts_with("bc1p"));
    }
}
